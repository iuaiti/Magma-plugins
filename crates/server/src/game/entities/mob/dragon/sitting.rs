use calcite_data::damage_tags::CANNOT_HURT_PERCHING_ENDER_DRAGON;
use calcite_math::JavaFloat;
use calcite_java::mth;

use super::sight::{Combat, nearest_player};
use super::soaring::strafe_player;
use super::{Arena, Dragon, Me, Part, Phase};
use super::DragonAct;
use crate::game::entities::mob::gaze::{dot, normalize};
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;

const FLAME_DURATION: i32 = 200;
const FLAME_ATTACKS: i32 = 4;
const WARMUP: i32 = 10;
const FLAME_RADIUS: f64 = 5.0;
const SCAN_IDLE: i32 = 100;
const SCAN_PATIENCE: i32 = 25;
const SCAN_HEIGHT: f64 = 10.0;
const SCAN_CONE: f32 = 10.0;
const ANGLE_BIAS: f32 = 0.5;
const TURN_CLAMP: f64 = 100.0;
const TURN_LIMIT: f32 = 40.0;
const TURN_SPEED: f32 = 0.7;
const TURN_DAMPING: f32 = 0.8;
const ROAR_DURATION: i32 = 40;
const SCAN: Combat = Combat { range: Some(20.0), line_of_sight: true };
const CHARGE: Combat = Combat { range: Some(150.0), line_of_sight: true };
const IGNITE_TICKS: i32 = 20;

pub fn roar(me: &mut Me, effects: &mut Vec<Effect>) {
    let ticks = me.dragon.phases.attacking_ticks;
    me.dragon.phases.attacking_ticks += 1;
    if ticks >= ROAR_DURATION {
        me.set_phase(Phase::SittingFlaming, effects);
    }
}

pub fn flame(me: &mut Me, arena: &Arena, effects: &mut Vec<Effect>) {
    me.dragon.phases.flaming.ticks += 1;
    let ticks = me.dragon.phases.flaming.ticks;
    if ticks >= FLAME_DURATION {
        let next = if me.dragon.phases.flaming.count >= FLAME_ATTACKS { Phase::Takeoff } else { Phase::SittingScanning };
        me.set_phase(next, effects);
        return;
    }
    if ticks != WARMUP {
        return;
    }
    let [hx, hy, hz] = me.part(Part::Head);
    let [x, _, z] = me.position();
    let look = normalize([hx - x, 0.0, hz - z]);
    let cx = hx + look[0] * FLAME_RADIUS / 2.0;
    let cz = hz + look[2] * FLAME_RADIUS / 2.0;
    let initial = hy + f64::from(Part::Head.size()[1]) * 0.5;
    let mut y = initial;
    let mut pos = [mth::floor(cx), mth::floor(y), mth::floor(cz)];
    while arena.level.block(pos).is_air() {
        y -= 1.0;
        if y < 0.0 {
            y = initial;
            break;
        }
        pos = [mth::floor(cx), mth::floor(y), mth::floor(cz)];
    }
    let y = f64::from(mth::floor(y) + 1);
    effects.push(Effect::Dragon(DragonAct::Flame([cx, y, cz])));
}

pub fn scan(me: &mut Me, arena: &Arena, effects: &mut Vec<Effect>) {
    me.dragon.phases.scanning_time += 1;
    let height = me.position()[1];
    let origin = me.position();
    let target = nearest_player(me, arena, SCAN, origin, |player| (player.glimpse.position[1] - height).abs() <= SCAN_HEIGHT);
    if let Some(target) = target {
        if me.dragon.phases.scanning_time > SCAN_PATIENCE {
            me.set_phase(Phase::SittingAttacking, effects);
            return;
        }
        let [tx, _, tz] = target.glimpse.position;
        let [x, _, z] = me.position();
        let aim = normalize([tx - x, 0.0, tz - z]);
        let yaw = me.y_rot() * mth::DEG_TO_RAD;
        let facing = normalize([f64::from(mth::sin(f64::from(yaw))), 0.0, f64::from(-mth::cos(f64::from(yaw)))]);
        let cosine = dot(facing, aim) as f32;
        let angle = mth::rad_to_deg(calcite_math::acos(f64::from(cosine))) as f32 + ANGLE_BIAS;
        if angle < 0.0 || angle > SCAN_CONE {
            let [hx, _, hz] = me.part(Part::Head);
            let (xa, za) = (tx - hx, tz - hz);
            let heading = 180.0 - mth::rad_to_deg(mth::atan2(xa, za)) - f64::from(me.y_rot());
            let delta = mth::wrap_degrees_double(heading).java_clamp(-TURN_CLAMP, TURN_CLAMP);
            me.dragon.y_rot_a *= TURN_DAMPING;
            let rot_speed = (xa * xa + za * za).sqrt() as f32 + 1.0;
            let distance = rot_speed.min(TURN_LIMIT);
            me.dragon.y_rot_a += delta as f32 * (TURN_SPEED / distance / rot_speed);
            me.body.rotation[0] += me.dragon.y_rot_a;
        }
        return;
    }
    if me.dragon.phases.scanning_time < SCAN_IDLE {
        return;
    }
    let charged = nearest_player(me, arena, CHARGE, origin, |_| true);
    me.set_phase(Phase::Takeoff, effects);
    if let Some(player) = charged {
        me.set_phase(Phase::ChargingPlayer, effects);
        me.dragon.phases.charge.target = Some(player.glimpse.position);
    }
}

pub fn on_hurt(dragon: &Dragon, source: &DamageSource, damage: f32, effects: &mut Vec<Effect>) -> f32 {
    if !matches!(dragon.phases.current(), Phase::SittingFlaming | Phase::SittingScanning | Phase::SittingAttacking) {
        return damage;
    }
    if !source.is(CANNOT_HURT_PERCHING_ENDER_DRAGON) {
        return damage;
    }
    if let Some(direct) = source.direct.as_ref() {
        effects.push(Effect::Dragon(DragonAct::Ignite(direct.entity_id, IGNITE_TICKS)));
    }
    0.0
}

pub fn on_crystal_destroyed(me: &mut Me, arena: &Arena, player: Option<calcite_ai::PlayerGlimpse>, effects: &mut Vec<Effect>) {
    if me.dragon.phases.current() != Phase::HoldingPattern {
        return;
    }
    if let Some(player) = player.filter(|player| !player.invulnerable && player.seen_by_anyone) {
        strafe_player(me, arena, player, effects);
    }
}
