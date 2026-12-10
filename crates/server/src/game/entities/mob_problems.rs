use std::cmp::Ordering;

use calcite_codec::{self as codec, DataResult, Fields, Message};
use calcite_data::entity_types;
use calcite_items::{EquipmentSlot, ItemStack, Stored, decode_component, decode_mob_effects, decode_offers_reported};
use calcite_java::float_to_string;
use calcite_nbt::{Compound, Tag};
use calcite_world::load_problems::attributes;

use super::load_codecs::{block_pos, identifier_of, named, positive_int, uuid, vector};
use super::data::profile_component;
use super::mob::{COPPER_GOLEM, COPPER_WEATHER_STATES, MobKind, MobState};
use super::states::block_state;
use crate::game::component::{self, Decoding};
use crate::game::value_input::Input;

const NO_HOME: i32 = -1;
const FISHES: [&str; 5] = ["minecraft:cod", "minecraft:salmon", "minecraft:pufferfish", "minecraft:tropical_fish", "minecraft:tadpole"];
const SALMON: &str = "minecraft:salmon";
const ARMADILLO: &str = "minecraft:armadillo";
const VILLAGER: &str = "minecraft:villager";
const WANDERING_TRADER: &str = "minecraft:wandering_trader";
const ALLAY: &str = "minecraft:allay";
const WARDEN: &str = "minecraft:warden";
const ENDERMAN: &str = "minecraft:enderman";
const CREAKING: &str = "minecraft:creaking";
const MOOSHROOM: &str = "minecraft:mooshroom";
const PILLAGER: &str = "minecraft:pillager";
const VINDICATOR: &str = "minecraft:vindicator";
const RAVAGER: &str = "minecraft:ravager";
const PIGLIN: &str = "minecraft:piglin";
const ZOMBIE_VILLAGER: &str = "minecraft:zombie_villager";
const HOGLIN: &str = "minecraft:hoglin";
const ZOGLIN: &str = "minecraft:zoglin";
const RAIDERS: [&str; 6] = ["minecraft:pillager", "minecraft:vindicator", "minecraft:evoker", "minecraft:illusioner", "minecraft:ravager", "minecraft:witch"];
const SPELLCASTERS: [&str; 2] = ["minecraft:evoker", "minecraft:illusioner"];
const PIGLINS: [&str; 2] = ["minecraft:piglin", "minecraft:piglin_brute"];
const ZOMBIES: [&str; 6] = ["minecraft:zombie", "minecraft:husk", "minecraft:drowned", "minecraft:zombie_villager", "minecraft:zombified_piglin", "minecraft:frostbite"];
const DROWNING_ZOMBIES: [&str; 3] = ["minecraft:zombie", "minecraft:husk", "minecraft:frostbite"];
const FREEZING_ZOMBIES: [&str; 3] = ["minecraft:zombie", "minecraft:husk", "minecraft:drowned"];
const NOT_CONVERTING: i32 = -1;
const SALMON_SIZES: [&str; 3] = ["small", "medium", "large"];
const ARMADILLO_STATES: [&str; 4] = ["idle", "rolling", "scared", "unrolling"];
const GOSSIP_TYPES: [&str; 5] = ["major_negative", "minor_negative", "minor_positive", "major_positive", "trading"];
const MODEL_PARTS: [&str; 7] = ["cape", "jacket", "left_sleeve", "right_sleeve", "left_pants_leg", "right_pants_leg", "hat"];
const ARMS: [&str; 2] = ["left", "right"];
pub(super) const POSES: [&str; 18] = [
    "standing",
    "fall_flying",
    "sleeping",
    "swimming",
    "spin_attack",
    "crouching",
    "long_jumping",
    "dying",
    "croaking",
    "using_tongue",
    "sitting",
    "roaring",
    "sniffing",
    "emerging",
    "digging",
    "sliding",
    "shooting",
    "inhaling",
];
const MANNEQUIN_POSES: [&str; 5] = ["standing", "crouching", "swimming", "fall_flying", "sleeping"];

pub fn report(kind: usize, mob: &MobState, input: &mut Input) {
    living(input);
    if let MobKind::Mannequin(_) = mob.kind {
        mannequin_fields(input);
    }
    if !mob.kind.is_mob() {
        return;
    }
    mob_fields(input);
    if mob.kind.ageable().is_some() {
        input.int_or("Age", 0);
        input.int_or("ForcedAge", 0);
        input.boolean_or("AgeLocked", false);
    }
    if mob.kind.animal().is_some() {
        input.int_or("InLove", 0);
        input.read("LoveCause", uuid);
    }
    own_fields(entity_types()[kind].name, input);
}

