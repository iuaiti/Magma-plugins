use calcite_random::{LegacyRandom, RandomSource};
use calcite_worldgen::{LastResult, SamplerContext};

use crate::context::{Context, Dimension, Logged, set_mask};
use crate::definition::{SelectionDef, TerrainAdjustment, structure_sets, structures};
use crate::geometry::BoundingBox;
use crate::live::PerTagGeneration;
use crate::piece::{Piece, bounding_box};
use crate::placement::is_structure_chunk;
use crate::random::set_large_feature_seed;
use crate::state::StructureState;
use crate::structures::find_generation_point;

const TERRAIN_ADAPTATION_MARGIN: i32 = 12;

pub struct StructureStart {
    pub structure: usize,
    pub chunk: [i32; 2],
    pub references: i32,
    pub pieces: Vec<Piece>,
    bb: BoundingBox,
}

impl StructureStart {
    pub fn new(structure: usize, chunk: [i32; 2], references: i32, pieces: Vec<Piece>) -> StructureStart {
        let bb = bounding_box(&pieces);
        let bb = if structures()[structure].terrain_adaptation == TerrainAdjustment::None {
            bb
        } else {
            bb.inflated_by(TERRAIN_ADAPTATION_MARGIN)
        };
        StructureStart { structure, chunk, references, pieces, bb }
    }

    pub fn is_valid(&self) -> bool {
        !self.pieces.is_empty()
    }

    pub fn bounding_box(&self) -> BoundingBox {
        self.bb
    }
}

pub type PieceGenerator<'g> = Box<dyn FnOnce(&mut Context) -> Vec<Piece> + 'g>;

pub struct Stub<'g> {
    pub position: [i32; 3],
    pub generator: PieceGenerator<'g>,
}

impl<'g> Stub<'g> {
    pub fn new(position: [i32; 3], generator: impl FnOnce(&mut Context) -> Vec<Piece> + 'g) -> Stub<'g> {
        Stub { position, generator: Box::new(generator) }
    }

    pub fn built(position: [i32; 3], pieces: Vec<Piece>) -> Stub<'g> {
        Stub::new(position, move |_| pieces)
    }
}

fn structure_biomes() -> std::sync::Arc<Vec<calcite_worldgen::biome_manager::BiomeMask>> {
    static MASKS: PerTagGeneration<Vec<calcite_worldgen::biome_manager::BiomeMask>> = PerTagGeneration::new();
    MASKS.get(|| structures().iter().map(|def| set_mask(&def.biomes)).collect())
}

pub fn create_structures(dimension: &Dimension, state: &StructureState, chunk: [i32; 2], last: &mut LastResult) -> Vec<StructureStart> {
    create_structures_logged(dimension, state, chunk, &[], last, &mut Vec::new())
}

pub fn create_structures_logged(
    dimension: &Dimension,
    state: &StructureState,
    chunk: [i32; 2],
    existing: &[usize],
    last: &mut LastResult,
    logs: &mut Vec<Logged>,
) -> Vec<StructureStart> {
    let mut climate = SamplerContext::cached();
    let mut starts = Vec::new();
    for &set in state.possible_sets() {
        let entries = structure_sets()[set].entries;
        if entries.iter().any(|entry| existing.contains(&usize::from(entry.structure))) {
            continue;
        }
        if !is_structure_chunk(state, set, chunk[0], chunk[1]) {
            continue;
        }
        let mut generate = |entry: &SelectionDef| {
            let structure = usize::from(entry.structure);
            let masks = structure_biomes();
            let mut ctx = Context::new(dimension, state.seed(), chunk, &mut climate, last, &masks[structure]);
            let start = generate_in(structure, &mut ctx);
            logs.append(&mut ctx.logs);
            start
        };
        if let [entry] = entries {
            starts.extend(generate(entry));
            continue;
        }
        let mut options: Vec<&SelectionDef> = entries.iter().collect();
        let mut random = LegacyRandom::new(0);
        set_large_feature_seed(&mut random, state.seed(), chunk);
        let mut total: i32 = options.iter().map(|option| option.weight).sum();
        while !options.is_empty() {
            let mut choice = random.next_int_bounded(total);
            let mut index = 0;
            for option in &options {
                choice -= option.weight;
                if choice < 0 {
                    break;
                }
                index += 1;
            }
            let selected = options[index];
            if let Some(start) = generate(selected) {
                starts.push(start);
                break;
            }
            options.remove(index);
            total -= selected.weight;
        }
    }
    starts
}

pub(crate) fn try_generate(
    structure: usize,
    dimension: &Dimension,
    seed: i64,
    chunk: [i32; 2],
    climate: &mut SamplerContext<'static>,
    last: &mut LastResult,
    valid_biomes: &calcite_worldgen::biome_manager::BiomeMask,
    logs: &mut Vec<Logged>,
) -> Option<StructureStart> {
    let mut ctx = Context::new(dimension, seed, chunk, climate, last, valid_biomes);
    let start = generate_in(structure, &mut ctx);
    logs.append(&mut ctx.logs);
    start
}

fn generate_in(structure: usize, ctx: &mut Context) -> Option<StructureStart> {
    let stub = find_generation_point(&structures()[structure], ctx)?;
    if !ctx.is_valid_biome(stub.position) {
        return None;
    }
    let pieces = (stub.generator)(ctx);
    if pieces.is_empty() {
        return None;
    }
    Some(StructureStart::new(structure, ctx.chunk, 0, pieces))
}

pub fn can_create(dimension: &Dimension, seed: i64, chunk: [i32; 2], structure: usize, last: &mut LastResult, logs: &mut Vec<Logged>) -> bool {
    let mut climate = SamplerContext::cached();
    let masks = structure_biomes();
    let mut ctx = Context::new(dimension, seed, chunk, &mut climate, last, &masks[structure]);
    let creatable = find_generation_point(&structures()[structure], &mut ctx).is_some_and(|stub| ctx.is_valid_biome(stub.position));
    logs.append(&mut ctx.logs);
    creatable
}
