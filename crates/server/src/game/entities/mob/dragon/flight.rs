use calcite_math::JavaFloat;
use calcite_java::mth;
use calcite_random::RandomSource;
use calcite_world::HeightmapKind;

use super::soaring::{center_distance_sqr, podium_top};
use super::{Arena, Me, Part, Phase};
use super::DragonAct;
use super::walls::Walls;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::game_event;
use crate::game::entities::mob::gaze::{dot, normalize};
use crate::game::entities::mob::living::{health, no_ai, set_health};
use crate::game::entities::tick::Effect;
use crate::game::play::body::view_vector;
use crate::physics::Aabb;

const FLAP: &str = "minecraft:flap";
const FLAP_THRESHOLD: f32 = -0.3;
const SITTING_FLAP: f32 = 0.1;
const IDLE_FLAP: f32 = 0.5;
const FLAP_BASE: f32 = 0.2;
const FLAP_SCALE: f32 = 10.0;
const CRYSTAL_CHANCE: i32 = 10;
const CRYSTAL_REACH: f64 = 32.0;
const HEAL_INTERVAL: i32 = 10;
const LIFT: f64 = 0.1;
const ALIGN_BIAS: f32 = 0.5;
const ALIGN_SCALE: f32 = 1.5;
const TURN_LIMIT: f32 = 50.0;
const TURN_DAMPING: f32 = 0.8;
const TURN_STEP: f32 = 0.1;
const STILL: f32 = 1.0E-5;
const THRUST: f32 = 0.06;
const WALL_DRAG: f32 = 0.8;
const SLIDE_BASE: f64 = 0.8;
const SLIDE_SCALE: f64 = 0.15;
const VERTICAL_DRAG: f32 = 0.91;
const WING_REACH: [f64; 3] = [4.0, 2.0, 4.0];
const WING_DROP: [f64; 3] = [0.0, -2.0, 0.0];
const BITE_REACH: [f64; 3] = [1.0; 3];
const SITTING_HEAD_DROP: f32 = -1.0;
const SITTING_PITCH: f32 = -45.0;
const LANDING_ROT_SCALE: f32 = 1.5;
const LANDING_PITCH_SCALE: f32 = 5.0;
const LANDING_REACH: f32 = 6.0;

fn sin(radians: f32) -> f32 {
    mth::sin(f64::from(radians))
}

fn cos(radians: f32) -> f32 {
    mth::cos(f64::from(radians))
}

fn flapping(old: f32, now: f32) -> bool {
    let tau = std::f32::consts::PI * 2.0;
    cos(old * tau) <= FLAP_THRESHOLD && cos(now * tau) >= FLAP_THRESHOLD
}

pub fn ai_step(entity: &mut Entity, arena: &Arena, effects: &mut Vec<Effect>) {
    if steer(entity, arena, effects) && super::dragon_of(entity).is_some_and(|dragon| dragon.fight) {
        effects.push(super::life::seen(entity));
    }
}

fn steer(entity: &mut Entity, arena: &Arena, effects: &mut Vec<Effect>) -> bool {
    let Some(dragon) = super::dragon_of(entity) else {
        return false;
    };
    if flapping(dragon.o_flap_time, dragon.flap_time) {
        effects.push(game_event(entity, FLAP));
    }
    let uuid = entity.uuid;
    let reach = entity.bounding_box().inflate([CRYSTAL_REACH; 3]);
    let dying = health(&entity.data) <= 0.0;
    let idle = no_ai(&entity.data);
    let Some(mut me) = Me::of(entity) else {
        return false;
    };
    if !me.dragon.fight && arena.fight.is_some_and(|fight| fight.dragon == Some(uuid)) {
        me.dragon.fight = true;
    }
    let arena = &Arena { fight: arena.fight.filter(|_| me.dragon.fight), ..*arena };
    me.dragon.o_flap_time = me.dragon.flap_time;
    if dying {
        for _ in 0..3 {
            me.random.next_float();
        }
        return false;
    }
    check_crystals(&mut me, arena, reach);
    let delta = me.body.delta;
    let horizontal = (delta[0] * delta[0] + delta[2] * delta[2]).sqrt() as f32;
    let flap_speed = FLAP_BASE / (horizontal * FLAP_SCALE + 1.0) * 2.0_f64.powf(delta[1]) as f32;
    if me.dragon.phases.current().sitting() {
        me.dragon.flap_time += SITTING_FLAP;
    } else if me.dragon.in_wall {
        me.dragon.flap_time += flap_speed * 0.5;
    } else {
        me.dragon.flap_time += flap_speed;
    }
    me.body.rotation[0] = mth::wrap_degrees(me.body.rotation[0]);
    if idle {
        me.dragon.flap_time = IDLE_FLAP;
        return false;
    }
    let (y, y_rot) = (me.body.position[1], me.y_rot());
    me.dragon.history.record(y, y_rot);
    let before = me.dragon.phases.current();
    super::soaring::tick(&mut me, arena, effects);
    if me.dragon.phases.current() != before {
        super::soaring::tick(&mut me, arena, effects);
    }
    fly(&mut me);
    me.living.y_body_rot = me.y_rot();
    place_parts(&mut me, effects);
    let mut walls = Walls::default();
    let hits = [Part::Head, Part::Neck, Part::Body].map(|part| {
        let area = me.dragon.part_box(part);
        walls.check(arena, area, me.random, effects)
    });
    me.dragon.in_wall = hits.iter().any(|&hit| hit);
    true
}

