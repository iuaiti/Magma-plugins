use calcite_ai::brain::MemoryKind;
use calcite_ai::brain::keys::{HAS_HUNTING_COOLDOWN, PLAY_DEAD_TICKS};
use calcite_ai::brain::mobs::axolotl::PLAY_DEAD_TIME;
use calcite_ai::{LookStyle, MoveStyle, SmoothSwimming};
use calcite_data::damage_type_ids::DRY_OUT;
use calcite_data::entity_data_ids::{AXOLOTL_DATA_PLAYING_DEAD, AXOLOTL_DATA_VARIANT, AXOLOTL_FROM_BUCKET};
use calcite_items::{ItemStack, Value};
use calcite_nbt::{Compound, Tag};
use calcite_pathfinding::{NavigationKind, PathType};
use calcite_protocol::play::EntityValue;
use calcite_random::{LegacyRandom, RandomSource};

use super::ageable::{Ageable, Animal, in_item_tag};
use super::hurt::{Place, hurt};
use super::interact::{Held, held_is, stack_of};
use super::living::{health, no_ai};
use super::navigation::Navigation;
use super::offspring::Inherit;
use super::spawn::SpawnGroup;
use super::voice::{Voice, sound_id};
use super::{MobKind, MobState, mob_mut};
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;
use crate::game::play::body::Footstep;
use crate::game::sounds::NEUTRAL;
use crate::physics::Dimensions;

pub const AXOLOTL: &str = "minecraft:axolotl";
pub const MAX_HEAD_ROT: i32 = 1;
pub const BABY_DIMENSIONS: Dimensions = Dimensions { width: 0.375, height: 0.21, eye_height: 0.093_75 };
pub const VARIANT_NAMES: [&str; 5] = ["lucy", "wild", "gold", "cyan", "blue"];
pub const SPLASH_SOUND: &str = "minecraft:entity.axolotl.splash";
pub const SWIM_SOUND: &str = "minecraft:entity.axolotl.swim";
pub const ATTACK_SOUND: &str = "minecraft:entity.axolotl.attack";
pub const BUCKET: &str = "minecraft:axolotl_bucket";
pub const PICKUP_SOUND: &str = "minecraft:item.bucket.fill_axolotl";
pub const VARIANT_COMPONENT: &str = "minecraft:axolotl/variant";
const COMMON_VARIANTS: [i32; 4] = [0, 1, 2, 3];
const RARE_VARIANTS: [i32; 1] = [4];
const RARE_VARIANT_CHANCE: i32 = 1200;
const GROUP_BABY_SIZE: i32 = 2;
const BABY_START_AGE: i32 = -24000;
const MAX_AIR: i32 = 6000;
const DROWNED_AIR: i32 = -20;
const DRY_OUT_DAMAGE: f32 = 2.0;
const PLAY_DEAD_CHANCE: i32 = 3;
const LOW_HEALTH: f32 = 0.5;
const FOOD: &str = "minecraft:axolotl_food";
const TROPICAL_FISH_BUCKET: &str = "minecraft:tropical_fish_bucket";
const WATER_BUCKET: &str = "minecraft:water_bucket";
const VARIANT: &str = "Variant";
const FROM_BUCKET: &str = "FromBucket";
const AGE: &str = "Age";
const AGE_LOCKED: &str = "AgeLocked";
const HUNTING_COOLDOWN: &str = "HuntingCooldown";
const LOOK_MAX_Y_ROT_FROM_CENTER: i32 = 20;
const SMOOTH_SWIMMING: SmoothSwimming =
    SmoothSwimming { max_turn_x: 85, max_turn_y: 10, in_water_speed_modifier: 0.1, outside_water_speed_modifier: 0.5, apply_gravity: false };

#[derive(Default)]
pub struct Axolotl {
    pub animal: Animal,
}

impl Axolotl {
    pub fn save(data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        put(VARIANT, Tag::Int(variant(data)));
        put(FROM_BUCKET, Tag::Byte(i8::from(from_bucket(data))));
    }

    pub fn load(tag: &Compound, data: &mut SynchedData) {
        set_variant(data, tag.int(VARIANT).map_or(0, by_id));
        set_from_bucket(data, tag.boolean(FROM_BUCKET).unwrap_or(false));
    }
}

