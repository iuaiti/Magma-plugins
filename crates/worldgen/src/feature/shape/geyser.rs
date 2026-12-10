use std::sync::LazyLock;

use calcite_data::{BlockState, Direction};

use super::ShapeLevel;
use crate::feature::level::LevelReader;
use crate::feature::blocks::{property, with};
use crate::feature::traits::{FluidKind, fluid};
use crate::tags::BlockTag;

const STATE: &str = "potent_sulfur_state";

static CONTINUOUS: LazyLock<BlockTag> = LazyLock::new(|| BlockTag::load("minecraft:causes_continuous_geyser_eruptions"));
static PERIODIC: LazyLock<BlockTag> = LazyLock::new(|| BlockTag::load("minecraft:causes_periodic_geyser_eruptions"));

fn source_if_fluid(state: BlockState) -> bool {
    let below = fluid(state);
    below.is_empty() || below.is_source()
}

pub(super) fn update_shape<L: ShapeLevel + ?Sized>(level: &mut L, state: BlockState, position: [i32; 3]) -> BlockState {
    let (state, reset) = potent_sulfur_state(level, state, position);
    if reset {
        level.reset_geyser_countdown(position);
    }
    state
}

pub fn potent_sulfur_state<L: LevelReader + ?Sized>(level: &L, state: BlockState, position: [i32; 3]) -> (BlockState, bool) {
    if !level.fluid(Direction::Up.relative(position)).is_source_of(FluidKind::Water) {
        return (with(state, STATE, "dry"), false);
    }
    let below = level.block(Direction::Down.relative(position));
    if CONTINUOUS.contains(below.block()) && source_if_fluid(below) {
        return (with(state, STATE, "continuous"), false);
    }
    if !PERIODIC.contains(below.block()) || !source_if_fluid(below) {
        return (with(state, STATE, "wet"), false);
    }
    let current = property(state, STATE);
    let reset = !matches!(current, Some("erupting" | "dormant"));
    (if current == Some("erupting") { state } else { with(state, STATE, "dormant") }, reset)
}
