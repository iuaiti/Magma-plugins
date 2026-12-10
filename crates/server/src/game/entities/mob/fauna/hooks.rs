use calcite_random::RandomSource;

use super::super::{MobKind, MobState};
use super::{Fauna, Temperament, anger, bee, feline, is_turtle, lay_egg_events, parrot, shake, update_persistent_anger};

fn wolf(entity: &crate::game::entities::entity::Entity) -> bool {
    matches!(super::super::state(entity).map(|mob| &mob.kind), Some(MobKind::Fauna(Fauna::Wolf(_))))
}

pub fn tame_wolf_owner(entity: &crate::game::entities::entity::Entity) -> Option<Option<u128>> {
    (wolf(entity) && super::is_tame(&entity.data)).then(|| super::pet::owner(&entity.data))
}

pub fn refuses_leash(entity: &crate::game::entities::entity::Entity, game_time: i64) -> bool {
    wolf(entity) && super::wolf::angry(&entity.data, game_time)
}

fn target_position(around: &Temperament, id: i32) -> Option<[f64; 3]> {
    match around.players.iter().find(|player| player.glimpse.id == id) {
        Some(player) if player.creative || player.spectator => None,
        Some(player) => Some(player.glimpse.position),
        None => around.store.get(id).map(|entity| entity.body.position),
    }
}

fn hive_valid(entity: &crate::game::entities::entity::Entity, world: &crate::world::World, level: usize) -> bool {
    let Some(MobKind::Fauna(Fauna::Bee(bee))) = super::super::state(entity).map(|mob| &mob.kind) else {
        return false;
    };
    let here = entity.body.block_position();
    bee.mind.hive_pos.is_some_and(|hive| {
        let [dx, dy, dz] = [0, 1, 2].map(|axis| f64::from(hive[axis]) - f64::from(here[axis]));
        dx * dx + dy * dy + dz * dz < f64::from(bee::TOO_FAR_DISTANCE * bee::TOO_FAR_DISTANCE) && world.levels[level].hive_room(hive).is_some()
    })
}

fn bee_ai_step(entity: &mut crate::game::entities::entity::Entity, around: &Temperament, (world, level): (&crate::world::World, usize)) {
    let position = entity.body.position;
    let target_distance_sqr = super::super::state(entity).and_then(|mob| mob.target).and_then(|id| target_position(around, id)).map(|target| {
        let [dx, dy, dz] = [0, 1, 2].map(|axis| target[axis] - position[axis]);
        dx * dx + dy * dy + dz * dz
    });
    let angry = anger::is_angry(anger::end_time(&entity.data, bee::ANGER_SLOT), around.game_time);
    let moment = bee::Moment { tick_count: entity.tick_count, angry, target_distance_sqr, hive_valid: hive_valid(entity, world, level) };
    bee::ai_step(entity, &moment);
}

pub fn bee_custom_server_ai_step(ctx: &mut super::super::view::MobCtx<'_>) {
    bee::custom_server_ai_step(ctx);
}

pub fn bee_after_think(entity: &mut crate::game::entities::entity::Entity, place: &super::super::hurt::Place, effects: &mut Vec<crate::game::entities::tick::Effect>) {
    bee::after_think(entity, place, effects);
}

pub fn bee_mind(entity: &crate::game::entities::entity::Entity) -> Option<&calcite_ai::BeeMind> {
    bee::mind(entity)
}

pub fn is_bee(entity: &crate::game::entities::entity::Entity) -> bool {
    bee::is_bee(entity)
}

pub fn constructed_with_random(mob: &mut MobState, random: &mut impl RandomSource) {
    if let MobKind::Fauna(Fauna::Bee(bee)) = &mut mob.kind {
        bee.constructed(random);
    }
    if let MobKind::Fauna(Fauna::Fox(_)) = &mob.kind {
        super::fox::register_goals(mob, random);
    }
}

