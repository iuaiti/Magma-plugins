use calcite_data::{Block, BlockState};
use calcite_nbt::{Compound, Tag};
use calcite_worldgen::blending::OldArea;
use calcite_worldgen::block_entity::BlockEntity;
use calcite_worldgen::ticks::{Tick, Ticks};
use calcite_worldgen::chunk::{Section as RawSection, SectionPalette};
use calcite_worldgen::{ChunkBiomes, ChunkStatus as RawStatus, HeightmapKind, ProtoChunk};
use calcite_world::{Chunk, Container, ContainerKind, HeightPacking, Palette, biome_registry, ceil_log2};

use super::{Heightmap, PENDING, Proto, SavedRetrogen};
use crate::world::block_entities::{Spawner, occupant};
use crate::world::chunk_map::ChunkStatus;

const QUARTS: usize = 4;
const BLOCK_ENTITY_TYPES: &str = "minecraft:block_entity_type";
const FLUIDS: &str = "minecraft:fluid";

pub struct Draft {
    pub proto: Proto,
    pub raw: ProtoChunk,
}

impl Draft {
    pub fn new(proto: Proto) -> Draft {
        let chunk = &proto.chunk;
        let height = chunk.sections.len() as i32 * 16;
        let mut raw = ProtoChunk::new(chunk.x, chunk.z, chunk.min_y, height);
        for (index, section) in chunk.sections.iter().enumerate() {
            let blocks = &section.blocks;
            match &blocks.palette {
                Palette::Single(value) => raw.load_section_blocks(index, vec![block_state(*value)], 0, |_| 0),
                Palette::Indirect(entries) => {
                    raw.load_section_blocks(index, entries.iter().map(|&id| block_state(id)).collect(), blocks.bits, |slot| blocks.id_at(slot))
                }
                Palette::Global => raw.load_section_blocks(index, Vec::new(), blocks.bits, |slot| blocks.get(slot)),
            }
            for slot in 0..64 {
                let [x, y, z] = unpack_quart(slot);
                raw.set_biome(index, x, y, z, section.biomes.get(slot) as u16);
            }
        }
        for kind in Heightmap::ALL {
            if proto.present.contains(&kind) {
                let heights = unpack_heights(proto.chunk.height_packing(), proto.heightmap(kind));
                for (column, height) in heights.into_iter().enumerate() {
                    let (x, z) = ((column % 16) as i32, (column / 16) as i32);
                    raw.set_height(raw_kind(kind), x, z, chunk.min_y + height as i32);
                }
            }
        }
        if let Some(Tag::List(sections)) = &proto.post_processing {
            for (index, offsets) in sections.iter().enumerate() {
                let Tag::List(offsets) = offsets else {
                    continue;
                };
                for offset in offsets.iter().filter_map(Tag::int_value) {
                    let section_y = chunk.min_y + index as i32 * 16;
                    raw.mark_for_post_processing(offset & 15, section_y + (offset >> 4 & 15), offset >> 8 & 15);
                }
            }
        }
        for entity in &chunk.block_entities {
            if let Some((position, entity)) = loaded_block_entity(entity) {
                raw.set_block_entity(position, entity);
            }
        }
        load_ticks(raw.block_ticks_mut(), &chunk.kept.block_ticks, |name| Block::from_name(name).map(|block| block.id()));
        load_ticks(raw.fluid_ticks_mut(), &chunk.kept.fluid_ticks, |name| {
            calcite_data::registry(FLUIDS).and_then(|fluids| fluids.id_of(name)).and_then(|id| u16::try_from(id).ok())
        });
        raw.set_status(raw_status(proto.status));
        raw.set_retrogen(proto.retrogen.as_ref().map(SavedRetrogen::raw));
        raw.set_old_area(proto.blending().as_ref().map(OldArea::of));
        Draft { proto, raw }
    }

    pub fn biome_copy(&self) -> ChunkBiomes {
        self.raw.biomes()
    }

    pub fn biomes_only(chunk: &Chunk) -> ChunkBiomes {
        let mut biomes = ChunkBiomes::new(chunk.x, chunk.z, chunk.min_y, chunk.sections.len() as i32 * 16);
        for (index, section) in chunk.sections.iter().enumerate() {
            for slot in 0..64 {
                let [x, y, z] = unpack_quart(slot);
                biomes.set(index, x, y, z, section.biomes.get(slot) as u16);
            }
        }
        biomes
    }

