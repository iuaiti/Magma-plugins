use std::collections::HashMap;

use calcite_ai::brain::behaviors::{JumpSound, ShoreView};
use calcite_ai::brain::mobs::frog::{CROAKING_POSE, FrogSound, FrogView, LONG_JUMPING_POSE, STANDING_POSE, USING_TONGUE_POSE};
use calcite_ai::brain::Seer;
use calcite_random::RandomSource;

use super::world::World;

pub const FROG_KIND: u32 = 6;
pub const SLIME_KIND: u32 = 7;
pub const SLIME_BALL: u32 = 4;
const MIN_Y: i32 = -64;
const SOUND_VOLUME: f32 = 1.0;
const LOUD: f32 = 2.0;
const SOUND_PITCH: f32 = 1.0;
const PATH_ODDS: i32 = 5;
const MISSES: i32 = 3;
const WATER_MALUS: f32 = 4.0;
const TRAPDOOR_MALUS: f32 = -1.0;
const WATER_TAGS: [&str; 4] = ["minecraft:water", "minecraft:frog_tries_to_find_land_near", "minecraft:supports_frogspawn", "minecraft:axolotl_tries_to_find"];

#[derive(Default)]
pub struct Pond {
    pub on: bool,
    pub pose: i32,
    pub tongue: Option<i32>,
    pub pulls: HashMap<i32, [f64; 3]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathType {
    Blocked,
    Open,
    Walkable,
    Water,
    WaterBorder,
    Trapdoor,
    OnTopOfTrapdoor,
}

fn pond_column(x: i32, z: i32) -> bool {
    x.wrapping_add(z.wrapping_mul(2)).rem_euclid(5) < 2
}

fn lily_column(x: i32, z: i32) -> bool {
    x.wrapping_mul(7).wrapping_add(z.wrapping_mul(11)).rem_euclid(3) == 0
}

impl Pond {
    pub fn covers(&self, [x, y, z]: [i32; 3]) -> bool {
        self.on && pond_column(x, z) && (y == -1 || y == 0)
    }

    pub fn water(&self, [x, y, z]: [i32; 3]) -> bool {
        self.covers([x, y, z]) && y == -1
    }

    pub fn lily(&self, [x, y, z]: [i32; 3]) -> bool {
        self.covers([x, y, z]) && y == 0 && lily_column(x, z)
    }
}

impl World {
    fn pond_air(&self, block: [i32; 3]) -> bool {
        let pond = &self.thinking.pond;
        !self.stone(block) && !pond.water(block) && !pond.lily(block)
    }

    fn type_from_state(&self, block: [i32; 3]) -> PathType {
        let pond = &self.thinking.pond;
        if pond.lily(block) {
            PathType::Trapdoor
        } else if pond.water(block) {
            PathType::Water
        } else if self.stone(block) {
            PathType::Blocked
        } else {
            PathType::Open
        }
    }

    fn neighbours(&self, [x, y, z]: [i32; 3]) -> PathType {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if (dx != 0 || dz != 0) && self.type_from_state([x + dx, y + dy, z + dz]) == PathType::Water {
                        return PathType::WaterBorder;
                    }
                }
            }
        }
        PathType::Walkable
    }

    fn static_path_type(&self, [x, y, z]: [i32; 3]) -> PathType {
        let own = self.type_from_state([x, y, z]);
        if own != PathType::Open || y < MIN_Y + 1 {
            return own;
        }
        match self.type_from_state([x, y - 1, z]) {
            PathType::Open | PathType::Water | PathType::Walkable => PathType::Open,
            PathType::Trapdoor => PathType::OnTopOfTrapdoor,
            _ => self.neighbours([x, y, z]),
        }
    }

    fn frog_sound(&mut self, name: &str) {
        self.sound(name, LOUD, SOUND_PITCH);
    }
}

pub fn pond_malus(world: &World, block: [i32; 3]) -> bool {
    let (water, trapdoor) = if world.thinking.tank.on { (0.0, 0.0) } else { (WATER_MALUS, TRAPDOOR_MALUS) };
    let malus = match world.static_path_type(block) {
        PathType::Blocked => -1.0,
        PathType::Open | PathType::Walkable | PathType::OnTopOfTrapdoor => 0.0,
        PathType::Water => water,
        PathType::WaterBorder => 8.0,
        PathType::Trapdoor => trapdoor,
    };
    malus != 0.0
}

