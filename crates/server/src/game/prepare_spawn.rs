use calcite_world::SavedPlayer;

use crate::messages::Profile;
use crate::physics::Dimensions;
use crate::world::World;
use crate::world::chunk_map::{KINDS, Readiness};
use crate::world::spawn::{Search, SpawnRule, SpawnSearch};


pub struct Spawn {
    pub level: usize,
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub saved: Option<SavedPlayer>,
}

enum Stage {
    Searching(SpawnSearch),
    Loading,
    Waiting,
    Ready,
}

pub struct PrepareSpawn {
    stage: Stage,
    spawn: Spawn,
}

pub struct SpawnSettings<'a> {
    pub default_game_mode: u8,
    pub size: &'a Dimensions,
    pub chunk_radius: i32,
}

impl PrepareSpawn {
    pub fn start(profile: &Profile, world: &World, settings: &SpawnSettings) -> PrepareSpawn {
        let saved = super::player_files::load_player(&world.dir, profile);
        let respawn = &world.data.spawn;
        let level = saved
            .as_ref()
            .and_then(|saved| saved.dimension.as_deref())
            .and_then(|dimension| world.level_index(dimension))
            .or_else(|| world.level_index(&respawn.dimension))
            .unwrap_or(0);
        let (yaw, pitch) = saved
            .as_ref()
            .and_then(|saved| saved.rotation)
            .map_or((respawn.yaw, respawn.pitch), |[yaw, pitch]| (yaw, pitch));
        let saved_position = saved.as_ref().and_then(|saved| saved.position);
        let mut spawn = Spawn {
            level,
            position: saved_position.unwrap_or_default(),
            yaw,
            pitch,
            saved,
        };
        let stage = match saved_position {
            Some(_) => Stage::Loading,
            None => {
                let origin = (respawn.x, respawn.y, respawn.z);
                match SpawnSearch::start(world, level, origin, SpawnRule::of(settings.default_game_mode), settings.size) {
                    Search::Found(position) => {
                        spawn.position = position;
                        Stage::Loading
                    }
                    Search::Searching(search) => Stage::Searching(search),
                }
            }
        };
        PrepareSpawn { stage, spawn }
    }

    pub fn tick(&mut self, world: &mut World, settings: &SpawnSettings) -> bool {
        if let Stage::Searching(search) = &mut self.stage {
            match search.poll(world, settings.size) {
                Some(position) => {
                    self.spawn.position = position;
                    self.stage = Stage::Loading;
                }
                None => return false,
            }
        }
        let center = self.chunk();
        let radius = settings.chunk_radius as u8;
        let chunk_map = &mut world.levels[self.spawn.level].chunk_map;
        if matches!(self.stage, Stage::Loading) {
            chunk_map.add_ticket_with_radius(center, KINDS.player_spawn, radius);
            self.stage = Stage::Waiting;
        }
        if matches!(self.stage, Stage::Waiting) && chunk_map.range_readiness(center, i32::from(radius)) != Readiness::Waiting {
            self.stage = Stage::Ready;
        }
        matches!(self.stage, Stage::Ready)
    }

    pub fn keep_alive(&self, world: &mut World, settings: &SpawnSettings) {
        if matches!(self.stage, Stage::Ready) {
            let chunk_map = &mut world.levels[self.spawn.level].chunk_map;
            chunk_map.add_ticket_with_radius(self.chunk(), KINDS.player_spawn, settings.chunk_radius as u8);
        }
    }

    fn chunk(&self) -> (i32, i32) {
        ((self.spawn.position[0].floor() as i32) >> 4, (self.spawn.position[2].floor() as i32) >> 4)
    }

    pub fn into_spawn(self) -> Spawn {
        self.spawn
    }
}
