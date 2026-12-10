use super::{EvaluatorKind, Search};
use crate::blocks::PathComputationType;
use crate::path_type::PathType;
use crate::world::PathWorld;

const FACES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

impl<W: PathWorld> Search<'_, W> {
    pub(crate) fn mob_type(&mut self, x: i32, y: i32, z: i32) -> PathType {
        if matches!(self.eval.kind, EvaluatorKind::Swim { .. }) {
            return self.swim_type(x, y, z);
        }
        let present = self.types_in_box(x, y, z);
        let mut kinds = PathType::ALL.into_iter().filter(|kind| present & kind.bit() != 0);
        if present.count_ones() == 1 {
            return kinds.next().expect("one path type is present");
        }
        if let Some(decisive) = [PathType::Fence, PathType::UnpassableRail].into_iter().find(|kind| present & kind.bit() != 0) {
            return decisive;
        }
        let mut worst = PathType::Blocked;
        let mut worst_cost = self.malus(worst);
        for kind in kinds {
            let cost = self.malus(kind);
            if cost < 0.0 {
                return kind;
            }
            if cost >= worst_cost {
                worst = kind;
                worst_cost = cost;
            }
        }
        let here = self.position_type(x, y, z);
        if self.entity_width > 1 {
            let capped = self.malus(here) < worst_cost && self.malus(PathType::BigMobsCloseToDanger) < worst_cost;
            return if capped { PathType::BigMobsCloseToDanger } else { worst };
        }
        if here == PathType::Open && worst != PathType::Open && worst_cost == 0.0 { PathType::Open } else { worst }
    }

    pub(super) fn position_type(&mut self, x: i32, y: i32, z: i32) -> PathType {
        match self.eval.kind {
            EvaluatorKind::Walk => self.static_type(x, y, z),
            EvaluatorKind::Fly => self.flying_type(x, y, z),
            EvaluatorKind::Amphibious { .. } => self.amphibious_type(x, y, z),
            EvaluatorKind::Swim { .. } => self.swim_type(x, y, z),
            EvaluatorKind::Frog => self.frog_type(x, y, z),
            EvaluatorKind::CreakingHome => self.creaking_home_type(x, y, z),
        }
    }

    fn types_in_box(&mut self, x: i32, y: i32, z: i32) -> u32 {
        let mut present = 0;
        for dx in 0..self.entity_width {
            for dy in 0..self.entity_height {
                for dz in 0..self.entity_depth {
                    let kind = self.position_type(x + dx, y + dy, z + dz);
                    present |= self.as_seen_by_mob(kind).bit();
                }
            }
        }
        present
    }

    fn as_seen_by_mob(&mut self, kind: PathType) -> PathType {
        let passes_doors = self.eval.can_pass_doors;
        match kind {
            PathType::DoorWoodClosed if self.eval.can_open_doors && passes_doors => PathType::WalkableDoor,
            PathType::DoorOpen if !passes_doors => PathType::Blocked,
            PathType::Rail if !self.mob_on_rail() => PathType::UnpassableRail,
            other => other,
        }
    }

    fn mob_on_rail(&mut self) -> bool {
        let [x, y, z] = self.mob.block;
        self.position_type(x, y, z) == PathType::Rail || self.position_type(x, y - 1, z) == PathType::Rail
    }

    pub(crate) fn static_type(&mut self, x: i32, y: i32, z: i32) -> PathType {
        let kind = self.state_type(x, y, z);
        if kind != PathType::Open || y <= self.min_y {
            return kind;
        }
        match self.state_type(x, y - 1, z) {
            PathType::Open | PathType::Water | PathType::Lava | PathType::Walkable => PathType::Open,
            PathType::PowderSnow => PathType::OnTopOfPowderSnow,
            PathType::DropDown => PathType::OnTopOfDropDown,
            below @ (PathType::Fire | PathType::Damaging | PathType::Sticky | PathType::DamageCautious) => below,
            _ => self.near_hazard(x, y, z).unwrap_or(PathType::Walkable),
        }
    }

    fn near_hazard(&mut self, x: i32, y: i32, z: i32) -> Option<PathType> {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let warning = match self.state_type(x + dx, y + dy, z + dz) {
                        PathType::Damaging => PathType::DamagingInNeighbor,
                        PathType::Fire | PathType::Lava => PathType::FireInNeighbor,
                        PathType::Water => PathType::WaterBorder,
                        PathType::DamageCautious => PathType::DamageCautious,
                        _ => continue,
                    };
                    return Some(warning);
                }
            }
        }
        None
    }

    fn flying_type(&mut self, x: i32, y: i32, z: i32) -> PathType {
        let mut kind = self.state_type(x, y, z);
        if kind == PathType::Open && y > self.min_y {
            kind = match self.state_type(x, y - 1, z) {
                PathType::Fire | PathType::Lava => PathType::Fire,
                PathType::Damaging => PathType::Damaging,
                PathType::AvoidInAir => PathType::AvoidInAir,
                PathType::Fence if [x, y - 1, z] == self.mob.block => kind,
                PathType::Fence => PathType::Fence,
                PathType::Walkable | PathType::Open | PathType::Water => PathType::Open,
                _ => PathType::Walkable,
            };
        }
        match kind {
            PathType::Walkable | PathType::Open => self.near_hazard(x, y, z).unwrap_or(kind),
            _ => kind,
        }
    }

    pub(super) fn amphibious_type(&mut self, x: i32, y: i32, z: i32) -> PathType {
        if self.state_type(x, y, z) != PathType::Water {
            return self.static_type(x, y, z);
        }
        let walled = FACES.iter().any(|[dx, dy, dz]| self.state_type(x + dx, y + dy, z + dz) == PathType::Blocked);
        if walled { PathType::WaterBorder } else { PathType::Water }
    }

    fn swim_type(&mut self, x: i32, y: i32, z: i32) -> PathType {
        let mut last = [x, y, z];
        for xx in x..x + self.entity_width {
            for yy in y..y + self.entity_height {
                for zz in z..z + self.entity_depth {
                    last = [xx, yy, zz];
                    let state = self.block(xx, yy, zz);
                    let surface = !self.blocks.has_fluid(state)
                        && self.blocks.is_pathfindable(self.block(xx, yy - 1, zz), PathComputationType::Water)
                        && self.blocks.is_air(state);
                    if surface {
                        return PathType::Breach;
                    }
                    if !self.blocks.has_water(state) {
                        return PathType::Blocked;
                    }
                }
            }
        }
        let [lx, ly, lz] = last;
        if self.blocks.is_pathfindable(self.block(lx, ly, lz), PathComputationType::Water) { PathType::Water } else { PathType::Blocked }
    }
}