pub fn play_jump_sound(world: &mut World, sound: JumpSound) {
    match sound {
        JumpSound::Takeoff => world.sound("entity.frog.long_jump", SOUND_VOLUME, SOUND_PITCH),
        JumpSound::Landing => world.frog_sound("entity.frog.step"),
    }
}

fn pose_name(pose: i32) -> &'static str {
    match pose {
        STANDING_POSE => "STANDING",
        LONG_JUMPING_POSE => "LONG_JUMPING",
        CROAKING_POSE => "CROAKING",
        USING_TONGUE_POSE => "USING_TONGUE",
        _ => "OTHER",
    }
}

impl ShoreView for World {
    fn fluid_in_tag(&self, block: [i32; 3], tag: &str) -> bool {
        self.thinking.pond.water(block) && WATER_TAGS.contains(&tag)
    }

    fn fluid_source_in_tag(&self, block: [i32; 3], tag: &str) -> bool {
        self.fluid_in_tag(block, tag)
    }

    fn block_in_tag(&self, _block: [i32; 3], _tag: &str) -> bool {
        false
    }

    fn fluid_empty(&self, block: [i32; 3]) -> bool {
        !self.thinking.pond.water(block)
    }

    fn collision_empty(&self, state_of: [i32; 3], _at: [i32; 3]) -> bool {
        !self.stone(state_of) && !self.thinking.pond.lily(state_of)
    }

    fn top_face_empty(&self, block: [i32; 3]) -> bool {
        !self.stone(block)
    }

    fn face_sturdy_up(&self, block: [i32; 3]) -> bool {
        self.stone(block)
    }

    fn is_air(&self, block: [i32; 3]) -> bool {
        self.pond_air(block)
    }

    fn liquid_block(&self, block: [i32; 3]) -> bool {
        self.fluid_in_tag(block, calcite_ai::brain::behaviors::WATER)
    }

    fn lay_frogspawn(&mut self, [x, y, z]: [i32; 3]) {
        self.events.push(format!("setBlock {x} {y} {z} 3"));
        self.sound("entity.frog.lay_spawn", SOUND_VOLUME, SOUND_PITCH);
    }
}

impl FrogView for World {
    fn pose(&self) -> i32 {
        self.thinking.pond.pose
    }

    fn set_pose(&mut self, pose: i32) {
        self.thinking.pond.pose = pose;
        self.events.push(format!("pose {}", pose_name(pose)));
    }

    fn set_tongue_target(&mut self, target: Option<i32>) {
        self.thinking.pond.tongue = target;
        self.body.keeps_x_rot = target.is_some();
        self.events.push(format!("tongue {}", target.map_or("-".to_owned(), |id| id.to_string())));
    }

    fn can_eat(&self, target: i32) -> bool {
        self.living(target).is_some_and(|living| living.kind == SLIME_KIND)
    }

    fn tongue_path_distance(&mut self, target: i32) -> Option<f32> {
        let found = self.script.next_int_bounded(PATH_ODDS) != 0;
        let miss = self.script.next_int_bounded(MISSES);
        self.events.push(format!("createPathTo {target} 0 {found} {miss}"));
        found.then_some(miss as f32)
    }

    fn uuid_of(&self, id: i32) -> Option<u128> {
        self.pigs.iter().any(|pig| pig.id == id).then_some(id as u128)
    }

    fn play_frog_sound(&mut self, sound: FrogSound) {
        match sound {
            FrogSound::Tongue => self.frog_sound("entity.frog.tongue"),
            FrogSound::Eat => self.frog_sound("entity.frog.eat"),
        }
    }

    fn pull(&mut self, target: i32, delta: [f64; 3]) {
        self.thinking.pond.pulls.insert(target, delta);
    }

    fn eat(&mut self) {
        let Some(target) = self.thinking.pond.tongue else {
            return;
        };
        if self.pigs.iter().any(|pig| pig.id == target && pig.alive) {
            self.events.push(format!("hurt {target}"));
        }
    }

    fn trapdoor_path(&mut self, block: [i32; 3]) -> bool {
        self.static_path_type(block) == PathType::Trapdoor
    }
}
