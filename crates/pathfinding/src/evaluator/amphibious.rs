use super::{EvaluatorKind, Search};
use crate::path_type::PathType;
use crate::pos::floor;
use crate::tuning::tuning;
use crate::world::PathWorld;

const VERTICAL: [i32; 2] = [0, 0];

impl<W: PathWorld> Search<'_, W> {
    pub(super) fn amphibious_start(&mut self) -> u32 {
        if !self.mob.body.in_water {
            return self.walk_start();
        }
        let area = self.mob.body.bounding_box;
        self.start_node([floor(area.min[0]), floor(area.min[1] + 0.5), floor(area.min[2])])
    }

    pub(super) fn amphibious_neighbors(&mut self, out: &mut [u32; 32], current: u32) -> usize {
        let mut count = self.walk_neighbors(out, current);
        let [x, y, z] = self.node(current).position();
        let (jump_size, current_type) = self.jump_size(x, y, z);
        let height = self.floor_level(x, y, z);
        let up = self.find_accepted_node(x, y + 1, z, (jump_size - 1).max(0), height, VERTICAL, current_type);
        let down = self.find_accepted_node(x, y - 1, z, jump_size, height, VERTICAL, current_type);
        if self.is_vertical_valid(up, current) {
            out[count] = up.expect("a valid vertical neighbor exists");
            count += 1;
        }
        if self.is_vertical_valid(down, current) && current_type != PathType::DropDown {
            out[count] = down.expect("a valid vertical neighbor exists");
            count += 1;
        }
        let shallow = matches!(self.eval.kind, EvaluatorKind::Amphibious { prefers_shallow_swimming: true } | EvaluatorKind::Frog);
        let amphibious = &tuning().amphibious;
        let deep = self.world.sea_level() - amphibious.shallow_depth;
        for &id in &out[..count] {
            let node = &mut self.eval.nodes[id];
            if node.path_type == PathType::Water && shallow && node.y < deep {
                node.cost_malus += amphibious.deep_water_malus;
            }
        }
        count
    }

    fn is_vertical_valid(&self, node: Option<u32>, current: u32) -> bool {
        self.is_neighbor_valid(node, current) && node.is_some_and(|id| self.node(id).path_type == PathType::Water)
    }
}
