use calcite_math::JavaFloat;
use calcite_ai::{LookStyle, MoveStyle, PlayerGlimpse};
use calcite_data::entity_data_ids::{HAPPY_GHAST_IS_LEASH_HOLDER, HAPPY_GHAST_STAYS_STILL};
use calcite_data::env_ids::{CLOUD_COLOR, CLOUD_HEIGHT};
use calcite_java::mth::wrap_degrees;
use calcite_protocol::play::{self, Path};

use calcite_data::attribute_ids::FLYING_SPEED;

use super::afflictions::heal;
use super::flight::travel_flying_at;
use super::happy_ghast::{MAX_STILL_TIMEOUT, flight_speed, ghast_of, ghast_of_mut, is_happy_ghast, on_still_timeout};
use super::living::health;
use super::voice::sound_id;
use super::{MobKind, mob_mut, state_mut};
use crate::game::entities::Entities;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Footstep, Physique, Place};
use crate::game::sounds::NEUTRAL;
use crate::physics::Aabb;
use crate::world::Level;
use crate::world::random_ticks::Precipitation;

const LOAD_GRACE: i32 = 60;
const LEASH_HOLDER_TICKS: i32 = 5;
const DETECTION_SPREAD: f64 = 1.0;
const DETECTION_FLOOR: f64 = 1.0e-5_f32 as f64;
const FAST_HEALING_TICKS: i32 = 20;
const SLOW_HEALING_TICKS: i32 = 600;
const HEALING: f32 = 1.0;
const CLOUD_THICKNESS: f32 = 4.0;
const RIDDEN_TURN: f32 = 0.08;
const RIDDEN_PITCH: f32 = 0.5;
const FULL_TURN: f32 = 360.0;
const MAX_PITCH: f32 = 90.0;
const GOGGLES_DOWN: &str = "minecraft:entity.happy_ghast.harness_goggles_down";
const GOGGLES_UP: &str = "minecraft:entity.happy_ghast.harness_goggles_up";
const SOUND_VOLUME: f32 = 1.0;
const SOUND_PITCH: f32 = 1.0;

fn position_sync(entity: &Entity) -> Effect {
    let [y_rot, x_rot] = entity.body.rotation;
    let rotation = [y_rot, x_rot, entity.y_head_rot()];
    Effect::ToTrackers(play::entity_position_sync(entity.id, &Path::Linear(entity.body.position), rotation, entity.body.on_ground))
}

pub fn still_timeout(entity: &Entity) -> Option<i32> {
    ghast_of(entity).map(|ghast| ghast.still_timeout)
}

pub fn merged(entity: &Entity, previous: i32, effects: &mut Vec<Effect>) {
    if previous <= 0 && still_timeout(entity).is_some_and(|timeout| timeout > 0) {
        effects.push(position_sync(entity));
    }
}

fn set_still_timeout(entity: &mut Entity, timeout: i32, effects: &mut Vec<Effect>) {
    let Some(ghast) = ghast_of(entity) else {
        return;
    };
    if ghast.still_timeout <= 0 && timeout > 0 {
        effects.push(position_sync(entity));
    }
    if let Some(ghast) = ghast_of_mut(entity) {
        ghast.still_timeout = timeout;
    }
    entity.data.set(HAPPY_GHAST_STAYS_STILL, calcite_protocol::play::EntityValue::Bool(timeout > 0));
}

fn detection_box(entity: &Entity) -> Aabb {
    let area = entity.bounding_box();
    let top = area.max[1];
    let height = area.size_along(1);
    Aabb::new(
        [area.min[0] - DETECTION_SPREAD, top - DETECTION_FLOOR, area.min[2] - DETECTION_SPREAD],
        [area.max[0] + DETECTION_SPREAD, top + height / 2.0, area.max[2] + DETECTION_SPREAD],
    )
}

pub fn player_above(entity: &Entity, store: &Entities, players: &[PlayerGlimpse]) -> bool {
    let area = detection_box(entity);
    players.iter().filter(|player| !player.spectator).any(|player| {
        let root = match player.vehicle {
            Some(vehicle) => store.get(store.root_vehicle(vehicle)),
            None => None,
        };
        match root {
            Some(root) if is_happy_ghast(root) => false,
            Some(root) => area.contains(root.body.position),
            None => player.vehicle.is_none() && area.contains(player.glimpse.position),
        }
    })
}

pub fn ai_step_start(entity: &mut Entity) {
    if !is_happy_ghast(entity) {
        return;
    }
    let still = on_still_timeout(entity);
    let Some(mob) = state_mut(entity) else {
        return;
    };
    if let MoveStyle::Ghast { stopped, .. } = &mut mob.controls.movement.style {
        *stopped = still;
    }
    if let LookStyle::HappyGhast { still: looking_still } = &mut mob.controls.look.style {
        *looking_still = still;
    }
    if let MobKind::HappyGhast(ghast) = &mut mob.kind {
        ghast.precise = still;
    }
}

fn in_clouds(entity: &Entity, level: &Level) -> bool {
    let position = entity.body.position;
    if level.attribute(CLOUD_COLOR, position).argb()[3] == 0.0 {
        return false;
    }
    let bottom = level.attribute(CLOUD_HEIGHT, position).float();
    if position[1] + f64::from(entity.size().height) < f64::from(bottom) {
        return false;
    }
    position[1] <= f64::from(bottom + CLOUD_THICKNESS)
}

