use calcite_math::JavaFloat;
use std::sync::LazyLock;

use calcite_data::Block;
use calcite_random::{LegacyRandom, unique_seed};
use calcite_worldgen::template::geometry::{Mirror, Rotation};

use super::Level;

use super::block_entities::{Data, MIRRORS, ROTATIONS, StructureBlock};
use super::blocks::{Pos, UPDATE_CLIENTS, named};
use super::interaction::{Effect, with};
use super::templates::{TemplateCapture, TemplateEffect, TemplatePlacement};

const SAVE: &str = "SAVE";
const LOAD: &str = "LOAD";
const CORNER: &str = "CORNER";
const MODE: &str = "mode";
const STRICT_FLAGS: u32 = 816;
const CORNER_REACH: i32 = 80;

static STRUCTURE_BLOCK: LazyLock<Block> = LazyLock::new(|| named("minecraft:structure_block"));
static STRUCTURE_VOID: LazyLock<Block> = LazyLock::new(|| named("minecraft:structure_void"));

pub struct Filled {
    pub id: String,
    pub bounds: Option<(Pos, Pos)>,
    pub include_entities: bool,
}

pub fn structure_void() -> Block {
    *STRUCTURE_VOID
}

pub fn template_random(seed: i64) -> LegacyRandom {
    LegacyRandom::new(if seed == 0 { unique_seed() } else { seed })
}

fn rotation(name: &str) -> Rotation {
    ROTATIONS.iter().position(|known| *known == name).map_or(Rotation::None, |index| Rotation::ALL[index])
}

fn mirror(name: &str) -> Mirror {
    match MIRRORS.iter().position(|known| *known == name) {
        Some(1) => Mirror::LeftRight,
        Some(2) => Mirror::FrontBack,
        _ => Mirror::None,
    }
}

pub fn placement_of(structure: &StructureBlock) -> TemplatePlacement {
    TemplatePlacement {
        mirror: mirror(structure.mirror),
        rotation: rotation(structure.rotation),
        pivot: [0; 3],
        ignore_entities: structure.ignore_entities,
        known_shape: structure.strict,
        integrity: (structure.integrity < 1.0).then(|| (structure.integrity.java_clamp(0.0, 1.0), template_random(structure.seed))),
        flags: UPDATE_CLIENTS | if structure.strict { STRICT_FLAGS } else { 0 },
    }
}

fn origin(pos: Pos, structure: &StructureBlock) -> Pos {
    [0, 1, 2].map(|axis| pos[axis] + structure.offset[axis])
}

impl Level {
    pub fn structure_block(&self, pos: Pos) -> Option<&StructureBlock> {
        match &self.block_entity(pos)?.data {
            Data::StructureBlock(structure) => Some(structure),
            _ => None,
        }
    }

    pub fn structure_block_mut(&mut self, pos: Pos) -> Option<&mut StructureBlock> {
        match &mut self.block_entity_mut(pos)?.data {
            Data::StructureBlock(structure) => Some(structure),
            _ => None,
        }
    }

    pub(in crate::world) fn structure_block_placed(&mut self, pos: Pos, author: &str) {
        if let Some(structure) = self.structure_block_mut(pos) {
            structure.author = author.to_owned();
        }
    }

    pub(in crate::world) fn structure_block_neighbor_changed(&mut self, pos: Pos) {
        let signal = self.has_neighbor_signal(pos);
        let Some(structure) = self.structure_block_mut(pos) else {
            return;
        };
        if signal && !structure.powered {
            structure.powered = true;
            self.trigger_structure_block(pos);
        } else if !signal && structure.powered {
            structure.powered = false;
        }
    }

    fn trigger_structure_block(&mut self, pos: Pos) {
        let Some(structure) = self.structure_block(pos) else {
            return;
        };
        match structure.mode {
            SAVE => {
                if let Some(filled) = self.fill_structure_template(pos)
                    && let (true, Some((min, max))) = (filled.include_entities, filled.bounds)
                {
                    self.queue_effect(Effect::Template(Box::new(TemplateEffect::Capture { id: filled.id, min, max })));
                }
            }
            LOAD => {
                let tags = self.place_structure_block(pos);
                if !tags.is_empty() {
                    self.queue_effect(Effect::Template(Box::new(TemplateEffect::Spawn(tags))));
                }
            }
            CORNER => {
                if let Some(name) = structure.name.clone() {
                    self.templates.lock().remove(&name);
                }
            }
            _ => {}
        }
    }

    pub(in crate::world) fn structure_block_loaded(&mut self, pos: Pos) {
        if let Some(mode) = self.structure_block(pos).map(|structure| structure.mode) {
            self.set_structure_mode(pos, mode);
        }
    }