    pub fn into_proto(self) -> Proto {
        let Draft { mut proto, raw } = self;
        let biome_bits = ceil_log2(biome_registry().len());
        let block_bits = ceil_log2(BlockState::count());
        for (index, section) in proto.chunk.sections.iter_mut().enumerate() {
            let source = raw.section(index);
            section.replace_blocks(match source.palette() {
                SectionPalette::Air => Container::single(u32::from(BlockState::AIR.id())),
                SectionPalette::Narrow { palette, bits: 0, .. } => Container::single(u32::from(palette[0].id())),
                SectionPalette::Narrow { palette, ids, bits } => Container::from_ids(
                    ContainerKind::Blocks,
                    Palette::Indirect(palette.iter().map(|state| u32::from(state.id())).collect()),
                    bits,
                    |slot| u32::from(ids[slot]),
                ),
                SectionPalette::Wide(states) => {
                    Container::from_ids(ContainerKind::Blocks, Palette::Global, block_bits, |slot| u32::from(states[slot].id()))
                }
            });
            if biomes_changed(&section.biomes, source) {
                section.biomes = Container::single(first_palette_value(&section.biomes));
                for x in 0..QUARTS {
                    for y in 0..QUARTS {
                        for z in 0..QUARTS {
                            let biome = source.biome(x as i32, y as i32, z as i32);
                            let slot = (y * QUARTS + z) * QUARTS + x;
                            section.biomes.get_and_set(ContainerKind::Biomes, biome_bits, slot, u32::from(biome));
                        }
                    }
                }
            }
        }
        if proto.status >= ChunkStatus::Terrain {
            for kind in Heightmap::ALL {
                let heights: Vec<u16> = (0..256)
                    .map(|column| (raw.first_available(raw_kind(kind), column % 16, column / 16) - raw.min_y()) as u16)
                    .collect();
                *proto.heightmap_mut(kind) = pack_heights(proto.chunk.height_packing(), &heights);
                if !proto.present.contains(&kind) {
                    proto.present.push(kind);
                }
            }
        }
        let post_processing = (0..raw.section_count())
            .map(|index| Tag::List(raw.post_processing(index).iter().map(|&offset| Tag::Short(offset as i16)).collect()))
            .collect();
        proto.post_processing = Some(Tag::List(post_processing));
        let previous: Vec<Option<[i32; 3]>> = proto.chunk.block_entities.iter().map(saved_position).collect();
        let mut entities: Vec<([i32; 3], Compound)> = raw.block_entities().iter().map(|(&position, entity)| (position, block_entity(position, entity))).collect();
        entities.sort_by_key(|(position, _)| previous.iter().position(|old| *old == Some(*position)).unwrap_or(usize::MAX));
        proto.chunk.block_entities = entities.into_iter().map(|(_, tag)| tag).collect();
        proto.chunk.kept.block_ticks = Some(ticks(raw.block_ticks(), |kind| Block::from_id(kind).map(|block| block.name())));
        proto.chunk.kept.fluid_ticks = Some(ticks(raw.fluid_ticks(), |kind| {
            calcite_data::registry(FLUIDS).and_then(|fluids| fluids.name_of(usize::from(kind)))
        }));
        proto
    }
}

fn biomes_changed(biomes: &Container, source: &RawSection) -> bool {
    (0..64).any(|slot| {
        let [x, y, z] = unpack_quart(slot);
        biomes.get(slot) != u32::from(source.biome(x, y, z))
    })
}

fn first_palette_value(biomes: &Container) -> u32 {
    match &biomes.palette {
        Palette::Single(value) => *value,
        Palette::Indirect(entries) => entries[0],
        Palette::Global => 0,
    }
}

fn raw_status(status: ChunkStatus) -> RawStatus {
    match status {
        ChunkStatus::Empty | ChunkStatus::StructureStarts | ChunkStatus::StructureReferences => RawStatus::Empty,
        ChunkStatus::Biomes => RawStatus::Biomes,
        ChunkStatus::Terrain => RawStatus::Terrain,
        _ => RawStatus::Features,
    }
}

fn raw_kind(kind: Heightmap) -> HeightmapKind {
    match kind {
        Heightmap::WorldSurfaceWg => HeightmapKind::WorldSurfaceWg,
        Heightmap::WorldSurface => HeightmapKind::WorldSurface,
        Heightmap::OceanFloorWg => HeightmapKind::OceanFloorWg,
        Heightmap::OceanFloor => HeightmapKind::OceanFloor,
        Heightmap::MotionBlocking => HeightmapKind::MotionBlocking,
        Heightmap::MotionBlockingNoLeaves => HeightmapKind::MotionBlockingNoLeaves,
    }
}

fn block_state(id: u32) -> BlockState {
    u16::try_from(id).ok().and_then(BlockState::from_id).unwrap_or(BlockState::AIR)
}

fn unpack_quart(slot: usize) -> [i32; 3] {
    [(slot & 3) as i32, (slot >> 4 & 3) as i32, (slot >> 2 & 3) as i32]
}

fn unpack_heights(packing: HeightPacking, longs: &[u64]) -> Vec<u16> {
    (0..256).map(|column| packing.get(longs, column) as u16).collect()
}

