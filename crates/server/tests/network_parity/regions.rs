use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use calcite_nbt::{Compound, Tag};
use calcite_world::ChunkStorage;

use super::saved::{difference, dump};

const DIMENSIONS: &str = "dimensions";
const REGION_CHUNKS: i32 = 32;
const MASKED: [&str; 2] = ["LastUpdate", "InhabitedTime"];
const SHOWN: usize = 3;
const EXACT_STATUSES: [&str; 6] = [
    "minecraft:structure_starts",
    "minecraft:structure_references",
    "minecraft:biomes",
    "minecraft:noise",
    "minecraft:surface",
    "minecraft:carvers",
];
const WORLDGEN_HEIGHTMAPS: [&str; 2] = ["WORLD_SURFACE_WG", "OCEAN_FLOOR_WG"];
const DECORATED_STATUSES: [&str; 4] = ["minecraft:features", "minecraft:initialize_light", "minecraft:light", "minecraft:spawn"];

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Saved,
    Generated,
    Decorated,
}

pub fn compare(vanilla: &Path, ours: &Path, view: View, unlit: Option<fn(&str, i32, i32) -> bool>) -> Vec<String> {
    let noise = view != View::Saved;
    let mut failures = Vec::new();
    for dimension in dimension_folders(&[vanilla, ours]) {
        let dimension = dimension.as_str();
        let folder = |root: &Path| root.join("world").join(dimension).join("region");
        let (vanilla_dir, our_dir) = (folder(vanilla), folder(ours));
        let regions: BTreeSet<(i32, i32)> = regions(&vanilla_dir).into_iter().chain(regions(&our_dir)).collect();
        let mut vanilla_storage = ChunkStorage::new(vanilla_dir);
        let mut our_storage = ChunkStorage::new(our_dir);
        let mut differing = Vec::new();
        let mut structures = [0; 2];
        for (region_x, region_z) in regions {
            for local in 0..REGION_CHUNKS * REGION_CHUNKS {
                let x = region_x * REGION_CHUNKS + local % REGION_CHUNKS;
                let z = region_z * REGION_CHUNKS + local / REGION_CHUNKS;
                let lightless = unlit.is_some_and(|unlit| unlit(dimension, x, z));
                let view = |read| {
                    let chunk = normalized(read);
                    let chunk = if noise { chunk.map(|chunk| chunk.map(|chunk| generated_view(chunk, view))) } else { chunk };
                    if lightless { chunk.map(|chunk| chunk.map(without_light)) } else { chunk }
                };
                let left = view(vanilla_storage.read(x, z));
                let right = view(our_storage.read(x, z));
                if let Ok(Some(chunk)) = &left {
                    count_structures(chunk, &mut structures);
                }
                if left != right {
                    let mut paths = Vec::new();
                    differences("", &left, &right, &mut paths);
                    differing.push((x, z, left, right, paths));
                }
            }
        }
        if noise && structures != [0; 2] {
            println!("{dimension}: {} structure starts and {} chunks with references compared", structures[0], structures[1]);
        }
        if differing.is_empty() {
            continue;
        }
        failures.push(format!("{dimension}: {} saved chunks differ", differing.len()));
        for (x, z, _, _, paths) in &differing {
            failures.push(format!("{dimension} chunk {x},{z}: {}", paths.join(", ")));
        }
        for (x, z, left, right, _) in differing.iter().take(SHOWN) {
            let dump = |side: &Result<Option<Compound>, String>| {
                let mut out = String::new();
                match side {
                    Ok(Some(chunk)) => dump(&Tag::Compound(chunk.clone()), "", 0, false, &[], &mut out),
                    other => out.push_str(&format!("{other:?}
")),
                }
                out
            };
            failures.push(difference(&format!("{dimension} chunk {x},{z}"), &dump(left), &dump(right)));
            if let (Ok(Some(left)), Ok(Some(right))) = (left, right) {
                failures.extend(block_differences([*x, *z], left, right));
            }
        }
    }
    failures
}

fn dimension_folders(servers: &[&Path]) -> BTreeSet<String> {
    let mut folders = BTreeSet::new();
    for server in servers {
        let Ok(namespaces) = fs::read_dir(server.join("world").join(DIMENSIONS)) else {
            continue;
        };
        for namespace in namespaces.flatten() {
            let Ok(dimensions) = fs::read_dir(namespace.path()) else {
                continue;
            };
            for dimension in dimensions.flatten() {
                folders.insert(format!("{DIMENSIONS}/{}/{}", namespace.file_name().to_string_lossy(), dimension.file_name().to_string_lossy()));
            }
        }
    }
    folders
}

fn differences(path: &str, left: &Result<Option<Compound>, String>, right: &Result<Option<Compound>, String>, out: &mut Vec<String>) {
    match (left, right) {
        (Ok(Some(left)), Ok(Some(right))) => compound_differences(path, left, right, out),
        (left, right) => out.push(format!("vanilla {} but ours {}", presence(left), presence(right))),
    }
}

fn presence(side: &Result<Option<Compound>, String>) -> String {
    match side {
        Ok(Some(_)) => "has the chunk".to_owned(),
        Ok(None) => "has no chunk".to_owned(),
        Err(error) => format!("is unreadable ({error})"),
    }
}

fn compound_differences(path: &str, left: &Compound, right: &Compound, out: &mut Vec<String>) {
    let keys: BTreeSet<&str> = left.iter().chain(right.iter()).map(|(key, _)| key).collect();
    for key in keys {
        let inner = if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
        match (left.get(key), right.get(key)) {
            (Some(a), Some(b)) => tag_differences(&inner, a, b, out),
            (Some(_), None) => out.push(format!("{inner} only in vanilla")),
            (None, Some(_)) => out.push(format!("{inner} only in ours")),
            (None, None) => {}
        }
    }
}

fn tag_differences(path: &str, left: &Tag, right: &Tag, out: &mut Vec<String>) {
    match (left, right) {
        (Tag::Compound(a), Tag::Compound(b)) => compound_differences(path, a, b, out),
        (Tag::List(a), Tag::List(b)) if keyed_by_y(a) && keyed_by_y(b) => {
            let ys: BTreeSet<i8> = a.iter().chain(b).filter_map(section_y).collect();
            for y in ys {
                let find = |list: &[Tag]| list.iter().find(|element| section_y(element) == Some(y)).cloned();
                let inner = format!("{path}[Y={y}]");
                match (find(a), find(b)) {
                    (Some(a), Some(b)) => tag_differences(&inner, &a, &b, out),
                    (Some(_), None) => out.push(format!("{inner} only in vanilla")),
                    (None, Some(_)) => out.push(format!("{inner} only in ours")),
                    (None, None) => {}
                }
            }
        }
        (Tag::List(a), Tag::List(b)) if a.len() == b.len() => {
            for (index, (a, b)) in a.iter().zip(b).enumerate() {
                tag_differences(&format!("{path}[{index}]"), a, b, out);
            }
        }
        (a @ (Tag::List(_) | Tag::Compound(_)), b) | (a, b @ (Tag::List(_) | Tag::Compound(_))) if a != b => out.push(format!("{path} differs")),
        (a, b) if a != b => out.push(format!("{path} differs: vanilla {a:?}, ours {b:?}")),
        _ => {}
    }
}

fn keyed_by_y(list: &[Tag]) -> bool {
    !list.is_empty() && list.iter().all(|element| section_y(element).is_some())
}

fn section_y(tag: &Tag) -> Option<i8> {
    match tag {
        Tag::Compound(compound) => compound.byte("Y"),
        _ => None,
    }
}

fn count_structures(chunk: &Compound, [starts, referencing]: &mut [usize; 2]) {
    let Some(structures) = chunk.compound("structures") else {
        return;
    };
    *starts += structures.compound("starts").map_or(0, Compound::len);
    *referencing += usize::from(structures.compound("References").is_some_and(|references| !references.is_empty()));
}

fn generated_view(mut chunk: Compound, view: View) -> Compound {
    let status = chunk.string("status").unwrap_or_default();
    if EXACT_STATUSES.contains(&status) {
        return chunk;
    }
    let blocks = view == View::Decorated && DECORATED_STATUSES.contains(&status);
    let mut kept = Compound::new();
    let decorated: &[&str] = if blocks { &["block_entities"] } else { &[] };
    for &key in ["status", "xPos", "yPos", "zPos", "structures"].iter().chain(decorated) {
        if let Some(value) = chunk.get(key) {
            kept.insert(key.to_owned(), value.clone());
        }
    }
    if let Some(Tag::Compound(heightmaps)) = chunk.get("Heightmaps") {
        let mut worldgen = Compound::new();
        for key in WORLDGEN_HEIGHTMAPS {
            if let Some(value) = heightmaps.get(key) {
                worldgen.insert(key.to_owned(), value.clone());
            }
        }
        kept.insert("Heightmaps".to_owned(), Tag::Compound(worldgen));
    }
    if let Some(Tag::List(sections)) = chunk.get_mut("sections") {
        let biomes = sections
            .iter()
            .filter_map(|section| match section {
                Tag::Compound(section) => {
                    let mut only = Compound::new();
                    only.insert("Y".to_owned(), section.get("Y")?.clone());
                    only.insert("biomes".to_owned(), section.get("biomes")?.clone());
                    if blocks && let Some(states) = section.get("block_states") {
                        only.insert("block_states".to_owned(), states.clone());
                    }
                    Some(Tag::Compound(only))
                }
                _ => None,
            })
            .collect();
        kept.insert("sections".to_owned(), Tag::List(biomes));
    }
    kept
}

fn without_light(mut chunk: Compound) -> Compound {
    if let Some(Tag::List(sections)) = chunk.get_mut("sections") {
        for section in sections.iter_mut() {
            if let Tag::Compound(section) = section {
                section.remove("SkyLight");
                section.remove("BlockLight");
            }
        }
        sections.retain(|section| !matches!(section, Tag::Compound(section) if section.len() == 1));
    }
    chunk
}

fn regions(dir: &Path) -> Vec<(i32, i32)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let coordinates = name.strip_prefix("r.")?.strip_suffix(".mca")?;
            let (x, z) = coordinates.split_once('.')?;
            Some((x.parse().ok()?, z.parse().ok()?))
        })
        .collect()
}

