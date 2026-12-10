use calcite_nbt::Tag;
use calcite_world::HeightmapKind;

use super::super::super::component::Component;
use super::super::super::functions::FunctionCache;
use super::super::super::scoreboard::HashedName;
use super::super::Ctx;
use super::super::blocks::{BlockInput, BlockPredicate};
use super::super::bounds::Bounds;
use super::super::coordinates::Coordinates;
use super::super::message::{CommandError, failure, string as string_tag};
use super::super::message_text::MessageText;
use super::super::nbt_path::NbtPath;
use super::super::selector::EntitySelector;
use super::super::source::Anchor;
use super::{ItemInput, LootArgument, ParticleInput, Profiles, ResourceOrTag, SlotArgument, Value};
use crate::world::World;

const INVALID_DIMENSION: &str = "argument.dimension.invalid";

pub(super) fn argument<'a>(context: &'a Ctx, name: &str) -> &'a Value {
    match context.argument(name) {
        Some(argument) => &argument.value,
        None => panic!("the command tree has no argument {name}"),
    }
}

pub fn string<'a>(context: &'a Ctx, name: &str) -> &'a str {
    match argument(context, name) {
        Value::String(text) => text,
        Value::Objective(objective) => &objective.text,
        other => panic!("argument {name} is {other:?}, not a string"),
    }
}

pub fn objective_name<'a>(context: &'a Ctx, name: &str) -> &'a HashedName {
    match argument(context, name) {
        Value::Objective(objective) => objective,
        other => panic!("argument {name} is {other:?}, not an objective"),
    }
}

pub fn uuid(context: &Ctx, name: &str) -> u128 {
    match argument(context, name) {
        Value::Uuid(uuid) => *uuid,
        other => panic!("argument {name} is {other:?}, not a uuid"),
    }
}

pub fn boolean(context: &Ctx, name: &str) -> bool {
    match argument(context, name) {
        Value::Bool(value) => *value,
        other => panic!("argument {name} is {other:?}, not a boolean"),
    }
}

pub fn integer(context: &Ctx, name: &str) -> i32 {
    match argument(context, name) {
        Value::Integer(value) => *value,
        other => panic!("argument {name} is {other:?}, not an integer"),
    }
}

pub fn entity<'a>(context: &'a Ctx, name: &str) -> &'a EntitySelector {
    match argument(context, name) {
        Value::Entity(selector) => selector,
        other => panic!("argument {name} is {other:?}, not an entity"),
    }
}

pub fn profiles<'a>(context: &'a Ctx, name: &str) -> &'a Profiles {
    match argument(context, name) {
        Value::Profiles(profiles) => profiles,
        other => panic!("argument {name} is {other:?}, not game profiles"),
    }
}

pub fn message<'a>(context: &'a Ctx, name: &str) -> &'a MessageText {
    match argument(context, name) {
        Value::Message(message) => message,
        other => panic!("argument {name} is {other:?}, not a message"),
    }
}

pub fn inline_feature<'a>(context: &'a Ctx, name: &str) -> Option<&'a calcite_registries::value::Value> {
    match argument(context, name) {
        Value::Feature(feature) => Some(feature),
        _ => None,
    }
}

pub fn nbt<'a>(context: &'a Ctx, name: &str) -> &'a Tag {
    match argument(context, name) {
        Value::Nbt(tag) => tag,
        other => panic!("argument {name} is {other:?}, not NBT"),
    }
}

pub fn nbt_path<'a>(context: &'a Ctx, name: &str) -> &'a NbtPath {
    match argument(context, name) {
        Value::NbtPath(path) => path,
        other => panic!("argument {name} is {other:?}, not an NBT path"),
    }
}

pub fn component<'a>(context: &'a Ctx, name: &str) -> &'a Component {
    match argument(context, name) {
        Value::Component(component) => component,
        other => panic!("argument {name} is {other:?}, not a text component"),
    }
}

pub fn inline_nbt<'a>(context: &'a Ctx, name: &str) -> Option<&'a Tag> {
    match argument(context, name) {
        Value::Nbt(tag) => Some(tag),
        _ => None,
    }
}

pub fn identifier<'a>(context: &'a Ctx, name: &str) -> &'a str {
    match argument(context, name) {
        Value::Identifier(id) => id,
        other => panic!("argument {name} is {other:?}, not an identifier"),
    }
}

pub fn function_reference<'a>(context: &'a Ctx, name: &str) -> (bool, &'a str) {
    let (tag, id, _) = function_argument(context, name);
    (tag, id)
}

pub fn function_argument<'a>(context: &'a Ctx, name: &str) -> (bool, &'a str, &'a FunctionCache) {
    match argument(context, name) {
        Value::Function { tag, id, cache } => (*tag, id, cache),
        other => panic!("argument {name} is {other:?}, not a function"),
    }
}

pub fn float(context: &Ctx, name: &str) -> f32 {
    match argument(context, name) {
        Value::Float(value) => *value,
        other => panic!("argument {name} is {other:?}, not a float"),
    }
}

