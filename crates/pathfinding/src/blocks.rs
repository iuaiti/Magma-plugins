use std::collections::HashSet;
use std::sync::{Arc, RwLock};

use calcite_data::{Block, BlockState, TagSet};
use calcite_physics::{BlockGetter, block_collision_shape, state_collision_shape};

use crate::path_type::PathType;
use crate::tuning::tuning;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/generated.rs"));
}

const BLOCK_REGISTRY: &str = "minecraft:block";
const FLUID_REGISTRY: &str = "minecraft:fluid";

const FACT_LAND: u16 = 1;
const FACT_WATER: u16 = 2;
const FACT_AIR: u16 = 4;
const FACT_SOLID: u16 = 8;
const FACT_DOOR: u16 = 16;
const FACT_HAND_DOOR: u16 = 32;
const FACT_OPEN: u16 = 64;
const FACT_FENCE_GATE: u16 = 512;
const FACT_LIT: u16 = 1024;
const FACT_FLUID_SHIFT: u16 = 11;

const PATHFIND_LAND: u16 = 1;
const PATHFIND_WATER: u16 = 2;
const PATHFIND_AIR: u16 = 4;
const SOLID: u16 = 8;
const AIR: u16 = 16;
const FLUID: u16 = 32;
const WATER: u16 = 64;
const LAVA: u16 = 128;
const FLOATABLE: u16 = 256;
const WATER_BLOCK: u16 = 512;
const CAULDRON: u16 = 1024;
const LAVA_BLOCK: u16 = 2048;
const FROG_JUMP_TO: u16 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathComputationType {
    Land,
    Water,
    Air,
}

pub struct BlockPathTypes {
    path_types: Vec<PathType>,
    flags: Vec<u16>,
    tops: Vec<Option<f64>>,
}

impl BlockPathTypes {
    pub fn new(tags: &TagSet) -> BlockPathTypes {
        let facts = &generated::STATE_FACTS;
        assert_eq!(facts.len(), BlockState::count(), "the pathfinding extractor and calcite-data disagree on the block states");
        let names = &tuning().blocks;
        let fluids = &tuning().fluids;
        let groups = Groups {
            tagged: tuning().tagged.iter().map(|(path_type, tag)| (*path_type, group(tags, std::slice::from_ref(tag), &[]))).collect(),
            burning: group(tags, &names.burning_tags, &names.burning_blocks),
            campfire: group(tags, &names.campfire_tags, &[]),
            fence: group(tags, &names.fence_tags, &[]),
            cauldron: group(tags, &names.cauldron_tags, &[]),
            water_block: group(tags, &[], std::slice::from_ref(&names.water)),
            lava_block: group(tags, &[], std::slice::from_ref(&names.lava)),
            frog_jump_to: group(tags, &names.frog_prefer_jump_to_tags, &[]),
            water: fluid_tag(tags, &fluids.water),
            lava: fluid_tag(tags, &fluids.lava),
            floatable: fluid_tag(tags, &fluids.floatable),
        };
        let mut types = BlockPathTypes {
            path_types: Vec::with_capacity(facts.len()),
            flags: Vec::with_capacity(facts.len()),
            tops: Vec::with_capacity(facts.len()),
        };
        let mut tagged = generated::FLUID_TAG_RULES.iter().peekable();
        for (id, &fact) in facts.iter().enumerate() {
            let state = BlockState::from_id(id as u16).expect("the extractor lists every state");
            let mut fact = fact;
            while let Some(&&(_, computation, tag, fluid)) = tagged.peek().filter(|rule| rule.0 as usize == id) {
                tagged.next();
                let members = if tag == 0 { &groups.water } else { &groups.lava };
                if members.contains(&u32::from(fluid)) {
                    fact ^= 1 << computation;
                }
            }
            let flags = groups.flags(state, fact);
            types.path_types.push(groups.path_type(state, fact, flags));
            types.flags.push(flags);
            types.tops.push(collision_top(state));
        }
        types
    }

    pub fn current() -> Arc<BlockPathTypes> {
        static CURRENT: RwLock<Option<(Arc<TagSet>, Arc<BlockPathTypes>)>> = RwLock::new(None);
        let tags = calcite_data::tags();
        if let Some((built_from, types)) = CURRENT.read().expect("the path type lock is never poisoned").as_ref()
            && Arc::ptr_eq(built_from, &tags)
        {
            return Arc::clone(types);
        }
        let types = Arc::new(BlockPathTypes::new(&tags));
        *CURRENT.write().expect("the path type lock is never poisoned") = Some((tags, Arc::clone(&types)));
        types
    }

    pub fn path_type(&self, state: BlockState) -> PathType {
        self.path_types[usize::from(state.id())]
    }

    pub fn is_pathfindable(&self, state: BlockState, computation: PathComputationType) -> bool {
        let flag = match computation {
            PathComputationType::Land => PATHFIND_LAND,
            PathComputationType::Water => PATHFIND_WATER,
            PathComputationType::Air => PATHFIND_AIR,
        };
        self.flag(state, flag)
    }

