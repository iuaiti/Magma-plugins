use calcite_data::{BlockSoundSet, entry_id, sound_set_keys};

use crate::fast_items::sound_event;
use crate::load::LoadedRegistry;

const REGISTRY: &str = "minecraft:block_sound_set";

pub fn block_sound_sets(registry: &LoadedRegistry) -> Vec<Option<(u32, BlockSoundSet)>> {
    sound_set_keys()
        .iter()
        .map(|key| {
            let entry = registry.entries.iter().find(|entry| entry.id == *key)?;
            let id = entry_id(REGISTRY, key).expect("a loaded sound set has a registry id");
            let set = &entry.value;
            Some((
                id,
                BlockSoundSet {
                    volume: set.at(0).float(),
                    pitch: set.at(1).float(),
                    break_sound: set.field(2).map(sound_event),
                    step_sound: set.field(3).map(sound_event),
                    place_sound: set.field(4).map(sound_event),
                    hit_sound: set.field(5).map(sound_event),
                    fall_sound: set.field(6).map(sound_event),
                },
            ))
        })
        .collect()
}