fn pack_heights(packing: HeightPacking, heights: &[u16]) -> Vec<u64> {
    let mut longs = vec![0u64; packing.longs()];
    for (column, &height) in heights.iter().enumerate() {
        packing.set(&mut longs, column, u64::from(height));
    }
    longs
}

fn block_entity([x, y, z]: [i32; 3], entity: &BlockEntity) -> Compound {
    let type_name = |kind: u16| {
        calcite_data::registry(BLOCK_ENTITY_TYPES)
            .and_then(|types| types.name_of(usize::from(kind)))
            .unwrap_or(PENDING)
    };
    let mut tag = Compound::new();
    let id = match entity {
        BlockEntity::Pending => PENDING,
        BlockEntity::Container { kind, .. } | BlockEntity::Other(kind) | BlockEntity::Loaded { kind, .. } => type_name(*kind),
        BlockEntity::Spawner { .. } => "minecraft:mob_spawner",
        BlockEntity::Beehive { .. } => "minecraft:beehive",
        BlockEntity::Gateway { .. } => "minecraft:end_gateway",
    };
    tag.insert("id".to_owned(), Tag::String(id.to_owned()));
    tag.insert("x".to_owned(), Tag::Int(x));
    tag.insert("y".to_owned(), Tag::Int(y));
    tag.insert("z".to_owned(), Tag::Int(z));
    match entity {
        BlockEntity::Container { loot_table: Some((table, seed)), .. } => {
            tag.insert("LootTable".to_owned(), Tag::String((*table).to_owned()));
            tag.insert("LootTableSeed".to_owned(), Tag::Long(*seed));
        }
        BlockEntity::Gateway { exit, exact } => {
            tag.insert("Age".to_owned(), Tag::Long(0));
            if let Some(exit) = exit {
                tag.insert("exit_portal".to_owned(), Tag::IntArray(exit.to_vec()));
            }
            if *exact {
                tag.insert("ExactTeleport".to_owned(), Tag::Byte(1));
            }
        }
        BlockEntity::Beehive { bees } => {
            tag.insert("bees".to_owned(), Tag::List(bees.iter().map(|&ticks| occupant(ticks)).collect()));
        }
        BlockEntity::Spawner { entity } => Spawner::generated(*entity).save(&mut tag),
        BlockEntity::Loaded { data, .. } => {
            for (key, value) in data.iter() {
                if !matches!(key, "id" | "x" | "y" | "z") {
                    tag.insert(key.to_owned(), value.clone());
                }
            }
        }
        _ => {}
    }
    tag.into_java_order()
}

fn saved_position(tag: &Compound) -> Option<[i32; 3]> {
    Some([tag.int("x")?, tag.int("y")?, tag.int("z")?])
}

fn loaded_block_entity(tag: &Compound) -> Option<([i32; 3], BlockEntity)> {
    let position = saved_position(tag)?;
    let id = tag.string("id")?;
    if id == PENDING {
        return Some((position, BlockEntity::Pending));
    }
    let kind = calcite_data::registry(BLOCK_ENTITY_TYPES)?.id_of(id)?;
    Some((position, BlockEntity::Loaded { kind: u16::try_from(kind).ok()?, data: Box::new(tag.clone()) }))
}

fn load_ticks(into: &mut Ticks, saved: &Option<Tag>, kind: impl Fn(&str) -> Option<u16>) {
    let Some(Tag::List(saved)) = saved else {
        return;
    };
    for tick in saved {
        let Tag::Compound(tick) = tick else {
            continue;
        };
        let (Some(name), Some(x), Some(y), Some(z)) = (tick.string("i"), tick.int("x"), tick.int("y"), tick.int("z")) else {
            continue;
        };
        if let Some(kind) = kind(name) {
            into.schedule(Tick { kind, position: [x, y, z], priority: tick.int("p").unwrap_or(0), delay: tick.int("t").unwrap_or(0) });
        }
    }
}

fn ticks(ticks: &Ticks, name: impl Fn(u16) -> Option<&'static str>) -> Tag {
    let saved = ticks
        .list()
        .iter()
        .filter_map(|tick| {
            let mut tag = Compound::new();
            let [x, y, z] = tick.position;
            tag.insert("i".to_owned(), Tag::String(name(tick.kind)?.to_owned()));
            tag.insert("x".to_owned(), Tag::Int(x));
            tag.insert("y".to_owned(), Tag::Int(y));
            tag.insert("z".to_owned(), Tag::Int(z));
            tag.insert("t".to_owned(), Tag::Int(tick.delay));
            tag.insert("p".to_owned(), Tag::Int(tick.priority));
            Some(Tag::Compound(tag.into_java_order()))
        })
        .collect();
    Tag::List(saved)
}
