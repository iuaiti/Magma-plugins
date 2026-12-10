use super::walk::{HORIZONTAL, clockwise};
use super::{EvaluatorKind, Search};
use calcite_math::java_max;
use crate::path_type::PathType;
use crate::pos::floor;
use crate::tuning::tuning;
use crate::world::PathWorld;

const DIRECTIONS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const HORIZONTAL_IN_DIRECTIONS: [usize; 4] = [2, 5, 3, 4];

impl<W: PathWorld> Search<'_, W> {
    pub(super) fn swim_start(&mut self) -> u32 {
        let area = self.mob.body.bounding_box;
        self.get_node(floor(area.min[0]), floor(area.min[1] + 0.5), floor(area.min[2]))
    }

    pub(super) fn swim_neighbors(&mut self, out: &mut [u32; 32], current: u32) -> usize {
        let mut count = 0;
        let [x, y, z] = self.node(current).position();
        let mut around = [None; 6];
        for (index, [dx, dy, dz]) in DIRECTIONS.into_iter().enumerate() {
            let node = self.swim_accepted_node(x + dx, y + dy, z + dz);
            around[index] = node;
            if self.is_open(node) {
                out[count] = node.expect("an open node exists");
                count += 1;
            }
        }
        for (index, [step_x, step_z]) in HORIZONTAL.into_iter().enumerate() {
            let second = clockwise(index);
            let side = around[HORIZONTAL_IN_DIRECTIONS[index]];
            let clockwise_side = around[HORIZONTAL_IN_DIRECTIONS[second]];
            if self.has_malus(side) && self.has_malus(clockwise_side) {
                let [second_x, second_z] = HORIZONTAL[second];
                let diagonal = self.swim_accepted_node(x + step_x + second_x, y, z + step_z + second_z);
                if self.is_open(diagonal) {
                    out[count] = diagonal.expect("an open diagonal exists");
                    count += 1;
                }
            }
        }
        count
    }

    pub(super) fn is_open(&self, node: Option<u32>) -> bool {
        node.is_some_and(|id| !self.node(id).closed)
    }

    pub(super) fn has_malus(&self, node: Option<u32>) -> bool {
        node.is_some_and(|id| self.node(id).cost_malus >= 0.0)
    }

    fn swim_accepted_node(&mut self, x: i32, y: i32, z: i32) -> Option<u32> {
        let path_type = self.cached_type(x, y, z);
        let allow_breaching = matches!(self.eval.kind, EvaluatorKind::Swim { allow_breaching: true });
        if !(allow_breaching && path_type == PathType::Breach || path_type == PathType::Water) {
            return None;
        }
        let cost = self.malus(path_type);
        if cost < 0.0 {
            return None;
        }
        let dry = !self.blocks.has_fluid(self.block(x, y, z));
        let id = self.get_node(x, y, z);
        let node = self.node_mut(id);
        node.path_type = path_type;
        node.cost_malus = java_max(node.cost_malus, cost);
        if dry {
            node.cost_malus += tuning().swim.dry_breach_malus;
        }
        Some(id)
    }
}
