use calcite_data::GameEvent;
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::entity::Entity;
use super::tick::Effect;
use super::vibrations::game_event_on;
use super::Behavior;
use crate::game::Game;
use crate::game::play::body::Footstep;
use crate::game::random_teleport::{
    ATTEMPTS, DIRECTIONAL_PARTICLES, Destination, Hard, NOT_TELEPORTED_TO, TELEPORT_EVENT, block_pos, find_landing, pack_difference, random_target,
};
use crate::game::sounds::{NEUTRAL, PLAYERS, sound_id};
use crate::world::interaction::has_tag;

const TELEPORT_SOUND: &str = "minecraft:item.chorus_fruit.teleport";
const FOX_TELEPORT_SOUND: &str = "minecraft:entity.fox.teleport";
const TELEPORT_GAME_EVENT: &str = "minecraft:teleport";

pub struct Scatter {
    pub diameter: f32,
    pub directional: bool,
}

impl Game {
    pub(in crate::game) fn teleport_mob_randomly(&mut self, level: usize, id: i32, scatter: &Scatter) {
        for _ in 0..ATTEMPTS {
            let Some(entity) = self.entities[level].get_mut(id) else {
                return;
            };
            let draw = [entity.random.next_double(), entity.random.next_double(), entity.random.next_double()];
            let target = random_target(&self.shared.world.levels[level], entity.body.position, draw, scatter.diameter);
            if let Some(vehicle) = entity.vehicle {
                self.dismount_entity(level, id, vehicle);
            }
            if let Some(effects) = self.random_teleport_mob(level, id, target, scatter.directional) {
                let position = self.entities[level].get(id).map_or(target, |entity| entity.body.position);
                self.apply_entity_effects(level, id, position, effects);
                return;
            }
        }
    }

    fn random_teleport_mob(&mut self, level: usize, id: i32, target: [f64; 3], directional: bool) -> Option<Vec<Effect>> {
        let entity = self.entities[level].get(id)?;
        let destination = Destination { world: &self.shared.world, level, size: entity.size(), hard: Hard::Store(&self.entities[level]) };
        let landing = find_landing(&destination, target, |state| has_tag(state, NOT_TELEPORTED_TO))?;
        let entity = self.entities[level].get_mut(id)?;
        let old = entity.body.position;
        let rotation = [entity.body.rotation[0], entity.body.rotation[1]];
        entity.body.snap_to(landing, rotation);
        if let Behavior::Mob(state) = &mut entity.behavior {
            state.navigation.path.stop();
            state.living.reset_impulse();
            state.living.old_position = landing;
        }
        entity.body.reset_fall();
        let mut effects = teleported(entity, old, directional);
        if !entity.passengers.is_empty() {
            effects.push(Effect::TeleportRiders);
        }
        self.entities[level].relocate(id);
        Some(effects)
    }
}

fn teleported(entity: &Entity, old: [f64; 3], directional: bool) -> Vec<Effect> {
    let mut effects = vec![
        Effect::ToTrackers(play::entity_event(entity.id, TELEPORT_EVENT)),
        game_event_on(entity, GameEvent::named(TELEPORT_GAME_EVENT), old, None),
    ];
    if !entity.silent() {
        let position = entity.body.position;
        let (sound, source) = if super::mob::is_fox(entity) { (FOX_TELEPORT_SOUND, NEUTRAL) } else { (TELEPORT_SOUND, PLAYERS) };
        effects.push(Effect::Sound(Footstep { sound: sound_id(sound).into(), volume: 1.0, pitch: 1.0, position }, source));
    }
    if directional {
        let origin = block_pos(old);
        effects.push(Effect::LevelEvent(DIRECTIONAL_PARTICLES, origin, pack_difference(origin, block_pos(entity.body.position))));
    }
    effects
}