fn normalized(read: Result<Option<Compound>, String>) -> Result<Option<Compound>, String> {
    read.map(|chunk| {
        chunk.map(|mut chunk| {
            for key in MASKED {
                if chunk.get(key).is_some() {
                    chunk.insert(key.to_owned(), Tag::Long(0));
                }
            }
            let below_world = chunk.int("yPos").map(|y| y - 1);
            if let Some(Tag::List(sections)) = chunk.get_mut("sections") {
                sections.retain(|section| !is_dark_layer_below_world(section, below_world));
            }
            chunk
        })
    })
}

fn is_dark_layer_below_world(section: &Tag, below_world: Option<i32>) -> bool {
    let Tag::Compound(section) = section else {
        return false;
    };
    section.len() == 2
        && section.byte("Y").map(i32::from) == below_world
        && section.byte_array("SkyLight").is_some_and(|light| light.iter().all(|&level| level == 0))
}

const SHOWN_BLOCKS: usize = 12;
const SECTION_BLOCKS: usize = 4096;

fn block_differences([x, z]: [i32; 2], left: &Compound, right: &Compound) -> Vec<String> {
    let (Some(left), Some(right)) = (left.list("sections"), right.list("sections")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for section in left {
        let Some(y) = section_y(section) else {
            continue;
        };
        let other = right.iter().find(|other| section_y(other) == Some(y));
        let (Some(vanilla), Some(ours)) = (section_blocks(section), other.and_then(section_blocks)) else {
            continue;
        };
        for index in 0..SECTION_BLOCKS {
            if vanilla[index] != ours[index] && out.len() < SHOWN_BLOCKS {
                let position = [(x << 4) + (index & 15) as i32, i32::from(y) * 16 + (index >> 8) as i32, (z << 4) + (index >> 4 & 15) as i32];
                out.push(format!("  block {position:?} vanilla {} ours {}", vanilla[index], ours[index]));
            }
        }
    }
    out
}

fn section_blocks(section: &Tag) -> Option<Vec<String>> {
    let Tag::Compound(section) = section else {
        return None;
    };
    let states = section.compound("block_states")?;
    let palette: Vec<String> = states.list("palette")?.iter().map(Tag::to_string).collect();
    let Some(data) = states.long_array("data") else {
        return Some(vec![palette.first()?.clone(); SECTION_BLOCKS]);
    };
    let bits = (usize::BITS - (palette.len() - 1).leading_zeros()).max(4) as usize;
    let per_long = 64 / bits;
    let mask = (1u64 << bits) - 1;
    (0..SECTION_BLOCKS)
        .map(|index| {
            let long = *data.get(index / per_long)? as u64;
            let value = (long >> (index % per_long * bits)) & mask;
            palette.get(value as usize).cloned()
        })
        .collect()
}
