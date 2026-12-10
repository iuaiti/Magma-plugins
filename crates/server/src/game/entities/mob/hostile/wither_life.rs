use calcite_ai::PlayerGlimpse;
use calcite_data::damage_tags::{BYPASSES_INVULNERABILITY, WITHER_IMMUNE_TO};
use calcite_data::entity_is;
use calcite_java::mth::{DEG_TO_RAD, RAD_TO_DEG, atan2, cos, sin};
use calcite_random::{LegacyRandom, RandomSource};

use super::super::mob_mut;
use super::wither::{TARGETS, WITHER, WITHER_FRIENDS, invulnerable_ticks, is_wither, powered, wither_of_mut};
use crate::game::entities::Entities;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;

const VERTICAL_DRAG: f64 = 0.6;
const LIFT: f64 = 0.3;
const LIFT_DAMPING: f32 = 0.6;
const UNPOWERED_HOVER: f64 = 5.0;
const APPROACH_DISTANCE_SQR: f64 = 9.0;
const APPROACH: f64 = 0.3;
const APPROACH_DAMPING: f64 = 0.6;
const TURN_SPEED_SQR: f64 = 0.05;
const NORMALIZE_LIMIT: f64 = 1.0e-5_f32 as f64;
const HEAD_REACH: f64 = 1.3;
const MAIN_HEAD_HEIGHT: f32 = 3.0;
const SIDE_HEAD_HEIGHT: f32 = 2.2;
const POWERED_SMOKE_CHANCE: i32 = 4;
const INVULNERABLE_PARTICLES: i32 = 3;
const DESTROY_BLOCKS_DELAY: i32 = 20;
const IDLE_PENALTY: i32 = 3;
const ARROW_CLASS: &str = "AbstractArrow";
const WIND_CHARGE_CLASS: &str = "WindCharge";
const ICE_BALL_CLASS: &str = "IceBall";
const NETHER_STAR: &str = "minecraft:nether_star";

pub enum Aim {
    Point([f64; 3]),
    Entity(i32),
}

pub struct SkullShot {
    pub position: [f64; 3],
    pub aim: Aim,
    pub dangerous: bool,
    pub rotation: [f32; 2],
}

pub struct WitherBreak {
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub event: [i32; 3],
}

pub fn normalize([x, y, z]: [f64; 3]) -> [f64; 3] {
    let length = (x * x + y * y + z * z).sqrt();
    if length < NORMALIZE_LIMIT { [0.0; 3] } else { [x / length, y / length, z / length] }
}

pub fn head_position([x, y, z]: [f64; 3], y_body_rot: f32, scale: f32, head: usize) -> [f64; 3] {
    let height = if head == 0 { MAIN_HEAD_HEIGHT } else { SIDE_HEAD_HEIGHT };
    let lifted = y + f64::from(height * scale);
    if head == 0 {
        return [x, lifted, z];
    }
    let angle = (y_body_rot + 180.0 * (head as f32 - 1.0)) * DEG_TO_RAD;
    let scale = f64::from(scale);
    [x + f64::from(cos(f64::from(angle))) * HEAD_REACH * scale, lifted, z + f64::from(sin(f64::from(angle))) * HEAD_REACH * scale]
}

fn position_of(store: &Entities, players: &[PlayerGlimpse], id: i32) -> Option<[f64; 3]> {
    if let Some(player) = players.iter().find(|player| player.glimpse.id == id) {
        return Some(player.glimpse.position);
    }
    store.get(id).map(|entity| entity.body.position)
}