fn check_crystals(me: &mut Me, arena: &Arena, area: Aabb) {
    if let Some(crystal) = me.dragon.nearest_crystal {
        if arena.store.get(crystal).is_none_or(|crystal| crystal.removed) {
            me.dragon.nearest_crystal = None;
        } else if me.tick_count % HEAL_INTERVAL == 0 {
            let health = health(me.data);
            if health < me.living.max_health() {
                set_health(me.data, me.living, health + 1.0);
            }
        }
    }
    if me.random.next_int_bounded(CRYSTAL_CHANCE) != 0 {
        return;
    }
    let position = me.position();
    let mut nearest = None;
    let mut closest = f64::MAX;
    for id in arena.store.search(&area) {
        let Some(crystal) = arena.store.get(id).filter(|entity| matches!(entity.behavior, Behavior::Crystal)) else {
            continue;
        };
        let [x, y, z] = crystal.body.position;
        let (dx, dy, dz) = (x - position[0], y - position[1], z - position[2]);
        let distance = dx * dx + dy * dy + dz * dz;
        if distance < closest {
            closest = distance;
            nearest = Some(id);
        }
    }
    me.dragon.nearest_crystal = nearest;
}

fn fly(me: &mut Me) {
    let phase = me.dragon.phases.current();
    let Some(target) = me.dragon.phases.target() else {
        return;
    };
    let [x, y, z] = me.position();
    let (xdd, mut ydd, zdd) = (target[0] - x, target[1] - y, target[2] - z);
    let distance = xdd * xdd + ydd * ydd + zdd * zdd;
    let max = f64::from(phase.fly_speed());
    let horizontal = (xdd * xdd + zdd * zdd).sqrt();
    if horizontal > 0.0 {
        ydd = (ydd / horizontal).java_clamp(-max, max);
    }
    let lift = ydd * LIFT;
    if lift.is_finite() {
        me.body.delta[1] += lift;
    }
    me.body.rotation[0] = mth::wrap_degrees(me.body.rotation[0]);
    let aim = normalize([xdd, target[1] - y, zdd]);
    let yaw = me.y_rot() * mth::DEG_TO_RAD;
    let facing = normalize([f64::from(sin(yaw)), me.body.delta[1], f64::from(-cos(yaw))]);
    let alignment = ((dot(facing, aim) as f32 + ALIGN_BIAS) / ALIGN_SCALE).max(0.0);
    if xdd.abs() > f64::from(STILL) || zdd.abs() > f64::from(STILL) {
        let heading = 180.0 - mth::atan2(xdd, zdd) as f32 * mth::RAD_TO_DEG - me.y_rot();
        let turn = mth::wrap_degrees(heading).java_clamp(-TURN_LIMIT, TURN_LIMIT);
        let delta = me.body.delta;
        let speed = (delta[0] * delta[0] + delta[2] * delta[2]).sqrt() as f32;
        me.dragon.y_rot_a *= TURN_DAMPING;
        me.dragon.y_rot_a += turn * phase.turn_speed(speed);
        me.body.rotation[0] += me.dragon.y_rot_a * TURN_STEP;
    }
    let span = (2.0 / (distance + 1.0)) as f32;
    me.body.move_relative(THRUST * (alignment * span + (1.0 - span)), [0.0, 0.0, -1.0]);
    let scale = if me.dragon.in_wall { f64::from(WALL_DRAG) } else { 1.0 };
    let step = me.body.delta.map(|axis| axis * scale);
    me.body.position = [0, 1, 2].map(|axis| me.body.position[axis] + step[axis]);
    let actual = normalize(me.body.delta);
    let slide = SLIDE_BASE + SLIDE_SCALE * (dot(actual, facing) + 1.0) / 2.0;
    me.body.delta = [me.body.delta[0] * slide, me.body.delta[1] * f64::from(VERTICAL_DRAG), me.body.delta[2] * slide];
}

