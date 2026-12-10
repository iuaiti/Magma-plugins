use std::fs;
use std::path::Path;

use calcite_nbt::{Compound, Tag};
use calcite_world::ChunkStorage;

const LEVELS: [&str; 3] = ["overworld", "the_nether", "the_end"];
const REGION_SIZE: i32 = 32;
const MASKED: &str = "masked";
const TIMED: [&str; 6] = ["UUID", "Age", "Time", "EggLayTime", "LastGossipDecay", "anger_end_time"];
const THROWN: [&str; 2] = ["minecraft:item", "minecraft:experience_orb"];
const ENTITIES: &str = "Entities";
const THROWN_RANDOM: [&str; 3] = ["Motion", "Pos", "Rotation"];
const ATTRIBUTES: &str = "attributes";
const ACTIVE_EFFECTS: &str = "active_effects";
const SPAWN_RANDOM: [&str; 3] = ["LeftHanded", "sound_variant", "Rotation"];
const RANDOM_SPAWN_BONUS: &str = "minecraft:random_spawn_bonus";
const AMOUNT: &str = "amount";
const BRAIN: &str = "Brain";
const MEMORIES: &str = "memories";
const SPAWN_MEMORIES: [&str; 2] = ["minecraft:long_jump_cooling_down", "minecraft:ram_cooldown_ticks"];
const TIMED_MEMORIES: [&str; 1] = ["minecraft:last_woken"];
const BOOST_TIME_TOTAL: &str = "boost_time_total";

fn mask_memories(brain: &mut Tag, finalized: bool) {
    let Tag::Compound(brain) = brain else {
        return;
    };
    let Some(Tag::Compound(memories)) = brain.get_mut(MEMORIES) else {
        return;
    };
    let spawned: &[&str] = if finalized { &SPAWN_MEMORIES } else { &[] };
    for memory in spawned.iter().chain(&TIMED_MEMORIES) {
        if let Some(value) = memories.get_mut(memory) {
            *value = Tag::String(MASKED.to_owned());
        }
    }
}

pub fn compare(vanilla: &Path, ours: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    for level in LEVELS {
        let folder = format!("world/dimensions/minecraft/{level}/entities");
        let (left, right) = (dump(&vanilla.join(&folder)), dump(&ours.join(&folder)));
        if left != right {
            failures.push(format!("{folder}:\n  vanilla {left:?}\n  ours    {right:?}"));
        }
    }
    failures
}

fn dump(dir: &Path) -> Vec<String> {
    let mut regions: Vec<(i32, i32)> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let mut parts = name.strip_prefix("r.")?.strip_suffix(".mca")?.split('.');
                    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    regions.sort_unstable();
    let mut storage = ChunkStorage::new(dir.to_path_buf());
    let mut chunks = Vec::new();
    let mut thrown = Vec::new();
    for (region_x, region_z) in regions {
        for local in 0..REGION_SIZE * REGION_SIZE {
            let x = region_x * REGION_SIZE + local % REGION_SIZE;
            let z = region_z * REGION_SIZE + local / REGION_SIZE;
            if let Ok(Some(mut chunk)) = storage.read(x, z) {
                mask_random(&mut chunk);
                if take_thrown(&mut chunk, &mut thrown) {
                    chunks.push(format!("{x},{z}: {chunk:?}"));
                }
            }
        }
    }
    thrown.sort_unstable();
    chunks.extend(thrown.into_iter().map(|entity| format!("thrown: {entity}")));
    chunks
}

fn take_thrown(chunk: &mut Compound, thrown: &mut Vec<String>) -> bool {
    let Some(Tag::List(entities)) = chunk.get_mut(ENTITIES) else {
        return true;
    };
    let had_entities = !entities.is_empty();
    entities.retain(|entity| {
        let Tag::Compound(entity) = entity else {
            return true;
        };
        let keep = !entity.string("id").is_some_and(|id| THROWN.contains(&id));
        if !keep {
            thrown.push(format!("{entity:?}"));
        }
        keep
    });
    !had_entities || !entities.is_empty()
}

fn mask_random(compound: &mut Compound) {
    let thrown = compound.string("id").is_some_and(|id| THROWN.contains(&id));
    let finalized = compound.get(ATTRIBUTES).is_some_and(|attributes| format!("{attributes:?}").contains(RANDOM_SPAWN_BONUS));
    if compound.string("id") == Some(RANDOM_SPAWN_BONUS) {
        compound.insert(AMOUNT.to_owned(), Tag::String(MASKED.to_owned()));
    }
    let keys: Vec<String> = compound.iter().map(|(key, _)| key.to_owned()).collect();
    for key in keys {
        let Some(value) = compound.get_mut(&key) else {
            continue;
        };
        match value {
            _ if TIMED.contains(&key.as_str()) || finalized && SPAWN_RANDOM.contains(&key.as_str()) => *value = Tag::String(MASKED.to_owned()),
            Tag::Int(total) if key == BOOST_TIME_TOTAL && *total != 0 => *value = Tag::String(MASKED.to_owned()),
            _ if thrown && THROWN_RANDOM.contains(&key.as_str()) => *value = Tag::String(MASKED.to_owned()),
            _ if key == BRAIN => mask_memories(value, finalized),
            Tag::Compound(inner) => mask_random(inner),
            Tag::List(items) => {
                if key == ATTRIBUTES || key == ACTIVE_EFFECTS {
                    items.sort_by_key(|item| format!("{item:?}"));
                }
                for item in items {
                    if let Tag::Compound(inner) = item {
                        mask_random(inner);
                    }
                }
            }
            _ => {}
        }
    }
}
