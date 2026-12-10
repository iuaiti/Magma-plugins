use calcite_data::effect_ids::{POISON, WITHER};
use calcite_data::registry;

use super::super::super::afflictions::add_effect;
use super::super::super::interact::{Held, Interacted, Interactor, Swing};
use super::super::super::voice::sound_id;
use super::super::temper::stop_being_angry;
use super::life::is_bee;
use calcite_data::entity_data_ids::BEE_DATA_FLAGS_ID;
use calcite_protocol::play::EntityValue;

use super::super::super::view::MobCtx;
use super::super::super::{MobKind, mob_mut};
use super::super::Fauna;
use super::super::anger::{NO_ANGER_END_TIME, set_end_time};
use super::{ANGER_SLOT, FLAG_HAS_STUNG, flagged, is_food, set_flag};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::play::EffectInstance;
use crate::game::play::body::Footstep;

const ITEM_REGISTRY: &str = "minecraft:item";
const STING_SOUND: &str = "minecraft:entity.bee.sting";
const OPEN_EYEBLOSSOM: &str = "minecraft:open_eyeblossom";
const CLOSED_EYEBLOSSOM: &str = "minecraft:closed_eyeblossom";
const WITHER_ROSE: &str = "minecraft:wither_rose";
const EYEBLOSSOM_POISON_TICKS: i32 = 25;
const WITHER_ROSE_TICKS: i32 = 40;

fn item_id(name: &str) -> Option<u32> {
    registry(ITEM_REGISTRY)?.id_of(name).map(|id| id as u32)
}

fn flower_effect(item: u32) -> Option<EffectInstance> {
    let is = |name: &str| item_id(name) == Some(item);
    if is(OPEN_EYEBLOSSOM) || is(CLOSED_EYEBLOSSOM) {
        return Some(EffectInstance::new(POISON, EYEBLOSSOM_POISON_TICKS, 0, false, true));
    }
    is(WITHER_ROSE).then(|| EffectInstance::new(WITHER, WITHER_ROSE_TICKS, 0, false, true))
}

#[derive(Clone, Copy)]
pub struct StingBackup {
    flags: u8,
    anger_end: i64,
    anger_target: Option<u128>,
    target: Option<i32>,
}

pub fn tentative_sting(ctx: &mut MobCtx<'_>) -> StingBackup {
    let flags = match ctx.pending(BEE_DATA_FLAGS_ID) {
        EntityValue::Byte(flags) => *flags,
        _ => 0,
    };
    let anger_target = ctx.anger.as_mut().and_then(|anger| anger.anger.target.take());
    let backup = StingBackup { flags, anger_end: ctx.anger_end().unwrap_or(NO_ANGER_END_TIME), anger_target, target: ctx.target.take() };
    ctx.synched.push((BEE_DATA_FLAGS_ID, EntityValue::Byte(flagged(flags, FLAG_HAS_STUNG, true))));
    ctx.set_anger_end(NO_ANGER_END_TIME);
    backup
}

pub fn sting_missed(entity: &mut Entity, backup: StingBackup) {
    entity.data.set(BEE_DATA_FLAGS_ID, EntityValue::Byte(backup.flags));
    set_end_time(&mut entity.data, ANGER_SLOT, backup.anger_end);
    let mob = mob_mut(&mut entity.behavior);
    mob.target = backup.target;
    if let MobKind::Fauna(Fauna::Bee(bee)) = &mut mob.kind {
        bee.anger.target = backup.anger_target;
    }
}

pub fn stung(entity: &mut Entity) -> Option<Footstep> {
    if !is_bee(entity) {
        return None;
    }
    set_flag(&mut entity.data, FLAG_HAS_STUNG, true);
    stop_being_angry(entity, ANGER_SLOT);
    (!entity.data.boolean(SILENT)).then(|| Footstep { sound: sound_id(STING_SOUND).into(), volume: 1.0, pitch: 1.0, position: entity.body.position })
}

pub fn feed_flower(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    if player.held.is_empty() || !is_food(player.held.item) {
        return None;
    }
    let effect = flower_effect(player.held.item)?;
    let mut effects = Vec::new();
    add_effect(entity, effect, &mut effects);
    Some(Interacted { swing: Some(Swing::Predicted), held: Held::Used, effects })
}
