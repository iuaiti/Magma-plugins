use std::cmp::Ordering;

use calcite_data::{BlockState, FluidState};
use crate::{BlockTest, FluidTest, LocationTest, ValueTest};
use calcite_items::Value;
use calcite_nbt::{Compound, compounds_match};

use crate::context::BlockSource;

const SOURCE: &str = "source";
const LEVEL: &str = "level";
const BOOLEANS: [&str; 2] = ["true", "false"];
const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const LEVELS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

fn compare(values: &[&str], left: usize, right: usize) -> Ordering {
    let (a, b) = (values[left], values[right]);
    let direction = |name: &str| DIRECTIONS.iter().position(|direction| *direction == name);
    match (a.parse::<i32>(), b.parse::<i32>()) {
        (Ok(a), Ok(b)) => a.cmp(&b),
        _ if values == BOOLEANS => (a == "true").cmp(&(b == "true")),
        _ => match (direction(a), direction(b)) {
            (Some(a), Some(b)) => a.cmp(&b),
            _ => left.cmp(&right),
        },
    }
}

fn typed(values: &[&str], name: &str) -> Option<usize> {
    if values.iter().all(|value| value.parse::<i32>().is_ok()) {
        let number = name.parse::<i32>().ok()?.to_string();
        return values.iter().position(|value| *value == number);
    }
    values.iter().position(|value| *value == name)
}

pub fn value_is(values: &[&str], actual: usize, expected: &str) -> bool {
    typed(values, expected) == Some(actual)
}

pub fn value_within(values: &[&str], actual: usize, min: Option<&str>, max: Option<&str>) -> bool {
    let within = |bound: Option<&str>, wrong: Ordering| match bound {
        None => true,
        Some(bound) => typed(values, bound).is_some_and(|bound| compare(values, actual, bound) != wrong),
    };
    within(min, Ordering::Less) && within(max, Ordering::Greater)
}

fn value_matches(values: &[&str], actual: usize, test: &ValueTest) -> bool {
    match test {
        ValueTest::Exact(expected) => value_is(values, actual, expected),
        ValueTest::Range(min, max) => value_within(values, actual, min.as_deref(), max.as_deref()),
    }
}

pub fn state_matches(test: &BlockTest, state: BlockState) -> bool {
    let block = state.block();
    if test.blocks.as_ref().is_some_and(|blocks| !blocks.contains(&block.id())) {
        return false;
    }
    test.properties.iter().all(|(name, expected)| {
        block
            .property(name)
            .and_then(|property| state.value(property).map(|value| (property.values(), value)))
            .is_some_and(|(values, value)| value_matches(values, value, expected))
    })
}

fn reads_components(test: &BlockTest) -> bool {
    !test.components.is_empty() || !test.predicates.is_empty()
}

pub fn block_entity_matches(test: &BlockTest, saved: Option<&Compound>, components: Option<&[(u16, Value)]>) -> bool {
    test.nbt.as_ref().is_none_or(|nbt| saved.is_some_and(|saved| compounds_match(nbt, saved)))
        && (!reads_components(test) || components.is_some_and(|components| components_match(test, components)))
}

fn components_match(test: &BlockTest, components: &[(u16, Value)]) -> bool {
    let exact = test.components.iter().all(|(component, value)| components.iter().any(|(found, held)| found == component && held == value));
    exact && (test.predicates.is_empty() || {
        let held = calcite_items::ItemStack::with_components(components);
        test.predicates.iter().all(|predicate| predicate.matches(&held))
    })
}

fn block_matches(test: &BlockTest, level: &dyn BlockSource, pos: [i32; 3]) -> bool {
    let Some(state) = level.loaded_state(pos) else {
        return false;
    };
    if !state_matches(test, state) {
        return false;
    }
    let saved = test.nbt.as_ref().and_then(|_| level.block_entity_data(pos));
    let components = reads_components(test).then(|| level.block_entity_components(pos)).flatten();
    block_entity_matches(test, saved.as_ref(), components.as_deref())
}

fn fluid_property(state: FluidState, name: &str) -> Option<(&'static [&'static str], usize)> {
    match name {
        SOURCE if !state.is_empty() => Some((&BOOLEANS, usize::from(!state.is_source()))),
        LEVEL if !state.is_empty() => Some((&LEVELS, usize::from(state.amount()).saturating_sub(1))),
        _ => None,
    }
}

fn fluid_matches(test: &FluidTest, level: &dyn BlockSource, pos: [i32; 3]) -> bool {
    let Some(state) = level.loaded_state(pos).map(BlockState::fluid_state) else {
        return false;
    };
    test.fluids.as_ref().is_none_or(|fluids| fluids.contains(&state.kind().id()))
        && test.properties.as_ref().is_none_or(|properties| {
            properties
                .iter()
                .all(|(name, expected)| fluid_property(state, name).is_some_and(|(values, value)| value_matches(values, value, expected)))
        })
}

fn light_matches(test: &calcite_data::IntBounds, level: &dyn BlockSource, pos: [i32; 3], loaded: bool) -> bool {
    loaded && test.matches(level.max_local_raw_brightness(pos))
}

pub fn location_matches(test: &LocationTest, level: &dyn BlockSource, [x, y, z]: [f64; 3]) -> bool {
    if test.position.as_ref().is_some_and(|[px, py, pz]| !(px.matches(x) && py.matches(y) && pz.matches(z))) {
        return false;
    }
    if test.dimension.as_ref().is_some_and(|dimension| &**dimension != level.dimension()) {
        return false;
    }
    let pos = [x, y, z].map(calcite_java::mth::floor);
    let loaded = level.is_loaded(pos);
    test.biomes.as_ref().is_none_or(|biomes| loaded && level.loaded_biome(pos).is_some_and(|biome| biomes.contains(&biome)))
        && test.structures.as_ref().is_none_or(|structures| loaded && level.structure_piece_at(pos, structures))
        && test.smokey.is_none_or(|smokey| loaded && smokey == level.smokey(pos))
        && test.light.as_ref().is_none_or(|light| light_matches(light, level, pos, loaded))
        && test.block.as_ref().is_none_or(|block| block_matches(block, level, pos))
        && test.fluid.as_ref().is_none_or(|fluid| fluid_matches(fluid, level, pos))
        && test.can_see_sky.is_none_or(|sky| sky == level.can_see_sky(pos))
}