pub fn int_range(context: &Ctx, name: &str) -> Bounds<i32> {
    match argument(context, name) {
        Value::IntRange(bounds) => *bounds,
        other => panic!("argument {name} is {other:?}, not an int range"),
    }
}

pub fn double(context: &Ctx, name: &str) -> f64 {
    match argument(context, name) {
        Value::Double(value) => *value,
        other => panic!("argument {name} is {other:?}, not a double"),
    }
}

pub fn block_input<'a>(context: &'a Ctx, name: &str) -> &'a BlockInput {
    match argument(context, name) {
        Value::BlockInput(input) => input,
        other => panic!("argument {name} is {other:?}, not a block state"),
    }
}

pub fn block_predicate<'a>(context: &'a Ctx, name: &str) -> &'a BlockPredicate {
    match argument(context, name) {
        Value::BlockPredicate(predicate) => predicate,
        other => panic!("argument {name} is {other:?}, not a block predicate"),
    }
}

pub fn position<'a>(context: &'a Ctx, name: &str) -> &'a Coordinates {
    match argument(context, name) {
        Value::Coordinates(coordinates) => coordinates,
        other => panic!("argument {name} is {other:?}, not coordinates"),
    }
}

pub fn game_mode(context: &Ctx, name: &str) -> u8 {
    match argument(context, name) {
        Value::GameMode(mode) => *mode,
        other => panic!("argument {name} is {other:?}, not a game mode"),
    }
}

pub fn float_range(context: &Ctx, name: &str) -> Bounds<f64> {
    match argument(context, name) {
        Value::FloatRange(bounds) => *bounds,
        other => panic!("argument {name} is {other:?}, not a float range"),
    }
}

pub fn anchor(context: &Ctx, name: &str) -> Anchor {
    match argument(context, name) {
        Value::Anchor(anchor) => *anchor,
        other => panic!("argument {name} is {other:?}, not an anchor"),
    }
}

pub fn axes(context: &Ctx, name: &str) -> [bool; 3] {
    match argument(context, name) {
        Value::Axes(axes) => *axes,
        other => panic!("argument {name} is {other:?}, not axes"),
    }
}

pub fn swing_animation(context: &Ctx, name: &str) -> usize {
    match argument(context, name) {
        Value::SwingAnimation(animation) => *animation,
        other => panic!("argument {name} is {other:?}, not a swing animation"),
    }
}

pub fn item<'a>(context: &'a Ctx, name: &str) -> &'a ItemInput {
    match argument(context, name) {
        Value::Item(input) => input,
        other => panic!("argument {name} is {other:?}, not an item"),
    }
}

pub fn item_predicate<'a>(context: &'a Ctx, name: &str) -> &'a calcite_items::ItemTest {
    match argument(context, name) {
        Value::ItemPredicate(test) => test,
        other => panic!("argument {name} is {other:?}, not an item predicate"),
    }
}

pub fn slot_source<'a>(context: &'a Ctx, name: &str) -> &'a SlotArgument {
    match argument(context, name) {
        Value::SlotSource(source) => source,
        other => panic!("argument {name} is {other:?}, not a slot source"),
    }
}

pub fn named(context: &Ctx, name: &str) -> usize {
    match argument(context, name) {
        Value::Named(index) => *index,
        other => panic!("argument {name} is {other:?}, not a named value"),
    }
}

pub fn heightmap(context: &Ctx, name: &str) -> HeightmapKind {
    match argument(context, name) {
        Value::Heightmap(kind) => *kind,
        other => panic!("argument {name} is {other:?}, not a heightmap"),
    }
}

pub fn dimension(world: &World, context: &Ctx, name: &str) -> Result<usize, CommandError> {
    let id = identifier(context, name);
    world
        .level_index(id)
        .ok_or_else(|| failure(INVALID_DIMENSION, vec![string_tag(id)]))
}

pub fn particle<'a>(context: &'a Ctx, name: &str) -> &'a ParticleInput {
    match argument(context, name) {
        Value::Particle(input) => input,
        other => panic!("argument {name} is {other:?}, not a particle"),
    }
}

pub fn resource_or_tag<'a>(context: &'a Ctx, name: &str) -> &'a ResourceOrTag {
    match argument(context, name) {
        Value::ResourceOrTag(value) => value,
        other => panic!("argument {name} is {other:?}, not a resource or tag"),
    }
}

pub fn resources(context: &Ctx, name: &str) -> Result<Vec<String>, CommandError> {
    match argument(context, name) {
        Value::ResourcePattern(pattern) => super::resource_selector::select_resources(pattern),
        other => panic!("argument {name} is {other:?}, not selected resources"),
    }
}

pub fn loot_argument<'a>(context: &'a Ctx, name: &str) -> &'a LootArgument {
    match argument(context, name) {
        Value::Loot(found) => found,
        other => panic!("argument {name} is {other:?}, not a loot argument"),
    }
}