    pub fn collision_top(&self, state: BlockState, getter: &impl BlockGetter, pos: [i32; 3]) -> Option<f64> {
        if !state.has_dynamic_shape() {
            return self.tops[usize::from(state.id())];
        }
        let shape = block_collision_shape(state, getter, pos);
        (!shape.is_empty()).then(|| shape.max(1))
    }

    pub fn is_air(&self, state: BlockState) -> bool {
        self.flag(state, AIR)
    }

    pub fn is_solid(&self, state: BlockState) -> bool {
        self.flag(state, SOLID)
    }

    pub fn has_fluid(&self, state: BlockState) -> bool {
        self.flag(state, FLUID)
    }

    pub fn has_water(&self, state: BlockState) -> bool {
        self.flag(state, WATER)
    }

    pub fn has_lava(&self, state: BlockState) -> bool {
        self.flag(state, LAVA)
    }

    pub fn has_floatable_fluid(&self, state: BlockState) -> bool {
        self.flag(state, FLOATABLE)
    }

    pub fn is_water_block(&self, state: BlockState) -> bool {
        self.flag(state, WATER_BLOCK)
    }

    pub fn is_cauldron(&self, state: BlockState) -> bool {
        self.flag(state, CAULDRON)
    }

    pub fn is_lava_block(&self, state: BlockState) -> bool {
        self.flag(state, LAVA_BLOCK)
    }

    pub fn frog_jumps_to(&self, state: BlockState) -> bool {
        self.flag(state, FROG_JUMP_TO)
    }

    fn flag(&self, state: BlockState, flag: u16) -> bool {
        self.flags[usize::from(state.id())] & flag != 0
    }
}

struct Groups {
    tagged: Vec<(PathType, HashSet<u16>)>,
    burning: HashSet<u16>,
    campfire: HashSet<u16>,
    fence: HashSet<u16>,
    cauldron: HashSet<u16>,
    water_block: HashSet<u16>,
    lava_block: HashSet<u16>,
    frog_jump_to: HashSet<u16>,
    water: HashSet<u32>,
    lava: HashSet<u32>,
    floatable: HashSet<u32>,
}

impl Groups {
    fn flags(&self, state: BlockState, fact: u16) -> u16 {
        let block = state.block().id();
        let fluid = u32::from(fact >> FACT_FLUID_SHIFT);
        let mut flags = 0;
        for (condition, flag) in [
            (fact & FACT_LAND != 0, PATHFIND_LAND),
            (fact & FACT_WATER != 0, PATHFIND_WATER),
            (fact & FACT_AIR != 0, PATHFIND_AIR),
            (fact & FACT_SOLID != 0, SOLID),
            (state.is_air(), AIR),
            (fluid != 0, FLUID),
            (self.water.contains(&fluid), WATER),
            (self.lava.contains(&fluid), LAVA),
            (self.floatable.contains(&fluid), FLOATABLE),
            (self.water_block.contains(&block), WATER_BLOCK),
            (self.cauldron.contains(&block), CAULDRON),
            (self.lava_block.contains(&block), LAVA_BLOCK),
            (self.frog_jump_to.contains(&block), FROG_JUMP_TO),
        ] {
            if condition {
                flags |= flag;
            }
        }
        flags
    }

    fn path_type(&self, state: BlockState, fact: u16, flags: u16) -> PathType {
        let block = state.block().id();
        if let Some((path_type, _)) = self.tagged.iter().find(|(_, blocks)| blocks.contains(&block)) {
            return *path_type;
        }
        if flags & LAVA != 0 {
            return PathType::Lava;
        }
        let lit_campfire = fact & FACT_LIT != 0 && self.campfire.contains(&block);
        if self.burning.contains(&block) || lit_campfire {
            return PathType::Fire;
        }
        if fact & FACT_DOOR != 0 {
            return if fact & FACT_OPEN != 0 {
                PathType::DoorOpen
            } else if fact & FACT_HAND_DOOR != 0 {
                PathType::DoorWoodClosed
            } else {
                PathType::DoorIronClosed
            };
        }
        let closed_gate = fact & FACT_FENCE_GATE != 0 && fact & FACT_OPEN == 0;
        if self.fence.contains(&block) || closed_gate {
            return PathType::Fence;
        }
        if fact & FACT_LAND == 0 {
            return PathType::Blocked;
        }
        if flags & WATER != 0 { PathType::Water } else { PathType::Open }
    }
}

fn collision_top(state: BlockState) -> Option<f64> {
    let shape = state_collision_shape(state);
    (!shape.is_empty()).then(|| shape.max(1))
}

fn group(tags: &TagSet, tag_names: &[String], block_names: &[String]) -> HashSet<u16> {
    let mut blocks: HashSet<u16> = tag_names
        .iter()
        .flat_map(|name| tags.get(BLOCK_REGISTRY, name).unwrap_or_default())
        .map(|&id| id as u16)
        .collect();
    for name in block_names {
        blocks.insert(Block::from_name(name).unwrap_or_else(|| panic!("{name} is not a block")).id());
    }
    blocks
}

fn fluid_tag(tags: &TagSet, name: &str) -> HashSet<u32> {
    tags.get(FLUID_REGISTRY, name).unwrap_or_default().iter().copied().collect()
}
