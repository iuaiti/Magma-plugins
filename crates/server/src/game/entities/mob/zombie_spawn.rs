use calcite_data::attribute_ids::{FOLLOW_RANGE, KNOCKBACK_RESISTANCE, MAX_HEALTH, SPAWN_REINFORCEMENTS};
use calcite_data::entity_type_id;
use calcite_items::EquipmentSlot;
use calcite_random::RandomSource;

use super::living::set_health;
use super::spawn::{Circumstances, Jockey, SpawnGroup, SpawnHost, SpawnReason};
use super::spawn_gear::{Hazard, enchant_spawned_equipment, populate_default_armor, wear_halloween_head};
use super::undead::set_can_break_doors;
use super::zombie::Breed;
use super::{MobKind, MobState};
use crate::game::entities::default_stack;
use crate::game::entities::entity::Entity;
use crate::world::World;

const PICK_UP_LOOT_CHANCE: f32 = 0.55;
const BABY_CHANCE: f32 = 0.05;
const JOCKEY_CHANCE: f32 = 0.05;
const CHICKEN: &str = "minecraft:chicken";
const JOCKEY_REACH: [f64; 3] = [5.0, 3.0, 5.0];
const DOOR_CHANCE: f32 = 0.1;
const HARD_WEAPON_CHANCE: f32 = 0.05;
const WEAPON_CHANCE: f32 = 0.01;
const WEAPON_KINDS: i32 = 6;
const SWORD: &str = "minecraft:iron_sword";
const SPEAR: &str = "minecraft:iron_spear";
const SHOVEL: &str = "minecraft:iron_shovel";
const DROWNED_WEAPON_CHANCE: f64 = 0.9;
const DROWNED_WEAPON_ROLL: i32 = 16;
const DROWNED_TRIDENT_ROLLS: i32 = 10;
const FISHING_ROD: &str = "minecraft:fishing_rod";
const NAUTILUS_SHELL: &str = "minecraft:nautilus_shell";
const NAUTILUS_SHELL_CHANCE: f32 = 0.03;
const REINFORCEMENT_SPREAD: f64 = 0.1_f32 as f64;
const RANDOM_SPAWN_BONUS: &str = "minecraft:random_spawn_bonus";
const KNOCKBACK_SPREAD: f64 = 0.05_f32 as f64;
const FOLLOW_SPREAD: f64 = 1.5;
const ZOMBIE_SPAWN_BONUS: &str = "minecraft:zombie_random_spawn_bonus";
const LEADER_CHANCE: f32 = 0.05;
const LEADER_BONUS: &str = "minecraft:leader_zombie_bonus";
const LEADER_REINFORCEMENT_SPREAD: f64 = 0.25;
const LEADER_REINFORCEMENT_BASE: f64 = 0.5;
const LEADER_HEALTH_SPREAD: f64 = 3.0;
const LEADER_HEALTH_BASE: f64 = 1.0;
const ADD_VALUE: u8 = 0;
const ADD_MULTIPLIED_TOTAL: u8 = 2;

pub fn finalize(entity: &mut Entity, spawn: &Circumstances, random: &mut impl RandomSource, group: &mut Option<SpawnGroup>, host: &mut dyn SpawnHost) {
    finalize_zombie(entity, spawn, random, group, host);
    match breed(entity) {
        Some(Breed::Husk) => {
            if spawn.reason != SpawnReason::Conversion {
                roll_pick_up_loot(entity, random, &spawn.hazard);
            }
            super::husk_caravan::ride_camel_husk(entity, spawn, random, host);
        }
        Some(Breed::Drowned) => {
            hold_shell(super::mob_mut(&mut entity.behavior), random);
            super::nautilus::ride_out(entity, spawn, random, host);
        }
        _ => {}
    }
}

fn hold_shell(mob: &mut MobState, random: &mut impl RandomSource) {
    if mob.equipment.get(EquipmentSlot::OffHand).is_none() && random.next_float() < NAUTILUS_SHELL_CHANCE {
        mob.equipment.set(EquipmentSlot::OffHand, default_stack(NAUTILUS_SHELL));
        mob.equipment.set_guaranteed_drop(EquipmentSlot::OffHand);
    }
}

fn breed(entity: &Entity) -> Option<Breed> {
    match &super::state(entity)?.kind {
        MobKind::Zombie(zombie) => Some(zombie.breed),
        _ => None,
    }
}

fn roll_pick_up_loot(entity: &mut Entity, random: &mut impl RandomSource, hazard: &Hazard) {
    super::mob_mut(&mut entity.behavior).can_pick_up_loot = random.next_float() < PICK_UP_LOOT_CHANCE * hazard.special();
}

fn finalize_zombie(entity: &mut Entity, spawn: &Circumstances, random: &mut impl RandomSource, group: &mut Option<SpawnGroup>, host: &mut dyn SpawnHost) {
    let hazard = spawn.hazard;
    if spawn.reason != SpawnReason::Conversion {
        roll_pick_up_loot(entity, random, &hazard);
    }
    let (baby, can_jockey) = match group {
        Some(SpawnGroup::Zombie { baby, jockey }) => (*baby, *jockey),
        _ => {
            let baby = random.next_float() < BABY_CHANCE;
            *group = Some(SpawnGroup::Zombie { baby, jockey: true });
            (baby, true)
        }
    };
    if baby {
        let Entity { data, behavior, .. } = &mut *entity;
        let mob = super::mob_mut(behavior);
        if let MobKind::Zombie(zombie) = &mut mob.kind {
            zombie.set_baby(data, &mut mob.living, true);
        }
        if can_jockey {
            ride_chicken(entity, spawn, random, host);
        }
    }
    let mob = super::mob_mut(&mut entity.behavior);
    set_can_break_doors(mob, random.next_float() < hazard.special() * DOOR_CHANCE);
    if spawn.reason != SpawnReason::Conversion {
        populate_equipment(mob, random, &hazard);
        enchant_spawned_equipment(mob, random, &hazard);
    }
    wear_halloween_head(mob, random);
    handle_attributes(entity, hazard.special(), spawn.reason);
}