fn set_part(me: &mut Me, part: Part, [dx, dy, dz]: [f64; 3]) {
    let [x, y, z] = me.position();
    me.dragon.parts[part.index()] = [x + dx, y + dy, z + dz];
}

fn head_y_offset(me: &Me) -> f32 {
    if me.dragon.phases.current().sitting() {
        return SITTING_HEAD_DROP;
    }
    (me.dragon.history.get(5).y - me.dragon.history.get(0).y) as f32
}

fn place_parts(me: &mut Me, effects: &mut Vec<Effect>) {
    let history = &me.dragon.history;
    let tilt = (history.get(5).y - history.get(10).y) as f32 * 10.0 * mth::DEG_TO_RAD;
    let (cc_tilt, ss_tilt) = (cos(tilt), sin(tilt));
    let rot1 = me.y_rot() * mth::DEG_TO_RAD;
    let (ss1, cc1) = (sin(rot1), cos(rot1));
    set_part(me, Part::Body, [f64::from(ss1 * 0.5), 0.0, f64::from(-cc1 * 0.5)]);
    set_part(me, Part::Wing1, [f64::from(cc1 * 4.5), 2.0, f64::from(ss1 * 4.5)]);
    set_part(me, Part::Wing2, [f64::from(cc1 * -4.5), 2.0, f64::from(ss1 * -4.5)]);
    if me.living.hurt_time <= 0 {
        let sitting = me.dragon.phases.current().sitting();
        let body = me.dragon.part_box(Part::Body);
        let center = [(body.min[0] + body.max[0]) / 2.0, (body.min[2] + body.max[2]) / 2.0];
        for wing in [Part::Wing1, Part::Wing2] {
            let area = me.dragon.part_box(wing).inflate(WING_REACH).moved(WING_DROP);
            effects.push(Effect::Dragon(DragonAct::Wing { area, center, sitting }));
        }
        for part in [Part::Head, Part::Neck] {
            effects.push(Effect::Dragon(DragonAct::Bite(me.dragon.part_box(part).inflate(BITE_REACH))));
        }
    }
    let turn = me.y_rot() * mth::DEG_TO_RAD - me.dragon.y_rot_a * 0.01;
    let (ss2, cc2) = (sin(turn), cos(turn));
    let lift = head_y_offset(me);
    set_part(me, Part::Head, [f64::from(ss2 * 6.5 * cc_tilt), f64::from(lift + ss_tilt * 6.5), f64::from(-cc2 * 6.5 * cc_tilt)]);
    set_part(me, Part::Neck, [f64::from(ss2 * 5.5 * cc_tilt), f64::from(lift + ss_tilt * 5.5), f64::from(-cc2 * 5.5 * cc_tilt)]);
    let p1 = me.dragon.history.get(5);
    for (index, part) in [Part::Tail1, Part::Tail2, Part::Tail3].into_iter().enumerate() {
        let p0 = me.dragon.history.get(12 + index as i32 * 2);
        let rot = me.y_rot() * mth::DEG_TO_RAD + mth::wrap_degrees_double(f64::from(p0.y_rot - p1.y_rot)) as f32 * mth::DEG_TO_RAD;
        let (ss, cc) = (sin(rot), cos(rot));
        let reach = (index as f32 + 1.0) * 2.0;
        let x = -(ss1 * 1.5 + ss * reach) * cc_tilt;
        let y = p0.y - p1.y - f64::from((reach + 1.5) * ss_tilt) + 1.5;
        let z = (cc1 * 1.5 + cc * reach) * cc_tilt;
        set_part(me, part, [f64::from(x), y, f64::from(z)]);
    }
}

pub fn head_look(me: &Me, arena: &Arena) -> [f64; 3] {
    let phase = me.dragon.phases.current();
    let head = me.body.head;
    match phase {
        Phase::Landing | Phase::Takeoff => {
            let egg = podium_top(arena, HeightmapKind::MotionBlockingNoLeaves);
            let distance = ((center_distance_sqr(egg, me.position()).sqrt() as f32) / 4.0).max(1.0);
            let lift = LANDING_REACH / distance;
            view_vector(-lift * LANDING_ROT_SCALE * LANDING_PITCH_SCALE, head)
        }
        _ if phase.sitting() => view_vector(SITTING_PITCH, head),
        _ => view_vector(me.body.rotation[1], head),
    }
}
