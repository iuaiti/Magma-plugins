use std::cell::{Cell, RefCell};
use std::sync::Arc;

use calcite_data::{BlockState, tags};
use calcite_loot::{CopyOperation, StoredNumber};
use calcite_nbt::{Compound, Tag};
use calcite_loot::{BlockSource, ExplorationRequest, FoundMap, PackedLoot, SlotItems};


use super::Level;
use super::chunk_map::{ChunkPos, ChunkStatus, RULES};
use super::generation::Worldgen;
use super::maps::{MapData, preview_samples, render_biome_preview};

const BIOMES: &str = "minecraft:worldgen/biome";
const WATER_ON_MAP_OUTLINES: &str = "minecraft:water_on_map_outlines";

pub struct Exploring<'a> {
    level: RefCell<&'a mut Level>,
    dimension: String,
}

pub struct Peeking<'a> {
    level: &'a Level,
    dimension: String,
    explores: Cell<bool>,
}

impl<'a> Peeking<'a> {
    pub fn new(level: &'a Level) -> Peeking<'a> {
        Peeking { level, dimension: level.name.clone(), explores: Cell::new(false) }
    }

    pub fn explored(&self) -> bool {
        self.explores.get()
    }
}

impl<'a> Exploring<'a> {
    pub fn new(level: &'a mut Level) -> Exploring<'a> {
        let dimension = level.name.clone();
        Exploring { level: RefCell::new(level), dimension }
    }
}

impl BlockSource for Exploring<'_> {
    fn unpacked_slots(&self, packed: &PackedLoot, items: &SlotItems, outer: &mut dyn calcite_loot::LootRandom) -> SlotItems {
        self.level.borrow().unpack_in_roll(packed, items, Some(outer))
    }

    fn loaded_state(&self, pos: [i32; 3]) -> Option<BlockState> {
        self.level.borrow().loaded_state(pos)
    }

    fn is_loaded(&self, pos: [i32; 3]) -> bool {
        self.level.borrow().is_loaded(pos)
    }

    fn loaded_biome(&self, pos: [i32; 3]) -> Option<u32> {
        self.level.borrow().loaded_biome(pos)
    }

    fn dimension_attribute(&self, attribute: usize) -> calcite_data::EnvValue {
        self.level.borrow().dimension_attribute(attribute)
    }

    fn attribute_at(&self, attribute: usize, pos: [f64; 3]) -> calcite_data::EnvValue {
        self.level.borrow().attribute(attribute, pos)
    }

    fn exploration_map(&self, request: &ExplorationRequest) -> Option<FoundMap> {
        self.level.borrow_mut().explore_map(request)
    }

    fn log_error(&self, message: &str) {
        crate::log::error(message);
    }

    fn log_warn(&self, message: &str) {
        crate::log::warn(message);
    }

    fn weather(&self) -> (bool, bool) {
        self.level.borrow().weather()
    }

    fn score(&self, holder: &str, objective: &str) -> Option<i32> {
        self.level.borrow().score(holder, objective)
    }

    fn stored_number(&self, access: &StoredNumber) -> Option<Tag> {
        self.level.borrow().stored_number(access)
    }

    fn clock_ticks(&self, clock: u32) -> Option<i64> {
        self.level.borrow().clock_ticks(clock)
    }

    fn storage(&self, id: &str) -> Tag {
        self.level.borrow().storage(id)
    }

    fn copy_custom_data(&self, operations: &[CopyOperation], source: &Tag, target: Option<&Compound>) -> Option<Compound> {
        self.level.borrow().copy_custom_data(operations, source, target)
    }

    fn dimension(&self) -> &str {
        &self.dimension
    }

    fn structure_piece_at(&self, pos: [i32; 3], structures: &[u16]) -> bool {
        self.level.borrow().structure_piece_at(pos, structures)
    }

    fn smokey(&self, pos: [i32; 3]) -> bool {
        BlockSource::smokey(&**self.level.borrow(), pos)
    }

    fn max_local_raw_brightness(&self, pos: [i32; 3]) -> i32 {
        BlockSource::max_local_raw_brightness(&**self.level.borrow(), pos)
    }

    fn can_see_sky(&self, pos: [i32; 3]) -> bool {
        BlockSource::can_see_sky(&**self.level.borrow(), pos)
    }

    fn block_entity_data(&self, pos: [i32; 3]) -> Option<Compound> {
        self.level.borrow().block_entity_data(pos)
    }

    fn block_entity_components(&self, pos: [i32; 3]) -> Option<Vec<(u16, calcite_items::Value)>> {
        self.level.borrow().block_entity_components(pos)
    }

    fn team(&self, holder: &str) -> Option<String> {
        self.level.borrow().team(holder)
    }
}

impl BlockSource for Peeking<'_> {
    fn unpacked_slots(&self, packed: &PackedLoot, items: &SlotItems, outer: &mut dyn calcite_loot::LootRandom) -> SlotItems {
        self.level.unpack_in_roll(packed, items, Some(outer))
    }