fn living(input: &mut Input) {
    input.float_or("AbsorptionAmount", 0.0);
    let mut problems = Vec::new();
    attributes(input.tag, &mut problems);
    for problem in problems {
        input.problems.report(problem);
    }
    input.read("active_effects", |tag| decode_mob_effects(&Stored, tag));
    input.float_or("Health", 0.0);
    input.short_or("HurtTime", 0);
    input.short_or("DeathTime", 0);
    input.boolean_or("FallFlying", false);
    input.read("sleeping_pos", block_pos);
    input.read("last_hurt_by_player", uuid);
    input.int_or("last_hurt_by_player_memory_time", 0);
    input.read("last_hurt_by_mob", uuid);
    input.int_or("ticks_since_last_hurt_by_mob", 0);
    input.int_or("current_impulse_context_reset_grace_time", 0);
    input.read("current_explosion_impact_pos", vector);
}

fn mob_fields(input: &mut Input) {
    input.boolean_or("CanPickUpLoot", false);
    input.boolean_or("PersistenceRequired", false);
    input.read("drop_chances", drop_chances);
    input.read("leash", leash);
    if input.int_or("home_radius", NO_HOME) >= 0 {
        input.read("home_pos", block_pos);
    }
    input.boolean_or("LeftHanded", false);
    input.read("DeathLootTable", identifier_of);
    input.long_or("DeathLootTableSeed", 0);
    input.boolean_or("NoAI", false);
}

fn drop_chances(tag: &Tag) -> DataResult<'_, ()> {
    codec::map(tag).flat_map(|map| {
        let mut messages = Vec::new();
        let mut failed = Compound::new();
        for (key, value) in map.iter_java_order() {
            let slot = EquipmentSlot::VALUES.iter().any(|slot| slot.name() == key);
            let chance = codec::float(value).flat_map(non_negative_float).into_result();
            if !slot || chance.is_err() {
                failed.insert(key.to_owned(), value.clone());
            }
            if !slot {
                messages.push(format!("Unknown element name: {key}"));
            }
            if let Err(message) = chance {
                messages.push(message);
            }
        }
        if messages.is_empty() {
            return DataResult::Success(());
        }
        messages.reverse();
        DataResult::Error(Message::new(move || format!("{} missed input: {}", messages.join("; "), Tag::Compound(failed))), Some(()))
    })
}

fn non_negative_float<'a>(value: f32) -> DataResult<'a, f32> {
    let least = value.total_cmp(&0.0) != Ordering::Less;
    let most = value.total_cmp(&f32::MAX) != Ordering::Greater;
    if least && most { DataResult::Success(value) } else { DataResult::error(move || format!("Value must be non-negative: {}", float_to_string(value))) }
}

fn leash(tag: &Tag) -> DataResult<'_, ()> {
    let holder = codec::map(tag).flat_map(|map| codec::field(map, "UUID", uuid)).map(|_| ());
    if holder.is_success() {
        return holder;
    }
    match (holder, block_pos(tag).map(|_| ())) {
        (DataResult::Error(holder, _), DataResult::Error(knot, _)) => DataResult::Error(knot.append(holder), None),
        (_, knot) => knot,
    }
}

fn own_fields(name: &str, input: &mut Input) {
    if FISHES.contains(&name) {
        input.boolean_or("FromBucket", false);
    }
    if RAIDERS.contains(&name) {
        raider_fields(input);
    }
    if SPELLCASTERS.contains(&name) {
        input.int_or("SpellTicks", 0);
    }
    if PIGLINS.contains(&name) {
        input.boolean_or("CanPickUpLoot", true);
        input.boolean_or("IsImmuneToZombification", false);
        input.int_or("TimeInOverworld", 0);
    }
    if ZOMBIES.contains(&name) {
        input.boolean_or("IsBaby", false);
        input.boolean_or("CanBreakDoors", false);
    }
    if DROWNING_ZOMBIES.contains(&name) {
        input.int_or("InWaterTime", 0);
        input.int_or("DrownedConversionTime", NOT_CONVERTING);
    }
    if FREEZING_ZOMBIES.contains(&name) {
        input.int_or("FreezingTime", 0);
        input.int_or("FrostbiteConversionTime", NOT_CONVERTING);
    }
    match name {
        SALMON => {
            input.read("type", |tag| named(tag, &SALMON_SIZES));
        }
        ARMADILLO => {
            input.read("state", |tag| named(tag, &ARMADILLO_STATES));
            input.int("scute_time");
        }
        VILLAGER => villager_fields(input),
        ZOMBIE_VILLAGER => zombie_villager_fields(input),
        PILLAGER => inventory(input),
        VINDICATOR => {
            input.boolean_or("Johnny", false);
        }
        RAVAGER => {
            input.int_or("AttackTick", 0);
            input.int_or("StunTick", 0);
            input.int_or("RoarTick", 0);
        }
        PIGLIN => {
            input.boolean_or("IsBaby", false);
            input.boolean_or("CannotHunt", false);
            inventory(input);
        }
        HOGLIN => {
            input.boolean_or("IsImmuneToZombification", false);
            input.int_or("TimeInOverworld", 0);
            input.boolean_or("CannotBeHunted", false);
        }
        ZOGLIN => {
            input.boolean_or("IsBaby", false);
        }
        WANDERING_TRADER => {
            input.read("Offers", decode_offers_reported);
            inventory(input);
            input.int_or("DespawnDelay", 0);
            input.read("wander_target", block_pos);
        }
        ALLAY => {
            inventory(input);
            input.read("listener", vibration_data);
            input.int_or("DuplicationCooldown", 0);
        }
        WARDEN => {
            input.read("listener", vibration_data);
        }
        ENDERMAN => {
            input.read("carriedBlockState", block_state);
        }
        CREAKING => {
            input.read("home_pos", block_pos);
        }
        MOOSHROOM => {
            input.read("stew_effects", |tag| decode_component(&Stored, super::mob::mooshroom::stew_component(), tag));
        }
        COPPER_GOLEM => {
            input.long_or("next_weather_age", -1);
            input.read("weather_state", |tag| named(tag, &COPPER_WEATHER_STATES));
        }
        _ => {}
    }
}

