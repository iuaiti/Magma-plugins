use calcite_math::JavaFloat;
use std::sync::LazyLock;

use calcite_data::{Block, BlockState, Direction};

use calcite_physics::{CollisionContext, outline_shape};

use super::super::Level;
use super::super::plates::Occupants;
use super::super::blocks::{Pos, UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE, sound_event};
use super::super::game_events::{Context, Source};
use super::super::interaction::block_center;
use super::{POWER, POWERED, facing, is_true, number, value, with_number, with_powered};

const FACE: &str = "face";
const BLOCK_ACTIVATE: &str = "minecraft:block_activate";
const BLOCK_DEACTIVATE: &str = "minecraft:block_deactivate";
const LEVER_VOLUME: f32 = 0.3;
const LEVER_ON_PITCH: f32 = 0.6;
const LEVER_OFF_PITCH: f32 = 0.5;

static LEVER_CLICK: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:block.lever.click"));
const OUTPUT_POWER: &str = "power";
const OBSERVER_DELAY: i32 = 2;
const CLICK_VOLUME: f32 = 1.0;
const CLICK_PITCH: f32 = 1.0;
const TARGET_TICKS: i32 = 8;
const TARGET_ARROW_TICKS: i32 = 20;
const TARGET_HALF: f64 = 0.5;
const TARGET_MAX: i32 = 15;
const Y_AXIS: usize = 1;
const Z_AXIS: usize = 2;

pub fn plate_signal(state: BlockState) -> i32 {
    if state.block().property(POWERED).is_some() {
        if is_true(state, POWERED) { super::MAX_SIGNAL } else { 0 }
    } else {
        number(state, POWER)
    }
}

fn connected_direction(state: BlockState) -> Option<Direction> {
    match value(state, FACE)? {
        "ceiling" => Some(Direction::Down),
        "floor" => Some(Direction::Up),
        _ => facing(state),
    }
}

impl Level {
    pub fn update_attached_neighbors(&mut self, state: BlockState, pos: Pos) {
        let Some(front) = connected_direction(state).map(Direction::opposite) else {
            return;
        };
        let up = if front.is_horizontal() { Some(Direction::Up) } else { facing(state) };
        let orientation = self.initial_orientation(Some(front), up);
        self.update_neighbors_oriented(pos, state.block(), orientation);
        self.update_neighbors_oriented(front.relative(pos), state.block(), orientation);
    }

    pub fn press_button(&mut self, state: BlockState, pos: Pos, source: Option<Source>) {
        let Some(clicks) = state.block().button_clicks() else {
            return;
        };
        self.set_block(pos, with_powered(state, true), UPDATE_ALL);
        self.update_attached_neighbors(state, pos);
        self.schedule_tick(pos, state.block(), clicks.pressed_ticks);
        self.play_sound_at(clicks.on, block_center(pos), CLICK_VOLUME, CLICK_PITCH, source.is_some());
        self.block_game_event(BLOCK_ACTIVATE, pos, Context::of(source, None));
    }

    pub fn pull_lever(&mut self, state: BlockState, pos: Pos) {
        let powered = !is_true(state, POWERED);
        let pulled = with_powered(state, powered);
        self.set_block(pos, pulled, UPDATE_ALL);
        self.update_attached_neighbors(pulled, pos);
        let pitch = if powered { LEVER_ON_PITCH } else { LEVER_OFF_PITCH };
        self.play_sound(*LEVER_CLICK, pos, LEVER_VOLUME, pitch);
        self.block_game_event(if powered { BLOCK_ACTIVATE } else { BLOCK_DEACTIVATE }, pos, Context::default());
    }

    pub(super) fn button_tick(&mut self, state: BlockState, pos: Pos) {
        if !is_true(state, POWERED) {
            return;
        }
        let occupants = std::mem::take(&mut self.occupants);
        self.check_button(state, pos, &occupants);
        self.occupants = occupants;
    }

