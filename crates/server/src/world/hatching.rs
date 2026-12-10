use calcite_math::JavaFloat;
use std::sync::LazyLock;

use calcite_data::{Block, BlockState, env_ids};
use calcite_java::mth::wrap_degrees;
use calcite_random::RandomSource;

use super::Level;
use super::blocks::{Pos, UPDATE_CLIENTS, UPDATE_LIMIT, named, sound_event};
use super::game_events::{BLOCK_CHANGE, BLOCK_DESTROY, BLOCK_PLACE, Context};
use super::interaction::{Effect, value, with};
use crate::world::destroy_event::DESTROY_BLOCK;

const TADPOLE: &str = "minecraft:tadpole";
const SNIFFER: &str = "minecraft:sniffer";
const HATCH_BOOST: &str = "minecraft:sniffer_egg_hatch_boost";
const BOOSTED_EVENT: i32 = 3009;
const REGULAR_HATCH_TICKS: i32 = 24000;
const BOOSTED_HATCH_TICKS: i32 = 12000;
const HATCH_STAGES: i32 = 3;
const HATCH_OFFSET_TICKS: i32 = 300;
const FULL_TURN: f32 = 360.0;
const BLOCK_CENTER: f64 = 0.5;
const TURTLE: &str = "minecraft:turtle";
const MIN_TADPOLES: i32 = 2;
const MAX_TADPOLES: i32 = 6;
const TADPOLE_OFFSET_MIN: f64 = 0.2f32 as f64;
const TADPOLE_OFFSET_MAX: f64 = 0.799_999_997_019_767_8;
const TADPOLE_DROP: f64 = 0.5;
const MIN_TADPOLE_TURN: i32 = 1;
const MAX_TADPOLE_TURN: i32 = 361;
const HATCH: &str = "hatch";
const EGGS: &str = "eggs";
const MAX_HATCH_LEVEL: i32 = 2;
const SAND: &str = "minecraft:sand";
const EGG_VOLUME: f32 = 0.7;
const EGG_PITCH: f32 = 0.9;
const EGG_PITCH_SPREAD: f32 = 0.2;
const SAND_EGG_EVENT: i32 = 2012;
const SAND_EGG_DATA: i32 = 15;
const TURTLE_OFFSET: f64 = 0.3;
const TURTLE_SPACING: f64 = 0.2;
static TURTLE_EGG: LazyLock<Block> = LazyLock::new(|| named("minecraft:turtle_egg"));
static EGG_CRACK: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:entity.turtle.egg_crack"));
static EGG_HATCH: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:entity.turtle.egg_hatch"));
static SNIFFER_EGG: LazyLock<Block> = LazyLock::new(|| named("minecraft:sniffer_egg"));
static SNIFFER_EGG_CRACK: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:block.sniffer_egg.crack"));
static SNIFFER_EGG_HATCH: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:block.sniffer_egg.hatch"));

pub struct Hatchling {
    pub kind: &'static str,
    pub position: [f64; 3],
    pub y_rot: f32,
    pub baby: bool,
    pub home: Option<Pos>,
    pub persistent: bool,
    pub turns_head: bool,
    pub sound: Option<u32>,
}

fn number(state: BlockState, property: &str) -> i32 {
    value(state, property).and_then(|text| text.parse().ok()).unwrap_or(0)
}

pub(in crate::world) fn is_turtle_egg(block: Block) -> bool {
    block == *TURTLE_EGG
}

pub(in crate::world) fn is_sniffer_egg(block: Block) -> bool {
    block == *SNIFFER_EGG
}

impl Level {
    pub(in crate::world) fn sniffer_egg_placed(&mut self, state: BlockState, [x, y, z]: Pos) {
        let boosted = self.block([x, y - 1, z]).is_in_tag(HATCH_BOOST);
        if boosted {
            self.level_event(BOOSTED_EVENT, [x, y, z], 0);
        }
        let hatch_ticks = if boosted { BOOSTED_HATCH_TICKS } else { REGULAR_HATCH_TICKS };
        self.block_game_event(BLOCK_PLACE, [x, y, z], Context::of(None, Some(state)));
        let delay = hatch_ticks / HATCH_STAGES + self.random.next_int_bounded(HATCH_OFFSET_TICKS);
        self.schedule_tick([x, y, z], state.block(), delay);
    }