pub fn constructed(mob: &mut MobState) {
    mob.navigation = Navigation::of(NavigationKind::Amphibious, &mob.living);
    mob.navigation.malus.set(PathType::Water, 0.0);
    mob.controls.movement.style = MoveStyle::SmoothSwimming(SMOOTH_SWIMMING);
    mob.controls.look.style = LookStyle::SmoothSwimming { max_y_rot_from_center: LOOK_MAX_Y_ROT_FROM_CENTER };
}

pub fn is_axolotl(entity: &Entity) -> bool {
    super::state(entity).is_some_and(|mob| matches!(mob.kind, MobKind::Axolotl(_)))
}

pub fn is_food(item: u32) -> bool {
    in_item_tag(item, FOOD)
}

fn by_id(id: i32) -> i32 {
    if (0..VARIANT_NAMES.len() as i32).contains(&id) { id } else { 0 }
}

pub fn variant(data: &SynchedData) -> i32 {
    data.int(AXOLOTL_DATA_VARIANT)
}

pub fn variant_name(data: &SynchedData) -> &'static str {
    VARIANT_NAMES[by_id(variant(data)) as usize]
}

pub fn set_variant(data: &mut SynchedData, id: i32) {
    data.set(AXOLOTL_DATA_VARIANT, EntityValue::Int(id));
}

pub fn playing_dead(data: &SynchedData) -> bool {
    data.boolean(AXOLOTL_DATA_PLAYING_DEAD)
}

pub fn playing_dead_value(playing: bool) -> (u8, EntityValue) {
    (AXOLOTL_DATA_PLAYING_DEAD, EntityValue::Bool(playing))
}

pub fn from_bucket(data: &SynchedData) -> bool {
    data.boolean(AXOLOTL_FROM_BUCKET)
}

pub fn set_from_bucket(data: &mut SynchedData, from_bucket: bool) {
    data.set(AXOLOTL_FROM_BUCKET, EntityValue::Bool(from_bucket));
}

fn spawn_variant(variants: &[i32], random: &mut impl RandomSource) -> i32 {
    variants[random.next_int_bounded(variants.len() as i32) as usize]
}

pub fn finalize_spawn(entity: &mut Entity, random: &mut impl RandomSource, group: &mut Option<SpawnGroup>) {
    let (pair, size) = match group {
        Some(SpawnGroup::Axolotl { variants, size }) => (variants, size),
        _ => {
            let variants = [spawn_variant(&COMMON_VARIANTS, random), spawn_variant(&COMMON_VARIANTS, random)];
            let SpawnGroup::Axolotl { variants, size } = group.insert(SpawnGroup::Axolotl { variants, size: 0 }) else {
                unreachable!("the group was just made an axolotl group");
            };
            (variants, size)
        }
    };
    let baby = *size >= GROUP_BABY_SIZE;
    let chosen = spawn_variant(&pair[..], random);
    *size += 1;
    set_variant(&mut entity.data, chosen);
    let Entity { data, behavior, .. } = entity;
    if baby && let Some(ageable) = mob_mut(behavior).kind.ageable_mut() {
        ageable.set_age(data, BABY_START_AGE);
    }
}

pub fn offspring(random: &mut LegacyRandom, _mother: &SynchedData, _father: &SynchedData) -> Inherit {
    if random.next_int_bounded(RARE_VARIANT_CHANCE) == 0 {
        spawn_variant(&RARE_VARIANTS, random);
        return Inherit::Mutant;
    }
    if random.next_boolean() { Inherit::Mother } else { Inherit::Father }
}

pub fn pass_on(child: &mut Entity, (mother, father): (&SynchedData, &SynchedData), inherit: Inherit) {
    let variant = match inherit {
        Inherit::Mutant => RARE_VARIANTS[0],
        Inherit::Father => variant(father),
        Inherit::Mother | Inherit::Mixed | Inherit::Foal(_) => variant(mother),
    };
    set_variant(&mut child.data, variant);
    mob_mut(&mut child.behavior).persistence_required = true;
}

pub fn voice(voice: Voice) -> Option<u32> {
    let name = match voice {
        Voice::Hurt => "minecraft:entity.axolotl.hurt",
        Voice::Death => "minecraft:entity.axolotl.death",
        Voice::Ambient | Voice::Eat | Voice::Step => return None,
    };
    Some(sound_id(name))
}

