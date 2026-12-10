use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};

use calcite_data::{Block, BlockState, DimensionType};
use calcite_nbt::{Compound, Tag};
use calcite_random::LegacyRandom;
use calcite_structures::StructureStart;
use calcite_structures::definition::structures;
use calcite_structures::legacy::simple::{SWAMP_HUT, scattered_piece_at};
use calcite_world::{Loaded, RandomSequences, Recoverable, Weather, WorldBorder, parse};

use super::chunk_map::ChunkMap;
use super::drops::SharedSequences;
use super::generation::Generator;
use super::maps::{MapStore, SharedMaps};
use super::weather::LevelWeather;
use super::{Level, LevelSetup};

pub const RADIUS: i32 = 2;
const MAX_CHAINED_UPDATES: i32 = 1_000_000;
pub const NOWHERE: &str = "shell-level-has-no-saved-data";
const BIOME: &str = "minecraft:plains";
const SEA_LEVEL: i32 = 63;
const SWAMP_HUT_NAME: &str = "minecraft:swamp_hut";

pub struct Shell {
    pub level: Level,
    pending: Vec<((i32, i32), calcite_world::Chunk)>,
}

pub fn state(text: &str) -> BlockState {
    let (name, properties) = text.split_once('[').unwrap_or((text, ""));
    let block = Block::from_name(name).unwrap_or_else(|| panic!("{name} is a block"));
    properties
        .trim_end_matches(']')
        .split(',')
        .filter(|pair| !pair.is_empty())
        .fold(block.default_state(), |state, pair| {
            let (property, value) = pair.split_once('=').expect("properties are name=value");
            state.with_named(property, value).unwrap_or_else(|| panic!("{text} has {pair}"))
        })
}

pub fn number<T: std::str::FromStr>(words: &[&str], index: usize) -> T {
    words[index].parse().unwrap_or_else(|_| panic!("{} is a number", words[index]))
}

pub fn vector(words: &[&str], first: usize) -> [f64; 3] {
    [number(words, first), number(words, first + 1), number(words, first + 2)]
}

fn empty_chunk(x: i32, z: i32, dimension: &DimensionType, biome: &str) -> calcite_world::Chunk {
    let mut root = Compound::new();
    root.insert("status".into(), Tag::String("minecraft:full".into()));
    let mut sections = Vec::new();
    for y in dimension.min_section()..dimension.min_section() + dimension.section_count() as i32 {
        let mut biomes = Compound::new();
        biomes.insert("palette".into(), Tag::List(vec![Tag::String(biome.into())]));
        let mut section = Compound::new();
        section.insert("Y".into(), Tag::Byte(y as i8));
        section.insert("biomes".into(), Tag::Compound(biomes));
        sections.push(Tag::Compound(section));
    }
    root.insert("sections".into(), Tag::List(sections));
    match parse(&root, x, z, dimension, &mut Recoverable::default()) {
        Loaded::Full(chunk) => *chunk,
        _ => panic!("an empty test chunk parses"),
    }
}

impl Shell {
    pub fn new(dimension: &str) -> Shell {
        Shell::with(dimension, BIOME, SEA_LEVEL)
    }

