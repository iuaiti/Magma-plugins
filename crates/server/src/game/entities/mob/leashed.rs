use calcite_ai::{Flag, Home};
use calcite_data::entity_is;

use super::navigation::{LevelView, Navigation, Walker};
use super::{MobState, mob_mut};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::leash::{Around, Holder, Reach, elastic_distance, tick_held};
use crate::game::entities::tick::Effect;

const HOME_MARGIN: i32 = 1;
const WANTED_DISTANCE: f32 = 2.0;
const FOLLOW_SPEED: f64 = 1.0;
const REACH: i32 = 1;
const PATHFINDER_MOB: &str = "PathfinderMob";

pub fn tick(entity: &mut Entity, around: &Around, effects: &mut Vec<Effect>) {
    let Some((reach, holder)) = tick_held(entity, around, effects) else {
        return;
    };
    match reach {
        Reach::Dropped => {}
        Reach::TooFar => mob_mut(&mut entity.behavior).selectors.goals.set_control_flag(Flag::Move, false),
        Reach::Pulled => {
            super::equine::on_elastic_leash_pull(entity, &around.world.levels[around.level], effects);
            super::happy_ghast::on_elastic_leash_pull(entity);
            stay_near(entity, &holder);
        }
        Reach::Close => {
            stay_near(entity, &holder);
            follow(entity, &holder, around);
        }
    }
}

fn stay_near(entity: &mut Entity, holder: &Holder) {
    if !entity_is(entity.kind, PATHFINDER_MOB) {
        return;
    }
    let center = holder.position.map(|value| value.floor() as i32);
    let radius = elastic_distance(entity) as i32 - HOME_MARGIN;
    mob_mut(&mut entity.behavior).home = Some(Home { center, radius });
}

fn follow(entity: &mut Entity, holder: &Holder, around: &Around) {
    if !entity_is(entity.kind, PATHFINDER_MOB) || mob_mut(&mut entity.behavior).panicking || super::allay::is_allay(entity) || super::happy_ghast::is_happy_ghast(entity) {
        return;
    }
    mob_mut(&mut entity.behavior).selectors.goals.set_control_flag(Flag::Move, true);
    let position = entity.body.position;
    let offset = [0, 1, 2].map(|axis| holder.position[axis] - position[axis]);
    let gap = [0, 1, 2].map(|axis| (position[axis] - holder.position[axis]) as f32);
    let distance = (gap[0] * gap[0] + gap[1] * gap[1] + gap[2] * gap[2]).sqrt();
    let length = (offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]).sqrt();
    let direction = if length < f64::from(1.0e-5_f32) { [0.0; 3] } else { offset.map(|value| value / length) };
    let pull = f64::from((distance - WANTED_DISTANCE).max(0.0));
    let target = [0, 1, 2].map(|axis| position[axis] + direction[axis] * pull);
    let speed = super::equine::follow_leash_speed(entity).unwrap_or(FOLLOW_SPEED);
    walk_to(entity, target, around, speed);
}

fn walk_to(entity: &mut Entity, target: [f64; 3], around: &Around, speed: f64) {
    let size = entity.size();
    let passenger = entity.vehicle.is_some();
    let soaking = super::navigation::Soaking::of(&entity.wetness);
    let walks_on_powder_snow = entity.collider().walks_on_powder_snow;
    let on_fire = entity.on_fire();
    let restored = super::state(entity).and_then(|mob| mob.navigation.restored_water_malus);
    let water_hooks = super::navigation::water_hooks(restored, on_fire, &soaking);
    let fall = super::navigation::Fall {
        kind: entity.kind,
        targeting: super::hostility::checked_target(entity, (around.store, around.players), around.world.difficulty).is_some(),
        health: super::living::health(&entity.data),
        max_health: super::state(entity).map_or(0.0, |mob| mob.living.max_health()),
        difficulty: around.world.difficulty,
    };
    let Entity { body, random, behavior, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    let MobState { living, navigation, controls, .. } = &mut **mob;
    let Navigation { path, malus, stands_on_lava, .. } = navigation;
    let view = LevelView { world: around.world, level: around.level };
    let mut cache = around.world.levels[around.level].path_types.borrow_mut();
    let mut walker = Walker {
        body,
        living,
        size,
        movement: &mut controls.movement,
        random,
        malus,
        passenger,
        soaking,
        walks_on_powder_snow,
        stands_on_lava: *stands_on_lava,
        max_fall_distance: super::navigation::max_fall_distance(&fall),
        water_hooks,
        creaking_home: None,
    };
    path.move_to_point(&view, Some(&mut cache), &mut walker, target, REACH, speed);
}
