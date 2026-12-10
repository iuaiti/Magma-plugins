use calcite_math::JavaFloat;
use crate::clocks::Clocks;

const PEACEFUL: u8 = 0;
const EASY: u8 = 1;
const HARD: u8 = 3;
const OVERWORLD_CLOCK: &str = "minecraft:overworld";
const MOON_BRIGHTNESS_PER_PHASE: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];
const BASE_SCALE: f32 = 0.75;
const GLOBAL_OFFSET: f32 = -72000.0;
const MAX_GLOBAL_TIME: f32 = 1_440_000.0;
const GLOBAL_WEIGHT: f32 = 0.25;
const MAX_LOCAL_TIME: f32 = 3_600_000.0;
const HARD_LOCAL_WEIGHT: f32 = 1.0;
const LOCAL_WEIGHT: f32 = 0.75;
const MOON_WEIGHT: f32 = 0.25;
const EASY_LOCAL_SCALE: f32 = 0.5;
const SPECIAL_FLOOR: f32 = 2.0;
const SPECIAL_CEILING: f32 = 4.0;
const SPECIAL_SPAN: f32 = 2.0;

pub fn moon_brightness(phase: u8) -> f32 {
    MOON_BRIGHTNESS_PER_PHASE[usize::from(phase)]
}

pub fn overworld_clock_time(clocks: &Clocks) -> i64 {
    clocks.id_of(OVERWORLD_CLOCK).map_or(0, |clock| clocks.state(clock).total_ticks)
}

pub fn effective_difficulty(difficulty: u8, total_game_time: i64, local_game_time: i64, moon_brightness: f32) -> f32 {
    if difficulty == PEACEFUL {
        return 0.0;
    }
    let global = ((total_game_time as f32 + GLOBAL_OFFSET) / MAX_GLOBAL_TIME).java_clamp(0.0, 1.0) * GLOBAL_WEIGHT;
    let scale = BASE_SCALE + global;
    let weight = if difficulty == HARD { HARD_LOCAL_WEIGHT } else { LOCAL_WEIGHT };
    let mut local = (local_game_time as f32 / MAX_LOCAL_TIME).java_clamp(0.0, 1.0) * weight;
    local += (moon_brightness * MOON_WEIGHT).java_clamp(0.0, global);
    if difficulty == EASY {
        local *= EASY_LOCAL_SCALE;
    }
    f32::from(difficulty) * (scale + local)
}

pub fn effective_difficulty_at(difficulty: u8, clocks: &Clocks, moon_phase: u8, inhabited_time: Option<i64>) -> f32 {
    let (local, moon) = match inhabited_time {
        Some(time) => (time, moon_brightness(moon_phase)),
        None => (0, 0.0),
    };
    effective_difficulty(difficulty, overworld_clock_time(clocks), local, moon)
}

pub fn special_multiplier(effective: f32) -> f32 {
    if effective < SPECIAL_FLOOR {
        0.0
    } else if effective > SPECIAL_CEILING {
        1.0
    } else {
        (effective - SPECIAL_FLOOR) / SPECIAL_SPAN
    }
}