    pub fn with(dimension: &str, biome: &str, sea_level: i32) -> Shell {
        calcite_parity::install_reference();
        static LOOT: Once = Once::new();
        LOOT.call_once(calcite_loot::decode::load_vanilla);
        calcite_registries::install_vanilla();
        let dimension_name = format!("minecraft:{dimension}");
        let (_, dimension_type) = DimensionType::named(&dimension_name).expect("a vanilla dimension type");
        let weather = Weather::load(None).value;
        let mut level = Level::new(LevelSetup {
            name: dimension_name.clone(),
            dimension_type,
            type_id: Some(0),
            sea_level,
            border: WorldBorder::load(None).value,
            weather: LevelWeather::new(&dimension_name, dimension_type, &weather),
            sequences: SharedSequences::new(RandomSequences::load(None).value),
            loot: super::loot_world::LootWorld {
                scores: super::loot_world::ScoreMirror::default(),
                storage: super::loot_world::SharedStorage::new(Path::new(NOWHERE)),
                clocks: calcite_world::ClockTicks::default(),
            },
            follow_ups: super::follow_ups::FollowUps::default(),
            maps: SharedMaps::new(MapStore::new(Path::new(NOWHERE))),
            templates: super::templates::SharedTemplates::new(Path::new(NOWHERE)),
            world_seed: 0,
            chunk_map: ChunkMap::new(RADIUS + 2, RADIUS + 2, false),
            generator: Generator::Unsupported,
            poi_folder: PathBuf::from(NOWHERE),
            reporter: super::chunk_report::ChunkReporter::new(Path::new(NOWHERE)).for_dimension(&dimension_name),
            dragon_fight: dimension_type.has_ender_dragon_fight.then(|| super::dragon_fight::DragonFight::load(None, 0).value),
            raids: super::raids::Raids::default(),
        });
        for x in -RADIUS..=RADIUS {
            for z in -RADIUS..=RADIUS {
                level.chunk_map.set_forced((x, z), true);
            }
        }
        level.chunk_map.update();
        level.blocks.set_max_chained_updates(MAX_CHAINED_UPDATES);
        *level.random = LegacyRandom::new(0);
        let pending = (-RADIUS..=RADIUS)
            .flat_map(|x| (-RADIUS..=RADIUS).map(move |z| (x, z)))
            .map(|(x, z)| ((x, z), empty_chunk(x, z, dimension_type, biome)))
            .collect();
        Shell { level, pending }
    }

    pub fn raw_set(&mut self, [x, y, z]: [i32; 3], state: BlockState) {
        let (_, chunk) = self
            .pending
            .iter_mut()
            .find(|(key, _)| *key == (x >> 4, z >> 4))
            .expect("setup stays in the test chunks");
        chunk.set_block((x & 15) as usize, y, (z & 15) as usize, state);
    }

    pub fn start(&mut self) {
        for ((x, z), chunk) in std::mem::take(&mut self.pending) {
            self.level.insert_loaded((x, z), Arc::new(chunk), false);
            self.level.start_ticking_chunk((x, z), 0);
            self.level.light_loaded(x, z);
        }
        self.level.update_light();
        self.level.blocks.log.clear();
    }

    pub fn setup(&mut self, words: &[&str]) -> bool {
        let pos = |first: usize| [number(words, first), number(words, first + 1), number(words, first + 2)];
        match words[0] {
            "fill" => {
                let (from, to, filler): ([i32; 3], [i32; 3], _) = (pos(1), pos(4), state(words[7]));
                for y in from[1]..=to[1] {
                    for z in from[2]..=to[2] {
                        for x in from[0]..=to[0] {
                            self.raw_set([x, y, z], filler);
                        }
                    }
                }
            }
            "set" => self.raw_set(pos(1), state(words[4])),
            "start" => self.start(),
            _ => return false,
        }
        true
    }

    pub fn add_hut(&mut self, corner: [i32; 2], seed: i64) {
        let structure = structures().iter().position(|definition| definition.name == SWAMP_HUT_NAME).expect("vanilla has swamp huts");
        let piece = scattered_piece_at(&mut LegacyRandom::new(seed), corner, SWAMP_HUT);
        let source = (corner[0] >> 4, corner[1] >> 4);
        self.level.structures.add_start(source, StructureStart::new(structure, [source.0, source.1], 0, vec![piece]));
        for x in -RADIUS..=RADIUS {
            for z in -RADIUS..=RADIUS {
                let references = self.level.structures.create_references((x, z));
                self.level.structures.set_references((x, z), references);
            }
        }
    }

    pub fn blocks_hash(&self) -> i64 {
        let mut hash = 0i64;
        for x in -RADIUS * 16..(RADIUS + 1) * 16 {
            for z in -RADIUS * 16..(RADIUS + 1) * 16 {
                for y in self.level.min_y()..=self.level.max_y() {
                    hash = hash.wrapping_mul(31).wrapping_add(i64::from(self.level.block([x, y, z]).id()));
                }
            }
        }
        hash
    }
}

pub fn script_lines(script: &str) -> impl Iterator<Item = Vec<&str>> {
    script
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|text| !text.is_empty())
        .map(|text| text.split_whitespace().collect())
}