    pub fn set_structure_mode(&mut self, pos: Pos, mode: &'static str) {
        if let Some(structure) = self.structure_block_mut(pos) {
            structure.mode = mode;
        }
        let state = self.block(pos);
        if state.block() == *STRUCTURE_BLOCK {
            self.set_block(pos, with(state, MODE, &mode.to_ascii_lowercase()), UPDATE_CLIENTS);
        }
    }

    pub fn fill_structure_template(&mut self, pos: Pos) -> Option<Filled> {
        let structure = self.structure_block(pos)?;
        let id = structure.name.clone()?;
        let (position, size, include_entities, author) = (origin(pos, structure), structure.size, !structure.ignore_entities, structure.author.clone());
        let capture = TemplateCapture { id: &id, position, size, author: &author, ignored: &[*STRUCTURE_VOID] };
        let bounds = self.fill_template(&capture);
        Some(Filled { id, bounds, include_entities })
    }

    pub fn load_structure_info(&mut self, pos: Pos) -> bool {
        let Some(id) = self.structure_block(pos).and_then(|structure| structure.name.clone()) else {
            return false;
        };
        let info = self.templates.lock().get(&id).map(|template| (template.author.clone(), template.size));
        let Some((author, size)) = info else {
            return false;
        };
        if let Some(structure) = self.structure_block_mut(pos) {
            structure.author = author;
            structure.size = size;
        }
        self.block_entity_changed(pos);
        true
    }

    pub fn structure_placement(&mut self, pos: Pos) -> Option<(String, Pos, TemplatePlacement, LegacyRandom)> {
        if !self.load_structure_info(pos) {
            return None;
        }
        let structure = self.structure_block(pos)?;
        let (id, position, placement, seed) = (structure.name.clone()?, origin(pos, structure), placement_of(structure), structure.seed);
        self.templates.lock().get(&id)?;
        Some((id, position, placement, template_random(seed)))
    }

    fn place_structure_block(&mut self, pos: Pos) -> Vec<calcite_nbt::Compound> {
        let Some((id, position, mut placement, mut random)) = self.structure_placement(pos) else {
            return Vec::new();
        };
        self.place_template(&id, position, &mut placement, &mut random).unwrap_or_default()
    }

    pub fn detect_structure_size(&mut self, pos: Pos) -> bool {
        let Some(structure) = self.structure_block(pos).filter(|structure| structure.mode == SAVE) else {
            return false;
        };
        let name = structure.name.clone();
        let Some((min, max)) = self.corner_bounds(pos, name.as_deref()) else {
            return false;
        };
        let delta = [0, 1, 2].map(|axis| max[axis] - min[axis]);
        if delta.iter().any(|&extent| extent <= 1) {
            return false;
        }
        if let Some(structure) = self.structure_block_mut(pos) {
            structure.offset = [0, 1, 2].map(|axis| min[axis] - pos[axis] + 1);
            structure.size = delta.map(|extent| extent - 1);
        }
        self.block_entity_changed(pos);
        self.send_block_updated(pos);
        true
    }

    fn corner_bounds(&self, pos: Pos, name: Option<&str>) -> Option<(Pos, Pos)> {
        let mut found: Option<(Pos, Pos)> = None;
        let mut count = 0;
        let (low, high) = ([pos[0] - CORNER_REACH, pos[2] - CORNER_REACH], [pos[0] + CORNER_REACH, pos[2] + CORNER_REACH]);
        for chunk_z in low[1] >> 4..=high[1] >> 4 {
            for chunk_x in low[0] >> 4..=high[0] >> 4 {
                for entity in self.chunk_block_entities((chunk_x, chunk_z)) {
                    let at = entity.pos;
                    let inside = (low[0]..=high[0]).contains(&at[0]) && (low[1]..=high[1]).contains(&at[2]) && self.is_inside_build_height(at[1]);
                    let corner = matches!(&entity.data, Data::StructureBlock(corner) if corner.mode == CORNER && corner.name.as_deref() == name);
                    if !inside || !corner || self.block(at).block() != *STRUCTURE_BLOCK {
                        continue;
                    }
                    count += 1;
                    found = Some(encapsulate(found, at));
                }
            }
        }
        match (count, found) {
            (1, Some(bounds)) => Some(encapsulate(Some(bounds), pos)),
            (_, found) => found,
        }
    }
}

fn encapsulate(bounds: Option<(Pos, Pos)>, at: Pos) -> (Pos, Pos) {
    match bounds {
        None => (at, at),
        Some((min, max)) => ([0, 1, 2].map(|axis| min[axis].min(at[axis])), [0, 1, 2].map(|axis| max[axis].max(at[axis]))),
    }
}