fn ride_chicken(entity: &mut Entity, spawn: &Circumstances, random: &mut impl RandomSource, host: &mut dyn SpawnHost) {
    let Some(chicken) = entity_type_id(CHICKEN) else {
        return;
    };
    if random.next_float() < JOCKEY_CHANCE {
        let area = entity.bounding_box().inflate(JOCKEY_REACH);
        if let Some(vehicle) = host.unridden(chicken, &area) {
            host.mount(Jockey::Existing(vehicle));
        }
        return;
    }
    if random.next_float() >= JOCKEY_CHANCE {
        return;
    }
    let Some(mut mount) = host.create(chicken) else {
        return;
    };
    mount.body.rotation = [entity.body.rotation[0], 0.0];
    mount.snap_to(entity.body.position);
    let jockey_spawn = Circumstances { reason: SpawnReason::Jockey, ..*spawn };
    super::finalize_spawn_in(&mut mount, &jockey_spawn, random, &mut None, host);
    super::make_jockey(&mut mount);
    host.mount(Jockey::New(Box::new(mount)));
    host.witness(entity);
}

fn populate_equipment(mob: &mut MobState, random: &mut impl RandomSource, hazard: &Hazard) {
    if matches!(&mob.kind, MobKind::Zombie(zombie) if zombie.drowned()) {
        roll_drowned_weapon(mob, random);
        return;
    }
    if matches!(&mob.kind, MobKind::Zombie(zombie) if zombie.piglin.is_some()) {
        return super::zombified_piglin::populate_equipment(mob, random);
    }
    if super::frostbite::is_frostbite(&mob.kind) {
        return super::frostbite::populate_equipment(mob, random);
    }
    populate_default_armor(mob, random, hazard);
    roll_weapon(mob, random, hazard);
}

fn roll_drowned_weapon(mob: &mut MobState, random: &mut impl RandomSource) {
    if f64::from(random.next_float()) <= DROWNED_WEAPON_CHANCE {
        return;
    }
    let weapon = if random.next_int_bounded(DROWNED_WEAPON_ROLL) < DROWNED_TRIDENT_ROLLS { super::drowned::TRIDENT } else { FISHING_ROD };
    mob.equipment.set(EquipmentSlot::MainHand, default_stack(weapon));
}

fn roll_weapon(mob: &mut MobState, random: &mut impl RandomSource, hazard: &Hazard) {
    let chance = if hazard.hard() { HARD_WEAPON_CHANCE } else { WEAPON_CHANCE };
    if random.next_float() >= chance {
        return;
    }
    let weapon = match random.next_int_bounded(WEAPON_KINDS) {
        0 => SWORD,
        1 => SPEAR,
        _ => SHOVEL,
    };
    mob.equipment.set(EquipmentSlot::MainHand, default_stack(weapon));
}

pub fn settle_conversion(entity: &mut Entity, world: &World, level: usize) {
    if breed(entity).is_none() {
        return;
    }
    let block = entity.body.position.map(|value| value.floor() as i32);
    let hazard = Hazard { difficulty: world.difficulty, effective: world.effective_difficulty(level, block) };
    handle_attributes(entity, hazard.special(), SpawnReason::Conversion);
}

fn handle_attributes(entity: &mut Entity, special: f32, reason: SpawnReason) {
    let Entity { data, random, behavior, .. } = entity;
    let mob = super::mob_mut(behavior);
    randomize_reinforcements(mob, random);
    let attributes = &mut mob.living.attributes;
    attributes.add_permanent_modifier(KNOCKBACK_RESISTANCE, RANDOM_SPAWN_BONUS, random.next_double() * KNOCKBACK_SPREAD, ADD_VALUE);
    let follow = random.next_double() * FOLLOW_SPREAD * f64::from(special);
    if follow > 1.0 {
        attributes.add_permanent_modifier(FOLLOW_RANGE, ZOMBIE_SPAWN_BONUS, follow, ADD_MULTIPLIED_TOTAL);
    }
    if random.next_float() >= special * LEADER_CHANCE {
        return;
    }
    let reinforcements = random.next_double() * LEADER_REINFORCEMENT_SPREAD + LEADER_REINFORCEMENT_BASE;
    attributes.add_permanent_modifier(SPAWN_REINFORCEMENTS, LEADER_BONUS, reinforcements, ADD_VALUE);
    let health = random.next_double() * LEADER_HEALTH_SPREAD + LEADER_HEALTH_BASE;
    attributes.add_permanent_modifier(MAX_HEALTH, LEADER_BONUS, health, ADD_MULTIPLIED_TOTAL);
    if reason != SpawnReason::Conversion {
        let max = mob.living.max_health();
        set_health(data, &mob.living, max);
    }
    set_can_break_doors(mob, true);
}

fn randomize_reinforcements(mob: &mut MobState, random: &mut impl RandomSource) {
    let chance = match &mob.kind {
        MobKind::Zombie(zombie) if zombie.piglin.is_some() => 0.0,
        _ => random.next_double() * REINFORCEMENT_SPREAD,
    };
    mob.living.attributes.set_base(SPAWN_REINFORCEMENTS, chance);
}
