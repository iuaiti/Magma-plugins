use calcite_data::Direction;

use crate::feature::blocks::{leaf_distance, with};
use crate::feature::edges::{Bounds, VoxelShape};
use crate::feature::java_set::PosSet;
use crate::feature::level::FeatureLevel;

const MAX_DISTANCE: usize = 7;
const DISTANCES: [&str; MAX_DISTANCE] = ["0", "1", "2", "3", "4", "5", "6"];

pub fn update_leaves<L: FeatureLevel>(
    level: &mut L,
    random: &mut L::Random,
    bounds: &Bounds,
    logs: &PosSet,
    decorations: &PosSet,
    roots: &PosSet,
) -> VoxelShape {
    let mut shape = VoxelShape::new(bounds.size());
    for position in logs.iter().chain(decorations.iter()).chain(roots.iter()) {
        shape.fill(bounds.local(position));
    }
    let mut to_check = logs.to_vec();
    let mut next = Vec::new();
    let mut distance = 0;
    while !to_check.is_empty() || !next.is_empty() {
        if to_check.is_empty() {
            to_check.append(&mut next);
            distance += 1;
        }
        let position = to_check.pop().expect("the list isn't empty");
        let neighbor_distance = distance + 1;
        for direction in Direction::ALL {
            let neighbor = direction.relative(position);
            if !bounds.contains(neighbor) || shape.is_full(bounds.local(neighbor)) {
                continue;
            }
            let state = level.block(neighbor);
            if leaf_distance(state).is_some_and(|existing| existing >= neighbor_distance as i32) {
                level.set_block(random, neighbor, with(state, "distance", DISTANCES[neighbor_distance]), 19);
                shape.fill(bounds.local(neighbor));
                if neighbor_distance + 1 < MAX_DISTANCE {
                    next.push(neighbor);
                }
            }
        }
    }
    shape
}