pub fn flaps(entity: &crate::game::entities::entity::Entity) -> bool {
    matches!(super::super::state(entity).map(|mob| &mob.kind), Some(MobKind::Fauna(Fauna::Bee(_))))
}

pub fn flapping(entity: &crate::game::entities::entity::Entity) -> bool {
    bee::flapping(entity.tick_count)
}

pub fn keeps_love_while_aging(kind: &MobKind) -> bool {
    matches!(kind, MobKind::Fauna(Fauna::Bee(_)))
}

pub fn ai_step(
    entity: &mut crate::game::entities::entity::Entity,
    around: &Temperament,
    place: (&crate::world::World, usize),
    effects: &mut Vec<crate::game::entities::tick::Effect>,
) {
    if flaps(entity) {
        return bee_ai_step(entity, around, place);
    }
    if is_parrot(entity) {
        let airborne = !entity.body.on_ground && entity.vehicle.is_none();
        if let MobKind::Fauna(Fauna::Parrot(parrot)) = &mut super::super::mob_mut(&mut entity.behavior).kind {
            parrot.flap_speed = super::super::chicken::flap_speed(parrot.flap_speed, airborne);
        }
        super::super::chicken::slow_fall(entity.body.on_ground, &mut entity.body.delta);
        return;
    }
    if super::fox_life::is_fox(entity) {
        return super::fox_life::ai_step_end(entity, effects);
    }
    if is_turtle(entity) {
        let alive = !entity.removed && super::super::living::health(&entity.data) > 0.0;
        return lay_egg_events(entity, &place.0.levels[place.1], alive, effects);
    }
    if let Some(MobKind::Fauna(Fauna::PolarBear(bear))) = super::super::state_mut(entity).map(|mob| &mut mob.kind) {
        bear.tick_warning();
        return update_persistent_anger(entity, around);
    }
    if !wolf(entity) {
        return;
    }
    shake::start_shaking(entity, effects);
    update_persistent_anger(entity, around);
}

pub fn tick_end(
    entity: &mut crate::game::entities::entity::Entity,
    level: &crate::world::Level,
    level_random: &mut calcite_random::LegacyRandom,
    effects: &mut Vec<crate::game::entities::tick::Effect>,
) {
    if is_bee(entity) {
        return bee::nectar_drips(entity, level_random);
    }
    feline::cat_tick_end(entity, effects);
    if !wolf(entity) {
        return;
    }
    let wet = entity.in_water() || entity.in_rain(level);
    shake::tick(entity, wet, effects);
}

pub fn is_parrot(entity: &crate::game::entities::entity::Entity) -> bool {
    matches!(super::super::state(entity).map(|mob| &mob.kind), Some(MobKind::Fauna(Fauna::Parrot(_))))
}

pub fn parrot_call(entity: &crate::game::entities::entity::Entity, peaceful: bool, level_random: &mut impl RandomSource) -> Option<u32> {
    is_parrot(entity).then(|| super::super::voice::sound_id(parrot::ambient_sound(level_random, peaceful)))
}

pub fn parrot_ai_step_start(
    entity: &crate::game::entities::entity::Entity,
    store: &crate::game::entities::Entities,
    level_random: &mut impl RandomSource,
    effects: &mut Vec<crate::game::entities::tick::Effect>,
) {
    if !is_parrot(entity) || level_random.next_int_bounded(parrot::IMITATION_ODDS) != 0 {
        return;
    }
    let alive = !entity.removed && super::super::living::health(&entity.data) > 0.0;
    let able = alive && !entity.data.boolean(crate::game::entities::data::SILENT);
    if let Some((sound, pitch)) = parrot::imitate_nearby_mobs(able, store, &entity.bounding_box(), level_random) {
        let position = entity.body.position;
        let step = crate::game::play::body::Footstep { sound: super::super::voice::sound_id(sound).into(), volume: parrot::IMITATION_VOLUME, pitch, position };
        effects.push(crate::game::entities::tick::Effect::Sound(step, crate::game::sounds::NEUTRAL));
    }
}
