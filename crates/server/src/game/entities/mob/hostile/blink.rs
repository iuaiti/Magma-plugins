use calcite_ai::Glimpse;
use calcite_data::GameEvent;
use calcite_protocol::play;
use calcite_random::{LegacyRandom, RandomSource};

use super::super::living::Living;
use super::super::monster::HOSTILE;
use super::super::navigation::Navigation;
use super::super::voice::sound_id;
use crate::game::entities::Entities;
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Body, Footstep};
use crate::game::random_teleport::{Destination, Hard, TELEPORT_EVENT, block_pos, find_landing, pack_difference};
use crate::physics::Dimensions;
use crate::world::World;
use crate::world::game_events::{Context, Source};
use crate::world::interaction::has_tag;

const NOT_TELEPORTED_TO: &str = "minecraft:enderman_does_not_teleport_to";
const TELEPORT_GAME_EVENT: &str = "minecraft:teleport";
const TELEPORT_SOUND: &str = "minecraft:entity.enderman.teleport";
const ENDERMAN_PARTICLES: i32 = 2018;
const RANDOM_DIAMETER: f64 = 64.0;
const RANDOM_HEIGHT: i32 = 64;
const TOWARDS_SPREAD: f64 = 8.0;
const TOWARDS_HEIGHT: i32 = 16;
const TOWARDS_DISTANCE: f64 = 16.0;
const NORMAL_MIN: f64 = 1.0E-5_f32 as f64;
const TRIES: usize = 64;

pub struct Blink<'a> {
    pub body: &'a mut Body,
    pub living: &'a mut Living,
    pub navigation: &'a mut Navigation,
    pub random: &'a mut LegacyRandom,
    pub world: &'a World,
    pub entities: Option<&'a Entities>,
    pub level: usize,
    pub size: Dimensions,
    pub id: i32,
    pub uuid: u128,
    pub silent: bool,
    pub passenger: bool,
    pub alive: bool,
}

fn normalize([x, y, z]: [f64; 3]) -> [f64; 3] {
    let length = (x * x + y * y + z * z).sqrt();
    if length < NORMAL_MIN { [0.0; 3] } else { [x / length, y / length, z / length] }
}

impl Blink<'_> {
    pub fn teleport(&mut self, effects: &mut Vec<Effect>) -> bool {
        if !self.alive {
            return false;
        }
        let [x, y, z] = self.body.position;
        let to_x = x + (self.random.next_double() - 0.5) * RANDOM_DIAMETER;
        let to_y = y + f64::from(self.random.next_int_bounded(RANDOM_HEIGHT) - RANDOM_HEIGHT / 2);
        let to_z = z + (self.random.next_double() - 0.5) * RANDOM_DIAMETER;
        self.teleport_to([to_x, to_y, to_z], effects)
    }

    pub fn teleport_towards(&mut self, target: &Glimpse, effects: &mut Vec<Effect>) -> bool {
        let [x, y, z] = self.body.position;
        let middle = y + f64::from(self.size.height) * 0.5;
        let [dx, dy, dz] = normalize([x - target.position[0], middle - target.eye_y, z - target.position[2]]);
        let to_x = x + (self.random.next_double() - 0.5) * TOWARDS_SPREAD - dx * TOWARDS_DISTANCE;
        let to_y = y + f64::from(self.random.next_int_bounded(TOWARDS_HEIGHT) - TOWARDS_HEIGHT / 2) - dy * TOWARDS_DISTANCE;
        let to_z = z + (self.random.next_double() - 0.5) * TOWARDS_SPREAD - dz * TOWARDS_DISTANCE;
        self.teleport_to([to_x, to_y, to_z], effects)
    }

    pub fn repeatedly(&mut self, effects: &mut Vec<Effect>) {
        if self.passenger {
            return;
        }
        for _ in 0..TRIES {
            if self.teleport(effects) {
                return;
            }
        }
    }

    fn teleport_to(&mut self, target: [f64; 3], effects: &mut Vec<Effect>) -> bool {
        if self.passenger {
            return false;
        }
        let old = self.body.position;
        let destination = Destination { world: self.world, level: self.level, size: self.size, hard: Hard::of(self.entities) };
        let Some(landing) = find_landing(&destination, target, |state| has_tag(state, NOT_TELEPORTED_TO)) else {
            return false;
        };
        let [x, y, z] = block_pos(landing);
        if self.world.block_state(self.level, [x, y - 1, z]).fluid().is_water() {
            return false;
        }
        let rotation = self.body.rotation;
        self.body.snap_to(landing, rotation);
        self.living.old_position = landing;
        effects.push(Effect::TeleportRiders);
        effects.push(Effect::ToTrackers(play::entity_event(self.id, TELEPORT_EVENT)));
        self.navigation.path.stop();
        let source = Source { uuid: self.uuid, spectator: false, stepping_carefully: false, dampens_vibrations: false, projectile_owner: None, player: None, last_damager: None, stale: false };
        effects.push(Effect::GameEvent(GameEvent::named(TELEPORT_GAME_EVENT), old, Context::of(Some(source), None)));
        if !self.silent {
            let origin = block_pos(old);
            effects.push(Effect::LevelEvent(ENDERMAN_PARTICLES, origin, pack_difference(origin, block_pos(landing))));
            for _ in 0..2 {
                effects.push(Effect::Sound(Footstep { sound: sound_id(TELEPORT_SOUND).into(), volume: 1.0, pitch: 1.0, position: landing }, HOSTILE));
            }
        }
        true
    }
}
