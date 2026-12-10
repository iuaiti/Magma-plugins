use calcite_data::{Direction, DropStrategy, TransformData, TransformParticle};

use crate::codecs::block_transformer::BLOCK_TRANSFORMER;
use crate::encode::encode;
use crate::fast_dispensing::sound_event;
use crate::fast_enchantments::json::{Json, boolean, get, leak, list, name, number, text};
use crate::inline;
use crate::load::LoadedRegistry;

const DIRECTIONS: [(&str, Direction); 6] = [
    ("down", Direction::Down),
    ("up", Direction::Up),
    ("north", Direction::North),
    ("south", Direction::South),
    ("west", Direction::West),
    ("east", Direction::East),
];

pub fn transformers(registry: &LoadedRegistry) -> Vec<&'static [TransformData]> {
    registry
        .entries
        .iter()
        .map(|entry| {
            let transforms = inline::json(&encode(&BLOCK_TRANSFORMER, &entry.value));
            leak(list(&transforms).iter().map(transform).collect())
        })
        .collect()
}

fn transform(value: &Json) -> TransformData {
    let field = |key: &str| get(value, key).and_then(text);
    let flag = |key: &str, default: bool| get(value, key).and_then(boolean).unwrap_or(default);
    let particle = match field("particle") {
        Some("scrape") => TransformParticle::Scrape,
        Some("wax_on") => TransformParticle::WaxOn,
        Some("wax_off") => TransformParticle::WaxOff,
        _ => TransformParticle::None,
    };
    let faces = get(value, "disallowed_faces").map_or(&[][..], list).iter().filter_map(|face| DIRECTIONS.iter().find(|(known, _)| Some(*known) == text(face)).map(|(_, direction)| *direction));
    TransformData {
        block_state_provider: name(&get(value, "block_state_provider").expect("a transform has a block state provider").to_string()),
        sound: get(value, "sound").map(sound_event),
        particle,
        disallowed_faces: leak(faces.collect()),
        loot: field("loot").map(name),
        drop_strategy: if field("drop_strategy") == Some("clicked_face") { DropStrategy::ClickedFace } else { DropStrategy::FromMiddle },
        update_from_neighbors: flag("update_from_neighbors", true),
        copper_chest: field("transform_type") == Some("copper_chest"),
        consume_on_use: flag("consume_on_use", true),
        item_damage_per_use: get(value, "item_damage_per_use").and_then(number).map_or(0, |damage| damage as i32),
    }
}