pub fn ai_step_start(entity: &mut Entity, store: &Entities, players: &[PlayerGlimpse]) {
    if !is_wither(entity) {
        return;
    }
    let [dx, dy, dz] = entity.body.delta;
    let mut delta = [dx, dy * VERTICAL_DRAG, dz];
    let target = entity.data.int(TARGETS[0]);
    let chased = if target > 0 { position_of(store, players, target) } else { None };
    if let Some([tx, ty, tz]) = chased {
        let [x, y, z] = entity.body.position;
        let max_health = mob_mut(&mut entity.behavior).living.max_health();
        let mut yd = delta[1];
        if y < ty || !powered(&entity.data, max_health) && y < ty + UNPOWERED_HOVER {
            yd = yd.max(0.0);
            yd += LIFT - yd * f64::from(LIFT_DAMPING);
        }
        delta[1] = yd;
        let toward = [tx - x, 0.0, tz - z];
        if toward[0] * toward[0] + toward[2] * toward[2] > APPROACH_DISTANCE_SQR {
            let scale = normalize(toward);
            delta[0] += scale[0] * APPROACH - delta[0] * APPROACH_DAMPING;
            delta[2] += scale[2] * APPROACH - delta[2] * APPROACH_DAMPING;
        }
    }
    entity.body.delta = delta;
    if delta[0] * delta[0] + delta[2] * delta[2] > TURN_SPEED_SQR {
        entity.body.rotation[0] = atan2(delta[2], delta[0]) as f32 * RAD_TO_DEG - 90.0;
    }
}

pub fn ai_step_end(entity: &mut Entity, level_random: &mut LegacyRandom) {
    if !is_wither(entity) {
        return;
    }
    let max_health = mob_mut(&mut entity.behavior).living.max_health();
    let is_powered = powered(&entity.data, max_health);
    let invulnerable = invulnerable_ticks(&entity.data) > 0;
    let random = &mut entity.random;
    for _ in 0..3 {
        for _ in 0..3 {
            random.next_gaussian();
        }
        if is_powered && level_random.next_int_bounded(POWERED_SMOKE_CHANCE) == 0 {
            for _ in 0..3 {
                random.next_gaussian();
            }
        }
    }
    if invulnerable {
        for _ in 0..INVULNERABLE_PARTICLES {
            random.next_gaussian();
            random.next_float();
            random.next_gaussian();
        }
    }
}

pub fn refuses_hurt(entity: &mut Entity, source: &DamageSource, place: &super::super::hurt::Place) -> bool {
    if !is_wither(entity) || super::super::hurt::invulnerable_to(entity, source, place) {
        return false;
    }
    let wither_kind = calcite_data::entity_type_id(WITHER);
    if source.is(WITHER_IMMUNE_TO) || source.causing.as_ref().is_some_and(|causing| Some(causing.kind) == wither_kind) {
        return true;
    }
    if invulnerable_ticks(&entity.data) > 0 && !source.is(BYPASSES_INVULNERABILITY) {
        return true;
    }
    let max_health = mob_mut(&mut entity.behavior).living.max_health();
    let direct = source.direct.as_ref().map(|direct| direct.kind);
    if powered(&entity.data, max_health) && direct.is_some_and(|kind| [ARROW_CLASS, WIND_CHARGE_CLASS, ICE_BALL_CLASS].iter().any(|class| entity_is(kind, class))) {
        return true;
    }
    if source.causing.as_ref().is_some_and(|causing| super::super::hurt::in_entity_tag(causing.kind, WITHER_FRIENDS)) {
        return true;
    }
    let wither = wither_of_mut(entity).expect("only withers get this far");
    if wither.destroy_blocks_tick <= 0 {
        wither.destroy_blocks_tick = DESTROY_BLOCKS_DELAY;
    }
    for idle in &mut wither.idle_head_updates {
        *idle += IDLE_PENALTY;
    }
    false
}

pub fn drop_nether_star(entity: &Entity, effects: &mut Vec<Effect>) {
    if is_wither(entity)
        && let Some(star) = crate::game::entities::default_stack(NETHER_STAR)
    {
        effects.push(Effect::DropLasting(star));
    }
}

pub fn killed_by_wither(kind: usize) -> bool {
    calcite_data::entity_type_id(WITHER) == Some(kind)
}
