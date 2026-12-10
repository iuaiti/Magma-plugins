use calcite_data::attribute_ids::ATTACK_DAMAGE;
use calcite_items::EquipmentSlot;
use calcite_random::RandomSource;

use calcite_data::entity_type_id;

use super::super::spawn::{Circumstances, Jockey, SpawnGroup, SpawnHost, finalize_spawn_in};
use super::super::spawn_gear::{enchant_spawned_equipment, populate_default_armor, wear_halloween_head};
use crate::game::entities::default_stack;
use super::super::conversion::Conversion;
use super::super::living::{health, no_ai};
use super::super::{MobKind, mob_mut};
use super::{Hostile, creeper_life, skeleton, spider};
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::{EffectInstance, INFINITE};

const JOCKEY_CHANCE: i32 = 100;
const PICK_UP_LOOT_CHANCE: f32 = 0.55;
const STONE_SWORD: &str = "minecraft:stone_sword";
const WITHER_ATTACK_DAMAGE: f64 = 4.0;

pub fn tick_start(entity: &mut Entity, effects: &mut Vec<Effect>) -> bool {
    if super::breeze::is_breeze(entity) {
        super::breeze::tick_start(entity);
        return false;
    }
    let yaw = entity.body.rotation[0];
    let Behavior::Mob(mob) = &mut entity.behavior else {
        return false;
    };
    match mob.kind {
        MobKind::Hostile(Hostile::Endermite(_) | Hostile::Silverfish(_)) => {
            mob.living.y_body_rot = yaw;
            false
        }
        MobKind::Hostile(Hostile::Creeper(_)) => creeper_life::tick_swell(entity, effects),
        MobKind::Hostile(Hostile::Skeleton(_)) => freeze(entity, effects),
        _ => false,
    }
}

fn freeze(entity: &mut Entity, effects: &mut Vec<Effect>) -> bool {
    let thinking = !entity.removed && health(&entity.data) > 0.0 && !no_ai(&entity.data);
    let afflicted = entity.freezing_in_powder_snow();
    let silent = entity.data.boolean(SILENT);
    let block = entity.body.block_position();
    let Entity { data, behavior, .. } = entity;
    let MobKind::Hostile(Hostile::Skeleton(skeleton)) = &mut mob_mut(behavior).kind else {
        return false;
    };
    let Some(freezing) = skeleton.freezing.as_mut().filter(|_| thinking) else {
        return false;
    };
    if !freezing.tick(data, afflicted) {
        return false;
    }
    let after = if silent { Vec::new() } else { vec![Effect::LevelEvent(skeleton::STRAY_CONVERSION_EVENT, block, 0)] };
    effects.push(Effect::Convert(Box::new(Conversion { kind: skeleton::STRAY, keep: true, after, grown_from: None, finalized: false })));
    true
}

fn ride_skeleton(entity: &Entity, spawn: &Circumstances, random: &mut impl RandomSource, host: &mut dyn SpawnHost) {
    let Some(mut rider) = entity_type_id(skeleton::SKELETON).and_then(|kind| host.create(kind)) else {
        return;
    };
    rider.body.rotation = [entity.body.rotation[0], 0.0];
    rider.snap_to(entity.body.position);
    finalize_spawn_in(&mut rider, spawn, random, &mut None, host);
    host.mount(Jockey::Rider { rider: Box::new(rider), left: None });
}

pub fn finalize_spider(entity: &mut Entity, spawn: &Circumstances, random: &mut impl RandomSource, group: &mut Option<SpawnGroup>, host: &mut dyn SpawnHost) {
    let MobKind::Hostile(hostile) = &mob_mut(&mut entity.behavior).kind else {
        return;
    };
    if !hostile.spawns_jockeys() {
        return;
    }
    super::super::spawn::finalize_mob(entity, random);
    if random.next_int_bounded(JOCKEY_CHANCE) == 0 {
        ride_skeleton(entity, spawn, random, host);
    }
    let effect = match group {
        None => {
            let effect = spider::spawn_effect(&spawn.hazard, random);
            *group = Some(SpawnGroup::Spider { effect });
            effect
        }
        Some(SpawnGroup::Spider { effect }) => *effect,
        Some(_) => None,
    };
    if let Some(effect) = effect {
        super::super::add_effect(entity, EffectInstance::new(effect, INFINITE, 0, false, true), &mut Vec::new());
    }
}

pub fn tick_end(entity: &mut Entity) {
    let collided = entity.body.horizontal_collision();
    let Entity { data, behavior, .. } = entity;
    if let Behavior::Mob(mob) = behavior
        && let MobKind::Hostile(Hostile::Spider(_)) = mob.kind
    {
        spider::set_climbing(data, collided);
    }
}

pub fn climbing(data: &SynchedData) -> bool {
    spider::is_climbing(data)
}

pub fn ai_step(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let mob = mob_mut(&mut entity.behavior);
    let persistent = mob.persistence_required;
    let MobKind::Hostile(Hostile::Endermite(endermite)) = &mut mob.kind else {
        return;
    };
    if endermite.age(persistent) && !entity.removed {
        entity.removed = true;
        effects.push(Effect::Discard);
    }
}

pub fn finalize_skeleton(entity: &mut Entity, spawn: &Circumstances, random: &mut impl RandomSource) {
    super::super::spawn::finalize_mob(entity, random);
    let hazard = spawn.hazard;
    let mob = mob_mut(&mut entity.behavior);
    let wither = matches!(&mob.kind, MobKind::Hostile(Hostile::Skeleton(skeleton)) if skeleton.breed == skeleton::Breed::Wither);
    if wither {
        mob.equipment.set(EquipmentSlot::MainHand, default_stack(STONE_SWORD));
    } else {
        populate_default_armor(mob, random, &hazard);
        mob.equipment.set(EquipmentSlot::MainHand, default_stack(skeleton::BOW));
        enchant_spawned_equipment(mob, random, &hazard);
    }
    mob.can_pick_up_loot = random.next_float() < PICK_UP_LOOT_CHANCE * hazard.special();
    wear_halloween_head(mob, random);
    if wither {
        mob.living.attributes.set_base(ATTACK_DAMAGE, WITHER_ATTACK_DAMAGE);
    }
    super::reassess_weapon_goal(mob);
}
