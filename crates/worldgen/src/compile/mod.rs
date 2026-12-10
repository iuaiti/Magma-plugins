mod facts;
mod ir;
mod lower;
mod lower_ops;
mod rewrite;

use std::collections::HashMap;

use crate::definition::DefId;
use crate::interval::Interval;
use crate::providers::Generation;
use crate::sampler::{NodeId, Program};
use crate::seeding::Seeding;

use ir::{Arena, IrId};

const ALL_AXES: u8 = 7;

struct Prepared {
    input: IrId,
    range: Interval,
    axes: u8,
}

pub struct Compiler<'s> {
    seeding: &'s Seeding,
    anchors: Generation,
    arena: Arena,
    prepared: Vec<Prepared>,
    cache_keys: HashMap<DefId, u32>,
    inlined: HashMap<DefId, IrId>,
    sliced: HashMap<(IrId, u8), IrId>,
    lowered: HashMap<IrId, NodeId>,
    noises: HashMap<u16, u32>,
    program: Program,
}

#[derive(Clone, Copy, Debug)]
pub struct Function {
    pub node: NodeId,
    pub range: Interval,
}

impl<'s> Compiler<'s> {
    pub fn new(seeding: &'s Seeding, anchors: Generation) -> Compiler<'s> {
        Compiler {
            seeding,
            anchors,
            arena: Arena::default(),
            prepared: Vec::new(),
            cache_keys: HashMap::new(),
            inlined: HashMap::new(),
            sliced: HashMap::new(),
            lowered: HashMap::new(),
            noises: HashMap::new(),
            program: Program::default(),
        }
    }

    pub fn compile(&mut self, def: DefId) -> Function {
        let optimized = self.optimize(def);
        Function {
            node: self.lower(optimized),
            range: self.arena.range(optimized),
        }
    }

    pub fn finish(self) -> Program {
        self.program
    }

    fn optimize(&mut self, def: DefId) -> IrId {
        let inlined = self.inline(def);
        self.slice(inlined, ALL_AXES)
    }
}
