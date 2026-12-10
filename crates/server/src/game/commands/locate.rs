use crate::clock::Moment;

use calcite_data::poi_types;
use calcite_nbt::Tag;
use calcite_structures::definition::{structure_index, structure_tag, structures};
use calcite_world::Occupancy;

use super::super::Game;
use super::super::text::Text;
use super::arguments::{ResourceOrTag, resource_entries, resource_or_tag};
use super::message::{CommandError, failure, string as string_tag};
use super::{Ctx, Executor};
use crate::log;
use crate::world::BiomeSearch;
use crate::world::blocks::Pos;

const STRUCTURE: &str = "structure";
const BIOME: &str = "biome";
const POI: &str = "poi";
const BIOMES: &str = "minecraft:worldgen/biome";
const POI_TYPES: &str = "minecraft:point_of_interest_type";
const MAX_STRUCTURE_SEARCH_RADIUS: i32 = 100;
const BIOME_SEARCH: BiomeSearch = BiomeSearch { radius: 6400, horizontal_step: 32, vertical_step: 64 };
const POI_SEARCH_RADIUS: i32 = 256;

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("locate structure structure", locate_structure),
    ("locate biome biome", locate_biome),
    ("locate poi poi", locate_poi),
];

struct Found<'a> {
    pos: Pos,
    name: &'a str,
}

fn printable(value: &ResourceOrTag) -> String {
    match value {
        ResourceOrTag::Resource(id) => id.clone(),
        ResourceOrTag::Tag(tag) => format!("#{tag}"),
    }
}

fn structure_holders(value: &ResourceOrTag) -> Vec<usize> {
    match value {
        ResourceOrTag::Resource(id) => structure_index(id).into_iter().collect(),
        ResourceOrTag::Tag(tag) => structure_tag(tag).unwrap_or_default().into_iter().map(usize::from).collect(),
    }
}

fn locate_structure(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let value = resource_or_tag(context, STRUCTURE);
    let name = printable(value);
    let holders = structure_holders(value);
    let origin = source_block(context);
    let started = Moment::now();
    let nearest = game.shared.world.levels[context.source.level].find_nearest_map_structure(&holders, origin, MAX_STRUCTURE_SEARCH_RADIUS, false);
    let elapsed = started.elapsed();
    let (pos, structure) = nearest.ok_or_else(|| failure("commands.locate.structure.not_found", vec![string_tag(&name)]))?;
    let found = Found { pos, name: structures()[structure].name };
    Ok(show_result(game, context, value, origin, &found, ("commands.locate.structure.success", false), elapsed.as_millis()))
}

fn locate_biome(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let value = resource_or_tag(context, BIOME);
    let entries = resource_entries(BIOMES).unwrap_or_default();
    let origin = source_block(context);
    let started = Moment::now();
    let level = &game.shared.world.levels[context.source.level];
    let nearest = level.find_closest_biome_3d(|biome| value.contains(BIOMES, entries, biome), origin, &BIOME_SEARCH);
    let elapsed = started.elapsed();
    let (pos, biome) = nearest.ok_or_else(|| failure("commands.locate.biome.not_found", vec![string_tag(&printable(value))]))?;
    let found = Found { pos, name: entries[biome as usize] };
    Ok(show_result(game, context, value, origin, &found, ("commands.locate.biome.success", true), elapsed.as_millis()))
}

fn locate_poi(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let value = resource_or_tag(context, POI);
    let entries = resource_entries(POI_TYPES).unwrap_or_default();
    let origin = source_block(context);
    let started = Moment::now();
    let level = &game.shared.world.levels[context.source.level];
    let allowed = |kind: u16| value.contains(POI_TYPES, entries, u32::from(kind));
    let records = level.poi.borrow_mut().in_range(&allowed, origin, POI_SEARCH_RADIUS, Occupancy::Any);
    let mut closest = None;
    for record in records {
        let distance = dist_sqr(record.pos, origin);
        if closest.as_ref().is_none_or(|(_, best)| distance < *best) {
            closest = Some((record, distance));
        }
    }
    let elapsed = started.elapsed();
    let (record, _) = closest.ok_or_else(|| failure("commands.locate.poi.not_found", vec![string_tag(&printable(value))]))?;
    let found = Found { pos: record.pos, name: poi_types()[usize::from(record.kind)].name };
    Ok(show_result(game, context, value, origin, &found, ("commands.locate.poi.success", false), elapsed.as_millis()))
}

fn source_block(context: &Ctx) -> Pos {
    context.source.position.map(|axis| axis.floor() as i32)
}

fn dist_sqr(a: Pos, b: Pos) -> f64 {
    (0..3).map(|axis| f64::from(a[axis]) - f64::from(b[axis])).map(|delta| delta * delta).sum()
}

fn located_distance(origin: Pos, found: Pos, include_y: bool) -> i32 {
    if include_y {
        return (dist_sqr(origin, found) as f32).sqrt().floor() as i32;
    }
    let [dx, dz] = [found[0] - origin[0], found[2] - origin[2]];
    (dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as f32).sqrt().floor() as i32
}

fn found_name(value: &ResourceOrTag, found: &Found) -> String {
    match value {
        ResourceOrTag::Resource(_) => printable(value),
        ResourceOrTag::Tag(_) => format!("{} ({})", printable(value), found.name),
    }
}

fn show_result(game: &Game, context: &Ctx, value: &ResourceOrTag, origin: Pos, found: &Found, (key, include_y): (&str, bool), millis: u128) -> i32 {
    let name = found_name(value, found);
    let [x, y, z] = found.pos;
    let distance = located_distance(origin, found.pos, include_y);
    let shown_y = if include_y { y.to_string() } else { "~".to_owned() };
    let coordinates = Text::translatable("chat.coordinates", vec![Tag::Int(x), string_tag(&shown_y), Tag::Int(z)]).into_tag();
    let tooltip = Text::translatable("chat.coordinates.tooltip", Vec::new()).into_tag();
    let link = Text::translatable("chat.square_brackets", vec![coordinates])
        .color("green")
        .suggest_command(&format!("/tp @s {x} {shown_y} {z}"))
        .hover_text(tooltip)
        .into_tag();
    let message = Text::translatable(key, vec![string_tag(&name), link, Tag::Int(distance)]).into_tag();
    game.send_success(&context.source, || message, false);
    log::info(&format!("Locating element {name} took {millis} ms"));
    distance
}