pub fn heal_continuously(entity: &mut Entity, level: &Level) {
    if !is_happy_ghast(entity) || entity.removed {
        return;
    }
    let mob = mob_mut(&mut entity.behavior);
    let current = health(&entity.data);
    if current <= 0.0 || mob.living.death_time != 0 || mob.living.max_health() == current {
        return;
    }
    let fast = in_clouds(entity, level) || level.precipitation_at(entity.body.block_position()) != Precipitation::None;
    let period = if fast { FAST_HEALING_TICKS } else { SLOW_HEALING_TICKS };
    if entity.tick_count % period == 0 {
        heal(entity, HEALING);
    }
}

pub fn tick_end(entity: &mut Entity, store: &Entities, players: &[PlayerGlimpse], effects: &mut Vec<Effect>) {
    let tick_count = entity.tick_count;
    let Some(ghast) = ghast_of_mut(entity) else {
        return;
    };
    if ghast.leash_holder_time > 0 {
        ghast.leash_holder_time -= 1;
    }
    let holding = ghast.leash_holder_time > 0;
    let timeout = ghast.still_timeout;
    entity.data.set(HAPPY_GHAST_IS_LEASH_HOLDER, calcite_protocol::play::EntityValue::Bool(holding));
    if timeout > 0 {
        let left = if tick_count > LOAD_GRACE { timeout - 1 } else { timeout };
        set_still_timeout(entity, left, effects);
    }
    if player_above(entity, store, players) {
        set_still_timeout(entity, MAX_STILL_TIMEOUT, effects);
    }
}

pub fn notify_leash_holder(entity: &mut Entity) {
    if let Some(ghast) = ghast_of_mut(entity) {
        ghast.leash_holder_time = LEASH_HOLDER_TICKS;
    }
}

fn goggles(entity: &Entity, sound: &str) -> Option<Effect> {
    goggles_step(entity, sound).map(|step| Effect::Sound(step, NEUTRAL))
}

fn goggles_step(entity: &Entity, sound: &str) -> Option<Footstep> {
    let step = Footstep { sound: sound_id(sound).into(), volume: SOUND_VOLUME, pitch: SOUND_PITCH, position: entity.body.position };
    (!entity.data.boolean(SILENT)).then_some(step)
}

pub fn goggles_on_leaving(carrier: &Entity, rider: i32) -> Option<Footstep> {
    (is_happy_ghast(carrier) && carrier.passengers == [rider]).then(|| goggles_step(carrier, GOGGLES_UP)).flatten()
}

pub fn passengers_changed(entity: &mut Entity, player_above: bool, effects: &mut Vec<Effect>) {
    let Some(ghast) = ghast_of(entity) else {
        return;
    };
    let (known, now) = (ghast.known_passengers, entity.passengers.len());
    if now > known {
        boarded(entity, known == 0, player_above, effects);
    } else if now < known {
        unboarded(entity, effects);
    }
    if let Some(ghast) = ghast_of_mut(entity) {
        ghast.known_passengers = now;
    }
}

fn boarded(entity: &mut Entity, was_empty: bool, player_above: bool, effects: &mut Vec<Effect>) {
    if was_empty {
        effects.extend(goggles(entity, GOGGLES_DOWN));
    }
    let timeout = ghast_of(entity).map_or(0, |ghast| ghast.still_timeout);
    if !player_above {
        set_still_timeout(entity, 0, effects);
    } else if timeout > MAX_STILL_TIMEOUT {
        set_still_timeout(entity, MAX_STILL_TIMEOUT, effects);
    }
}

fn unboarded(entity: &mut Entity, effects: &mut Vec<Effect>) {
    set_still_timeout(entity, MAX_STILL_TIMEOUT, effects);
    if entity.passengers.is_empty() {
        mob_mut(&mut entity.behavior).home = None;
        effects.extend(goggles(entity, GOGGLES_UP));
    }
}

pub fn tick_ridden(entity: &mut Entity, [controller_y_rot, controller_x_rot]: [f32; 2]) -> bool {
    if !is_happy_ghast(entity) {
        return false;
    }
    let body = &mut entity.body;
    let y_rot = body.rotation[0] + wrap_degrees(controller_y_rot - body.rotation[0]) * RIDDEN_TURN;
    let x_rot = controller_x_rot * RIDDEN_PITCH;
    if y_rot.is_finite() {
        body.rotation[0] = y_rot % FULL_TURN;
    }
    if x_rot.is_finite() {
        body.rotation[1] = (x_rot % FULL_TURN % FULL_TURN).java_clamp(-MAX_PITCH, MAX_PITCH);
    }
    body.head = y_rot;
    let living = &mut mob_mut(&mut entity.behavior).living;
    living.y_rot_o = y_rot;
    living.y_body_rot = y_rot;
    true
}

pub fn travel(entity: &mut Entity, place: &Place, physique: &Physique, input: [f32; 3]) -> bool {
    if !is_happy_ghast(entity) {
        return false;
    }
    let speed = flight_speed(mob_mut(&mut entity.behavior).living.attributes.value(FLYING_SPEED));
    travel_flying_at(entity, place, physique, input, [speed; 2]);
    true
}

pub fn face_rider(entity: &mut Entity) {
    if !is_happy_ghast(entity) || entity.passengers.is_empty() {
        return;
    }
    let y_rot = entity.body.rotation[0];
    entity.body.head = y_rot;
    mob_mut(&mut entity.behavior).living.y_body_rot = y_rot;
}