    pub fn check_button(&mut self, state: BlockState, pos: Pos, occupants: &Occupants) {
        let Some(clicks) = state.block().button_clicks() else {
            return;
        };
        let area = outline_shape(state, self, pos, &CollisionContext::empty()).bounds().moved_to_block(pos);
        let arrow = if clicks.arrows { occupants.first_arrow(&area) } else { None };
        let pressed = arrow.is_some();
        if pressed != is_true(state, POWERED) {
            self.set_block_and_update(pos, with_powered(state, pressed));
            self.update_attached_neighbors(state, pos);
            self.play_sound(if pressed { clicks.on } else { clicks.off }, pos, CLICK_VOLUME, CLICK_PITCH);
            self.block_game_event(if pressed { BLOCK_ACTIVATE } else { BLOCK_DEACTIVATE }, pos, Context::of(arrow, None));
        }
        if pressed {
            self.schedule_tick(pos, state.block(), clicks.pressed_ticks);
        }
    }

    pub(in crate::world) fn update_plate_neighbors(&mut self, pos: Pos, block: Block) {
        self.update_neighbors_at(pos, block);
        self.update_neighbors_at(Direction::Down.relative(pos), block);
    }

    pub(super) fn observer_tick(&mut self, state: BlockState, pos: Pos) {
        if is_true(state, POWERED) {
            self.set_block(pos, with_powered(state, false), UPDATE_CLIENTS);
        } else {
            self.set_block(pos, with_powered(state, true), UPDATE_CLIENTS);
            self.schedule_tick(pos, state.block(), OBSERVER_DELAY);
        }
        self.update_neighbors_in_front(pos, state, None);
    }

    pub(super) fn observer_placed(&mut self, state: BlockState, pos: Pos) {
        if is_true(state, POWERED) && !self.has_scheduled_tick(pos, state.block()) {
            let unpowered = with_powered(state, false);
            self.set_block(pos, unpowered, UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE);
            self.update_neighbors_in_front(pos, unpowered, None);
        }
    }

    pub(super) fn observer_removed(&mut self, state: BlockState, pos: Pos) {
        if is_true(state, POWERED) && self.has_scheduled_tick(pos, state.block()) {
            self.update_neighbors_in_front(pos, with_powered(state, false), None);
        }
    }

    pub(super) fn target_placed(&mut self, state: BlockState, pos: Pos) {
        if number(state, OUTPUT_POWER) > 0 && !self.has_scheduled_tick(pos, state.block()) {
            self.set_block(pos, with_number(state, OUTPUT_POWER, 0), UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE);
        }
    }

    pub(super) fn target_tick(&mut self, state: BlockState, pos: Pos) {
        if number(state, OUTPUT_POWER) != 0 {
            self.set_block_and_update(pos, with_number(state, OUTPUT_POWER, 0));
        }
    }

    pub(in crate::world) fn target_hit(&mut self, state: BlockState, pos: Pos, (face, location): (Direction, [f64; 3]), arrow: bool) -> i32 {
        let strength = target_strength(face, location);
        let duration = if arrow { TARGET_ARROW_TICKS } else { TARGET_TICKS };
        if !self.has_scheduled_tick(pos, state.block()) {
            self.set_block_and_update(pos, with_number(state, OUTPUT_POWER, strength));
            self.schedule_tick(pos, state.block(), duration);
        }
        strength
    }
}

fn target_strength(face: Direction, [x, y, z]: [f64; 3]) -> i32 {
    let off_center = |axis: f64| (axis - axis.floor() - TARGET_HALF).abs();
    let (dx, dy, dz) = (off_center(x), off_center(y), off_center(z));
    let distance = match face.axis() {
        Y_AXIS => dx.max(dz),
        Z_AXIS => dx.max(dy),
        _ => dy.max(dz),
    };
    let scaled = (f64::from(TARGET_MAX) * ((TARGET_HALF - distance) / TARGET_HALF).java_clamp(0.0, 1.0)).ceil() as i32;
    scaled.max(1)
}