    pub(in crate::world) fn sniffer_egg_tick(&mut self, state: BlockState, pos: Pos) {
        let hatch = number(state, HATCH);
        if hatch < MAX_HATCH_LEVEL {
            self.egg_sound(*SNIFFER_EGG_CRACK, pos);
            self.set_block(pos, with(state, HATCH, &(hatch + 1).to_string()), UPDATE_CLIENTS);
            return;
        }
        self.egg_sound(*SNIFFER_EGG_HATCH, pos);
        self.destroy_block(pos, false, UPDATE_LIMIT);
        let position = pos.map(|axis| f64::from(axis) + BLOCK_CENTER);
        let y_rot = wrap_degrees(self.random.next_float() * FULL_TURN);
        self.hatch(Hatchling { kind: SNIFFER, position, y_rot, baby: true, home: None, persistent: false, turns_head: false, sound: None });
    }

    pub(in crate::world) fn turtle_egg_placed(&mut self, [x, y, z]: Pos) {
        if self.block([x, y - 1, z]).is_in_tag(SAND) {
            self.level_event(SAND_EGG_EVENT, [x, y, z], SAND_EGG_DATA);
        }
    }

    pub(in crate::world) fn hatch(&mut self, hatchling: Hatchling) {
        self.queue_effect(Effect::Hatch(Box::new(hatchling)));
    }

    fn tadpole_offset(&mut self) -> f64 {
        self.random.next_double().java_clamp(TADPOLE_OFFSET_MIN, TADPOLE_OFFSET_MAX)
    }

    pub(in crate::world) fn spawn_tadpoles(&mut self, [x, y, z]: Pos) {
        let count = self.random.next_int_in_range(MIN_TADPOLES, MAX_TADPOLES);
        for _ in 0..count {
            let dx = self.tadpole_offset();
            let dz = self.tadpole_offset();
            let y_rot = self.random.next_int_in_range(MIN_TADPOLE_TURN, MAX_TADPOLE_TURN);
            let position = [f64::from(x) + dx, f64::from(y) - TADPOLE_DROP, f64::from(z) + dz];
            self.hatch(Hatchling { kind: TADPOLE, position, y_rot: y_rot as f32, baby: false, home: None, persistent: true, turns_head: false, sound: None });
        }
    }

    fn should_update_hatch_level(&mut self, pos: Pos) -> bool {
        let chance = self.block_attribute(env_ids::TURTLE_EGG_HATCH_CHANCE, pos).float();
        chance > 0.0 && self.random.next_float() < chance
    }

    fn egg_sound(&mut self, sound: u32, pos: Pos) {
        let pitch = EGG_PITCH + self.random.next_float() * EGG_PITCH_SPREAD;
        self.play_sound(sound, pos, EGG_VOLUME, pitch);
    }

    pub(in crate::world) fn turtle_egg_random_tick(&mut self, state: BlockState, pos: Pos) {
        let [x, y, z] = pos;
        if !self.should_update_hatch_level(pos) || !self.block([x, y - 1, z]).is_in_tag(SAND) {
            return;
        }
        let hatch = number(state, HATCH);
        if hatch < MAX_HATCH_LEVEL {
            self.egg_sound(*EGG_CRACK, pos);
            self.set_block(pos, with(state, HATCH, &(hatch + 1).to_string()), UPDATE_CLIENTS);
            self.block_game_event(BLOCK_CHANGE, pos, Context::of(None, Some(state)));
            return;
        }
        self.egg_sound(*EGG_HATCH, pos);
        self.remove_block(pos);
        self.block_game_event(BLOCK_DESTROY, pos, Context::of(None, Some(state)));
        for egg in 0..number(state, EGGS) {
            self.level_event(DESTROY_BLOCK, pos, i32::from(state.id()));
            let position = [f64::from(x) + TURTLE_OFFSET + f64::from(egg) * TURTLE_SPACING, f64::from(y), f64::from(z) + TURTLE_OFFSET];
            self.hatch(Hatchling { kind: TURTLE, position, y_rot: 0.0, baby: true, home: Some(pos), persistent: false, turns_head: false, sound: None });
        }
    }
}
