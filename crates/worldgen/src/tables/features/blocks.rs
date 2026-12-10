use calcite_data::{Block, Direction, FluidStateTest, ValueMatch};
use calcite_registries::codecs::block_states::state;
use calcite_registries::value::Value;

use crate::feature::defs::{BlockId, BlockSet, PredicateDef, RuleTestDef, StateId, TagId};
use crate::feature::traits::FluidKind;
use crate::tables::features::placements::heightmap;
use crate::tables::leak;
use crate::tables::materials::{anchor, biome_set};
use crate::tags::IdSet;

const BLOCKS: &str = "minecraft:block";
const FLUIDS: &str = "minecraft:fluid";

pub fn tag(name: &str) -> TagId {
    TagId::named(name)
}

pub fn state_id(value: &Value) -> StateId {
    StateId(state(value))
}

pub fn states(value: &Value) -> &'static [StateId] {
    leak::slice(value.items().iter().map(state_id).collect())
}

pub fn block(name: &str) -> BlockId {
    BlockId(Block::from_name(name).unwrap_or_else(|| panic!("the block {name} exists")))
}

pub fn block_set(value: &Value) -> BlockSet {
    match value {
        Value::TagSet(name) => BlockSet { tag: Some(tag(name)), blocks: &[] },
        other => BlockSet { tag: None, blocks: leak::slice(other.items().iter().map(|item| block(item.text())).collect()) },
    }
}

pub fn blocks_in_order(value: &Value) -> IdSet<BlockId> {
    match value {
        Value::TagSet(name) => IdSet::tagged(BLOCKS, name, block_of_id),
        other => IdSet::Listed(leak::slice(other.items().iter().map(|item| block(item.text())).collect())),
    }
}

fn block_of_id(id: u32) -> BlockId {
    BlockId(Block::from_id(id as u16).expect("tag entries are blocks"))
}

pub fn direction(value: &Value) -> Direction {
    Direction::from_name(value.text()).unwrap_or_else(|| panic!("{} is a direction", value.text()))
}

pub fn offset(value: &Value) -> [i32; 3] {
    let items = value.items();
    [items[0].int(), items[1].int(), items[2].int()]
}

fn fluid(name: &str) -> FluidKind {
    match name {
        "minecraft:water" => FluidKind::Water,
        "minecraft:lava" => FluidKind::Lava,
        _ => FluidKind::Empty,
    }
}

fn fluids(value: &Value) -> IdSet<FluidKind> {
    match value {
        Value::TagSet(name) => IdSet::tagged(FLUIDS, name, fluid_of_id),
        other => IdSet::Listed(leak::slice(other.items().iter().map(|item| fluid(item.text())).collect())),
    }
}

fn fluid_of_id(id: u32) -> FluidKind {
    fluid(calcite_data::registry(FLUIDS).and_then(|registry| registry.name_of(id as usize)).unwrap_or("minecraft:empty"))
}

pub fn predicate(value: &Value) -> PredicateDef {
    let (kind, body) = value.case();
    let at = || offset(body.at(0));
    match kind {
        0 => PredicateDef::MatchingBlocks { offset: at(), blocks: block_set(body.at(1)) },
        1 => PredicateDef::MatchingBlockTag { offset: at(), tag: tag(body.at(1).text()) },
        2 => PredicateDef::MatchingFluids { offset: at(), fluids: fluids(body.at(1)), state: fluid_state_test(body.at(2)) },
        3 => PredicateDef::MatchingBiomes(biome_set(body.at(0))),
        4 => PredicateDef::HasSturdyFace { offset: at(), direction: direction(body.at(1)) },
        5 => PredicateDef::Solid { offset: at() },
        6 => PredicateDef::Replaceable { offset: at() },
        7 => PredicateDef::WouldSurvive { offset: at(), state: state_id(body.at(1)) },
        8 => PredicateDef::InsideWorldBounds { offset: at() },
        9 => PredicateDef::AnyOf(predicates(body.at(0))),
        10 => PredicateDef::AllOf(predicates(body.at(0))),
        11 => PredicateDef::Not(leak::value(predicate(body.at(0)))),
        12 => PredicateDef::True,
        13 => PredicateDef::Unobstructed { offset: at() },
        14 => PredicateDef::HeightRange { min: anchor(body.at(0)), max: anchor(body.at(1)) },
        16 => PredicateDef::BelowHeightmap(heightmap(body.at(0))),
        _ => PredicateDef::VolumeMatch { min: offset(body.at(0)), max: offset(body.at(1)), predicate: leak::value(predicate(body.at(2))) },
    }
}

fn fluid_state_test(value: &Value) -> FluidStateTest {
    let Value::Map(properties) = value else {
        panic!("{value:?} is not a state properties map");
    };
    let text = |value: &Value| leak::text(value.text());
    let bound = |value: Option<&Value>| value.map(|bound| leak::text(bound.text()));
    FluidStateTest(leak::slice(
        properties
            .iter()
            .map(|(name, matcher)| {
                let test = match matcher {
                    Value::First(exact) => ValueMatch::Exact(text(exact)),
                    Value::Second(range) => ValueMatch::Range(bound(range.field(0)), bound(range.field(1))),
                    other => panic!("{other:?} is not a state value matcher"),
                };
                (text(name), test)
            })
            .collect(),
    ))
}

fn predicates(value: &Value) -> &'static [PredicateDef] {
    leak::slice(value.items().iter().map(predicate).collect())
}

pub fn rule_test(value: &Value) -> RuleTestDef {
    let (kind, body) = value.case();
    let rules = |value: &Value| -> &'static [RuleTestDef] { leak::slice(value.items().iter().map(rule_test).collect()) };
    match kind {
        0 => RuleTestDef::AllOf(rules(body.at(0))),
        1 => RuleTestDef::AlwaysTrue,
        2 => RuleTestDef::AnyOf(rules(body.at(0))),
        3 => RuleTestDef::Block(block(body.at(0).text())),
        4 => RuleTestDef::State(state_id(body.at(0))),
        5 => RuleTestDef::Not(leak::value(rule_test(body.at(0)))),
        6 => RuleTestDef::Tag(tag(body.at(0).text())),
        7 => RuleTestDef::Height { min: body.at(0).int(), max: body.at(1).int() },
        8 => RuleTestDef::RandomBlock(block(body.at(0).text()), body.at(1).float()),
        _ => RuleTestDef::RandomState(state_id(body.at(0)), body.at(1).float()),
    }
}
