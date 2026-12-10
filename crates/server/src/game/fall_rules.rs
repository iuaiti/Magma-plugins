use calcite_data::damage_type_ids::{FALL, STALAGMITE};
use calcite_data::{BlockState, FallRule, SoundEvent};
use calcite_java::mth::floor;
use calcite_protocol::play::{self, BlockParticles};

use crate::world::World;
use crate::world::interaction::value;

pub const EGG_CHANCE: i32 = 3;
const BLOCK_PARTICLE: &str = "minecraft:block";
const POWER_EPSILON: f64 = 1.0e-6;
const PARTICLE_BASE: f32 = 0.2;
const PARTICLE_POWER_STEP: f64 = 15.0;
const PARTICLE_SCALE_CAP: f64 = 2.5;
const PARTICLE_COUNT: f64 = 150.0;
const PARTICLE_SPEED: f32 = 0.15;
const HAY_MODIFIER: f32 = 0.2;
const SLIME_MODIFIER: f32 = 0.0;
const HONEY_MODIFIER: f32 = 0.2;
const STALAGMITE_EXTRA: f64 = 2.5;
const STALAGMITE_MODIFIER: f32 = 2.0;
const TIP_DIRECTION: &str = "vertical_direction";
const THICKNESS: &str = "thickness";
const UP: &str = "up";
const TIP: &str = "tip";
const POWDER_SNOW_QUIET: f64 = 4.0;
const POWDER_SNOW_BIG: f64 = 7.0;
const TRAMPLE_SIZE: f32 = 0.512;
const TRAMPLE_MARGIN: f64 = 0.5;
const BLOCK_SOUND_DEPTH: f32 = 0.2;
const BLOCK_SOUND_VOLUME: f32 = 0.5;
const BLOCK_SOUND_PITCH: f32 = 0.75;
pub const BIG_FALL_DAMAGE: i32 = 4;

#[derive(Clone, Copy)]
pub struct Impact {
    pub distance: f64,
    pub modifier: f32,
    pub source: usize,
}

#[derive(Clone, Copy)]
pub enum FallOn {
    Damage(Impact),
    Honey(Impact),
    Trample(Impact),
    Egg(Impact),
    PowderSnow(f64),
    Nothing,
}

pub struct FallParticles {
    pub position: [f64; 3],
    pub packet: Vec<u8>,
}

pub fn fall_power(distance: f64, safe_distance: f64) -> f64 {
    distance + POWER_EPSILON - safe_distance
}

pub fn fall_damage(distance: f64, modifier: f32, safe_distance: f64, multiplier: f64) -> i32 {
    floor(fall_power(distance, safe_distance) * f64::from(modifier) * multiplier)
}

pub const HIT_GROUND: &str = "minecraft:hit_ground";

pub fn hit_ground_state(world: &World, level: usize, support: Option<[i32; 3]>, on: BlockState) -> BlockState {
    support.map_or(on, |pos| world.block_state(level, pos))
}

pub fn fall_on(state: BlockState, distance: f64, suppressing_bounce: bool) -> FallOn {
    let plain = |modifier: f32| Impact { distance, modifier, source: FALL.get() };
    match state.block().fall_rule() {
        FallRule::Hay => FallOn::Damage(plain(HAY_MODIFIER)),
        FallRule::Slime if suppressing_bounce => FallOn::Nothing,
        FallRule::Slime => FallOn::Damage(plain(SLIME_MODIFIER)),
        FallRule::Honey => FallOn::Honey(plain(HONEY_MODIFIER)),
        FallRule::Farmland => FallOn::Trample(reduced(state, distance)),
        FallRule::TurtleEgg => FallOn::Egg(reduced(state, distance)),
        FallRule::Stalagmite if is_stalagmite_tip(state) => {
            FallOn::Damage(Impact { distance: distance + STALAGMITE_EXTRA, modifier: STALAGMITE_MODIFIER, source: STALAGMITE.get() })
        }
        FallRule::PowderSnow => FallOn::PowderSnow(distance),
        FallRule::Stalagmite | FallRule::Default => FallOn::Damage(reduced(state, distance)),
    }
}

fn reduced(state: BlockState, distance: f64) -> Impact {
    Impact { distance: distance * f64::from(1.0 - state.block().fall_distance_reduction()), modifier: 1.0, source: FALL.get() }
}

fn is_stalagmite_tip(state: BlockState) -> bool {
    value(state, TIP_DIRECTION) == Some(UP) && value(state, THICKNESS) == Some(TIP)
}

pub fn powder_snow_landing_is_loud(distance: f64) -> Option<bool> {
    (distance >= POWDER_SNOW_QUIET).then_some(distance >= POWDER_SNOW_BIG)
}

pub fn trampling_size(width: f32, height: f32) -> bool {
    width * width * height > TRAMPLE_SIZE
}

pub fn tramples(roll: f32, distance: f64) -> bool {
    f64::from(roll) < distance - TRAMPLE_MARGIN
}

pub fn fall_particles(before: f64, safe_distance: f64, state: BlockState, pos: [i32; 3], position: [f64; 3]) -> Option<FallParticles> {
    let power = f64::from(floor(fall_power(before, safe_distance)).max(0));
    if power <= 0.0 || state.is_air() {
        return None;
    }
    let [mut x, y, mut z] = position;
    if pos[0] != floor(x) || pos[2] != floor(z) {
        let x_diff = x - f64::from(pos[0]) - 0.5;
        let z_diff = z - f64::from(pos[2]) - 0.5;
        let max_diff = x_diff.abs().max(z_diff.abs());
        x = f64::from(pos[0]) + 0.5 + x_diff / max_diff * 0.5;
        z = f64::from(pos[2]) + 0.5 + z_diff / max_diff * 0.5;
    }
    let scale = (f64::from(PARTICLE_BASE) + power / PARTICLE_POWER_STEP).min(PARTICLE_SCALE_CAP);
    let particle = calcite_data::particle_id(BLOCK_PARTICLE);
    let packet = play::block_particles(&BlockParticles {
        particle,
        state: i32::from(state.id()),
        position: [x, y, z],
        spread: [0.0; 3],
        speed: PARTICLE_SPEED,
        count: (PARTICLE_COUNT * scale) as i32,
    });
    Some(FallParticles { position: [x, y, z], packet })
}

pub fn block_fall_sound_pos([x, y, z]: [f64; 3]) -> [i32; 3] {
    [floor(x), floor(y - f64::from(BLOCK_SOUND_DEPTH)), floor(z)]
}

pub struct BlockFallSound {
    pub event: SoundEvent,
    pub volume: f32,
    pub pitch: f32,
}

pub fn block_fall_sound(state: BlockState) -> Option<BlockFallSound> {
    if state.is_air() {
        return None;
    }
    let sounds = state.sounds();
    let event = sounds.fall_sound?;
    Some(BlockFallSound { event, volume: sounds.volume * BLOCK_SOUND_VOLUME, pitch: sounds.pitch * BLOCK_SOUND_PITCH })
}
