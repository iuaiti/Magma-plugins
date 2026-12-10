use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use calcite_data::{DispenseBehavior, DispenseSound, ShootProjectile, SoundEvent, entry_id};
use calcite_java::json::JsonElement as Json;
use calcite_nbt::Tag;

use crate::codecs::dispense_behavior::DISPENSE_BEHAVIOR;
use crate::encode::encode;
use crate::fast_enchantments::json::{float_provider, get, kind, leak, list, number, text};
use crate::inline;
use crate::load::LoadedRegistry;

const SOUND_EVENTS: &str = "minecraft:sound_event";
const BLOCK_TRANSFORMERS: &str = "minecraft:block_transformer";

static DIRECT_SOUNDS: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);

pub fn dispense_behaviors(registry: &LoadedRegistry) -> Vec<&'static [DispenseBehavior]> {
    registry.entries.iter().map(|entry| leak(parse_dispense_behaviors(&encode(&DISPENSE_BEHAVIOR, &entry.value)))).collect()
}

pub fn parse_dispense_behaviors(tag: &Tag) -> Vec<DispenseBehavior> {
    list(&inline::json(tag)).iter().map(behavior).collect()
}

fn behavior(value: &Json) -> DispenseBehavior {
    let name = kind(value).expect("a dispense behavior names its type");
    if let Some(unit) = DispenseBehavior::unit(name) {
        return unit;
    }
    match name {
        "minecraft:shoot_projectile" => DispenseBehavior::ShootProjectile(shoot_projectile(value)),
        "minecraft:transform_block" => {
            let transformer = get(value, "transformer").and_then(text).expect("a transform behavior names its transformer");
            DispenseBehavior::TransformBlock(entry_id(BLOCK_TRANSFORMERS, transformer).expect("block transformers are checked when they decode"))
        }
        other => unreachable!("{other} is a checked dispense behavior type"),
    }
}

fn shoot_projectile(value: &Json) -> ShootProjectile {
    let field = |key: &str| get(value, key).and_then(number).expect("a projectile behavior has its numbers");
    let offset = get(value, "offset").map(list).expect("a projectile behavior has an offset");
    ShootProjectile {
        offset: std::array::from_fn(|axis| number(&offset[axis]).expect("an offset holds numbers")),
        scale: field("scale"),
        uncertainty: field("uncertainty") as f32,
        power: field("power") as f32,
        sound: get(value, "sound").map(dispense_sound),
    }
}

fn dispense_sound(value: &Json) -> DispenseSound {
    let provider = |key: &str| get(value, key).and_then(float_provider).expect("a dispense sound has float providers");
    DispenseSound {
        sound: sound_event(get(value, "sound").expect("a dispense sound names its sound")),
        volume: provider("volume"),
        pitch: provider("pitch"),
    }
}

pub(crate) fn sound_event(value: &Json) -> SoundEvent {
    if let Some(name) = text(value) {
        return SoundEvent::Registered(entry_id(SOUND_EVENTS, name).expect("sound events are checked when they decode"));
    }
    let name = get(value, "sound_id").and_then(text).expect("a direct sound event has an id");
    let range = get(value, "range").and_then(number).map(|range| range as f32);
    SoundEvent::Direct(interned(name), range)
}

fn interned(name: &str) -> &'static str {
    let mut names = DIRECT_SOUNDS.lock().unwrap_or_else(PoisonError::into_inner);
    let names = names.get_or_insert_with(HashSet::new);
    if let Some(known) = names.get(name) {
        return known;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(leaked);
    leaked
}