pub fn ambient_voice(data: &SynchedData, in_water: bool) -> Option<u32> {
    if playing_dead(data) {
        return None;
    }
    Some(sound_id(if in_water { "minecraft:entity.axolotl.idle_water" } else { "minecraft:entity.axolotl.idle_air" }))
}

pub fn hurt_roll(entity: &mut Entity, source: &DamageSource, damage: f32) {
    if !is_axolotl(entity) || no_ai(&entity.data) || entity.random.next_int_bounded(PLAY_DEAD_CHANCE) != 0 {
        return;
    }
    let current = health(&entity.data);
    let max = mob_mut(&mut entity.behavior).living.max_health();
    let shaken = (entity.random.next_int_bounded(PLAY_DEAD_CHANCE) as f32) < damage || current / max < LOW_HEALTH;
    let attacked = source.causing.is_some() || source.direct.is_some();
    if !shaken || damage >= current || !entity.in_water() || !attacked || playing_dead(&entity.data) {
        return;
    }
    if let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
        thinker.mind.memories.set(PLAY_DEAD_TICKS, PLAY_DEAD_TIME);
    }
}

pub fn handle_air_supply(entity: &mut Entity, before: i32, place: &Place, effects: &mut Vec<Effect>) {
    if !is_axolotl(entity) || no_ai(&entity.data) {
        return;
    }
    let alive = !entity.removed && health(&entity.data) > 0.0;
    if !alive || entity.in_water() || entity.in_rain(&place.world.levels[place.level]) {
        entity.data.set_air(MAX_AIR);
        return;
    }
    entity.data.set_air(before - 1);
    if entity.data.air() <= DROWNED_AIR {
        entity.data.set_air(0);
        hurt(entity, &DamageSource::of(DRY_OUT.get()), DRY_OUT_DAMAGE, place, effects);
    }
}

pub fn attack_sound(entity: &Entity) -> Option<(Footstep, i32)> {
    if !is_axolotl(entity) || entity.data.boolean(SILENT) {
        return None;
    }
    Some((Footstep { sound: sound_id(ATTACK_SOUND).into(), volume: 1.0, pitch: 1.0, position: entity.body.position }, NEUTRAL))
}

pub fn used_food(held: &ItemStack) -> Held {
    if held_is(held, TROPICAL_FISH_BUCKET) {
        return Held::Filled { result: stack_of(WATER_BUCKET), limit_creative: true };
    }
    Held::Used
}

pub fn variant_value(data: &SynchedData) -> Value {
    Value::Enum(by_id(variant(data)) as u16)
}

pub fn bucket_tags(entity: &Entity, tag: &mut Compound) {
    let mob = super::state(entity).expect("only mobs go into buckets");
    let age = mob.kind.ageable().map_or(0, |ageable| ageable.age);
    tag.insert(AGE.to_owned(), Tag::Int(age));
    tag.insert(AGE_LOCKED.to_owned(), Tag::Byte(i8::from(Ageable::age_locked(&entity.data))));
    let memories = mob.thinker.as_deref().map(|thinker| &thinker.mind.memories);
    if let Some(memories) = memories.filter(|memories| memories.has(MemoryKind::HasHuntingCooldown)) {
        tag.insert(HUNTING_COOLDOWN.to_owned(), Tag::Long(memories.time_until_expiry(MemoryKind::HasHuntingCooldown)));
    }
}

pub fn load_bucket_tags(mob: &mut MobState, data: &mut SynchedData, tag: &Compound) {
    if let Some(ageable) = mob.kind.ageable_mut() {
        ageable.set_age(data, tag.int(AGE).unwrap_or(0));
    }
    Ageable::set_age_locked(data, tag.boolean(AGE_LOCKED).unwrap_or(false));
    if let Some(thinker) = mob.thinker.as_deref_mut() {
        let memories = &mut thinker.mind.memories;
        match tag.long(HUNTING_COOLDOWN) {
            Some(time_to_live) => memories.set_with_expiry(HAS_HUNTING_COOLDOWN, true, time_to_live),
            None => memories.erase(MemoryKind::HasHuntingCooldown),
        }
    }
}
