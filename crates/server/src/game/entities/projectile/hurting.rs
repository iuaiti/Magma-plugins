use calcite_data::Direction;
use calcite_java::mth::floor;
use calcite_physics::{BlockHitResult, HitResult};

use super::flight::{self, Airspace, Candidate, Party, normalize};
use super::{Landing, Throwable, collision_context, state};
use crate::game::entities::shot;
use crate::game::entities::Entity;
use crate::game::entities::tick::Effect;

const ESCAPE_HEIGHT: i32 = 30;
const BURN_TICKS: i32 = 20;
const TURN_SPEED: f32 = 0.2;

fn escaped(entity: &Entity, max_y: i32) -> bool {
    entity.body.block_position()[1] > max_y + ESCAPE_HEIGHT
}

fn accelerated(delta: [f64; 3], acceleration: f64, inertia: f64) -> [f64; 3] {
    let direction = normalize(delta);
    [0, 1, 2].map(|axis| (delta[axis] + direction[axis] * acceleration) * inertia)
}

pub(super) fn tick<A: Airspace>(entity: &mut Entity, airspace: &A, owner: Option<&Party<A::Target>>, effects: &mut Vec<Effect>) -> Option<Landing<A::Target>> {
    let level = airspace.level();
    let position = entity.body.position;
    let throwable = state(entity).throwable;
    let dangerous = throwable == Throwable::WitherSkull && super::dangerous(&entity.data);
    let inertia = throwable.inertia(entity.in_water(), dangerous);
    entity.body.delta = accelerated(entity.body.delta, state(entity).acceleration, inertia);
    if !level.has_chunk_at(entity.body.block_position()) {
        effects.push(Effect::Discard);
        return None;
    }
    if escaped(entity, level.max_y()) {
        let escape = BlockHitResult::missed(position, Direction::Up, position.map(floor));
        return Some(Landing { hit: HitResult::Miss(escape), from: position });
    }
    let delta = entity.body.delta;
    let left_owner = state(entity).left_owner;
    let owner_root = owner.map(|party| party.root);
    let wind = state(entity).throwable.wind_charge();
    let can_hit = |candidate: &Candidate<A::Target>| {
        (left_owner || owner_root.is_none_or(|root| root != candidate.root)) && !candidate.no_physics && !(wind && super::shields_wind_charges(candidate.struck.kind))
    };
    let area = entity.bounding_box();
    let context = collision_context(entity);
    let hit = flight::hit_on_move(airspace, (position, delta), &area, flight::margin(entity.tick_count), &context, can_hit);
    entity.body.rotation = flight::towards_movement(entity.body.rotation, delta, TURN_SPEED);
    entity.body.position = match &hit {
        HitResult::Miss(_) => [0, 1, 2].map(|axis| position[axis] + delta[axis]),
        hit => hit.location(),
    };
    if let Some((world, level)) = airspace.world() {
        entity.apply_block_effects(world, level, position, effects);
    }
    let moved = entity.bounding_box();
    if !state(entity).has_been_shot {
        let owner = state(entity).owner;
        effects.push(shot(entity, owner));
    }
    let projectile = state(entity);
    projectile.has_been_shot = true;
    if !projectile.left_owner {
        projectile.left_owner = flight::left_party(owner, &moved, delta);
    }
    entity.base_tick(level, effects);
    if state(entity).throwable.fireball() {
        crate::game::entities::mob::ignite(entity, BURN_TICKS);
    }
    (flight::lands(&hit, level) && !entity.removed).then_some(Landing { hit, from: position })
}