    fn loaded_state(&self, pos: [i32; 3]) -> Option<BlockState> {
        self.level.loaded_state(pos)
    }

    fn is_loaded(&self, pos: [i32; 3]) -> bool {
        self.level.is_loaded(pos)
    }

    fn loaded_biome(&self, pos: [i32; 3]) -> Option<u32> {
        self.level.loaded_biome(pos)
    }

    fn dimension_attribute(&self, attribute: usize) -> calcite_data::EnvValue {
        self.level.dimension_attribute(attribute)
    }

    fn attribute_at(&self, attribute: usize, pos: [f64; 3]) -> calcite_data::EnvValue {
        self.level.attribute(attribute, pos)
    }

    fn exploration_map(&self, _request: &ExplorationRequest) -> Option<FoundMap> {
        self.explores.set(true);
        None
    }

    fn log_error(&self, message: &str) {
        crate::log::error(message);
    }

    fn log_warn(&self, message: &str) {
        crate::log::warn(message);
    }

    fn weather(&self) -> (bool, bool) {
        self.level.weather()
    }

    fn score(&self, holder: &str, objective: &str) -> Option<i32> {
        self.level.score(holder, objective)
    }

    fn stored_number(&self, access: &StoredNumber) -> Option<Tag> {
        self.level.stored_number(access)
    }

    fn clock_ticks(&self, clock: u32) -> Option<i64> {
        self.level.clock_ticks(clock)
    }

    fn storage(&self, id: &str) -> Tag {
        self.level.storage(id)
    }

    fn copy_custom_data(&self, operations: &[CopyOperation], source: &Tag, target: Option<&Compound>) -> Option<Compound> {
        self.level.copy_custom_data(operations, source, target)
    }

    fn dimension(&self) -> &str {
        &self.dimension
    }

    fn structure_piece_at(&self, pos: [i32; 3], structures: &[u16]) -> bool {
        self.level.structure_piece_at(pos, structures)
    }

    fn smokey(&self, pos: [i32; 3]) -> bool {
        BlockSource::smokey(self.level, pos)
    }

    fn max_local_raw_brightness(&self, pos: [i32; 3]) -> i32 {
        BlockSource::max_local_raw_brightness(self.level, pos)
    }

    fn can_see_sky(&self, pos: [i32; 3]) -> bool {
        BlockSource::can_see_sky(self.level, pos)
    }

    fn block_entity_data(&self, pos: [i32; 3]) -> Option<Compound> {
        self.level.block_entity_data(pos)
    }

    fn block_entity_components(&self, pos: [i32; 3]) -> Option<Vec<(u16, calcite_items::Value)>> {
        self.level.block_entity_components(pos)
    }

    fn team(&self, holder: &str) -> Option<String> {
        self.level.team(holder)
    }
}

impl Level {
    pub fn explore_map(&mut self, request: &ExplorationRequest) -> Option<FoundMap> {
        let structures: Vec<usize> = request.destination.iter().copied().map(usize::from).collect();
        let origin = request.origin.map(|axis| axis.floor() as i32);
        if request.skip_existing_chunks {
            self.claim_structure_at(origin, &structures);
        }
        let (target, _) = self.find_nearest_map_structure(&structures, origin, request.search_radius, request.skip_existing_chunks)?;
        let noise = self.generator.worldgen()?;
        let noise = Arc::clone(noise);
        let mut map = MapData::create_fresh(f64::from(target[0]), f64::from(target[2]), request.zoom as i8, true, true, &self.name);
        let watery: Vec<bool> = preview_samples(&map).map(|[x, z]| is_watery(self.map_biome(&noise, [x, self.sea_level, z]))).collect();
        render_biome_preview(&mut map, &watery);
        let map_id = self.maps.lock().create(map);
        Some(FoundMap { map_id, target })
    }

    fn map_biome(&mut self, noise: &Worldgen, pos: [i32; 3]) -> u32 {
        let chunk = (pos[0] >> 4, pos[2] >> 4);
        if self.chunk_map.level(chunk) <= RULES.level_of(ChunkStatus::Biomes)
            && self.wait_for_status(chunk, ChunkStatus::Biomes)
            && let Some(biome) = self.stored_biome(chunk, pos)
        {
            return biome;
        }
        noise.uncached_biome(self.worldgen_level(), pos)
    }

    pub(in crate::world) fn stored_biome(&self, pos: ChunkPos, block: [i32; 3]) -> Option<u32> {
        if let Some(chunk) = self.loaded_chunk(pos.0, pos.1) {
            return Some(chunk.biome(block));
        }
        if let Some(draft) = self.drafts.get(&pos).filter(|draft| draft.proto.status >= ChunkStatus::Biomes) {
            return Some(u32::from(draft.raw.biome(block[0], block[1], block[2])));
        }
        self.protos.get(&pos).filter(|proto| proto.status >= ChunkStatus::Biomes).map(|proto| proto.chunk.biome(block))
    }
}

fn is_watery(biome: u32) -> bool {
    tags().get(BIOMES, WATER_ON_MAP_OUTLINES).is_some_and(|members| members.contains(&biome))
}