fn mannequin_fields(input: &mut Input) {
    input.read("profile", |tag| decode_component(&Stored, profile_component(), tag));
    input.read("hidden_layers", |tag| codec::list(tag, |part| named(part, &MODEL_PARTS)));
    input.read("main_hand", |tag| named(tag, &ARMS));
    input.read("pose", mannequin_pose);
    input.boolean_or("immovable", false);
    input.boolean_or("hide_description", false);
    input.read("description", |tag| component::decode(&Decoding::new(), tag));
}

fn mannequin_pose(tag: &Tag) -> DataResult<'_, usize> {
    named(tag, &POSES).flat_map(|pose| {
        let name = POSES[pose];
        if MANNEQUIN_POSES.contains(&name) { DataResult::Success(pose) } else { DataResult::error(move || format!("Invalid pose: {name}")) }
    })
}

fn vibration_data(tag: &Tag) -> DataResult<'_, ()> {
    codec::map(tag).flat_map(|map| {
        let mut fields = Fields::new();
        fields.take(codec::field(map, "selector", vibration_selector));
        fields.take(codec::optional_field(map, "event_delay", non_negative_int));
        fields.finish(|| Some(()))
    })
}

fn vibration_selector(tag: &Tag) -> DataResult<'_, ()> {
    codec::map(tag).flat_map(|map| codec::field(map, "tick", codec::long).map(|_| ()))
}

fn non_negative_int(tag: &Tag) -> DataResult<'_, i32> {
    codec::int(tag).flat_map(|value| {
        if value >= 0 {
            DataResult::Success(value)
        } else {
            DataResult::error(move || format!("Value must be non-negative: {value}"))
        }
    })
}

fn inventory(input: &mut Input) {
    input.list("Inventory", ItemStack::decode_reported);
}

fn raider_fields(input: &mut Input) {
    input.read("patrol_target", block_pos);
    input.boolean_or("PatrolLeader", false);
    input.boolean_or("Patrolling", false);
    input.int_or("Wave", 0);
    input.boolean_or("CanJoinRaid", false);
    input.int("RaidId");
}

fn villager_data(tag: &Tag) -> DataResult<'_, ()> {
    codec::map(tag).flat_map(|map| codec::optional_field(map, "level", codec::int).map(|_| ()))
}

fn zombie_villager_fields(input: &mut Input) {
    input.read("VillagerData", villager_data);
    input.boolean_or("VillagerDataFinalized", false);
    input.read("Offers", decode_offers_reported);
    input.read("Gossips", |tag| codec::list(tag, gossip));
    if input.int_or("ConversionTime", NOT_CONVERTING) != NOT_CONVERTING {
        input.read("ConversionPlayer", uuid);
    }
    input.int_or("Xp", 0);
}

fn villager_fields(input: &mut Input) {
    input.read("Offers", decode_offers_reported);
    inventory(input);
    input.read("VillagerData", villager_data);
    input.boolean_or("VillagerDataFinalized", false);
    input.byte_or("FoodLevel", 0);
    input.read("Gossips", |tag| codec::list(tag, gossip));
    input.int_or("Xp", 0);
    input.long_or("LastRestock", 0);
    input.long_or("LastGossipDecay", 0);
    input.int_or("RestocksToday", 0);
}

fn gossip(tag: &Tag) -> DataResult<'_, ()> {
    codec::map(tag).flat_map(|map| {
        let mut fields = Fields::new();
        fields.take(codec::field(map, "Target", uuid));
        fields.take(codec::field(map, "Type", |tag| named(tag, &GOSSIP_TYPES)));
        fields.take(codec::field(map, "Value", positive_int));
        fields.finish(|| Some(()))
    })
}
