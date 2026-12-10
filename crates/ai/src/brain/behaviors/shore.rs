use crate::brain::behavior::{Conditions, Trigger};
use crate::brain::block_scan::ManhattanBox;
use crate::brain::keys::{LOOK_TARGET, WALK_TARGET};
use crate::brain::kinds::MemoryKind;
use crate::brain::memory::{MemoryStatus, PositionTracker, WalkTarget};
use crate::brain::view::BrainMob;
use crate::controls::Controlled;
use crate::mob::MobView;

const FIND_LAND_COOLDOWN: i64 = 60;
const FIND_LAND_NEAR_LIQUID_COOLDOWN: i64 = 40;
const FIND_LIQUID_COOLDOWN: i64 = 40;
const FIND_LIQUID_RETRY: i64 = 22;
const FIND_LIQUID_NEAR: f64 = 1.5;
const HORIZONTAL: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
const SEEK_CONDITIONS: [(MemoryKind, MemoryStatus); 3] = [
    (MemoryKind::AttackTarget, MemoryStatus::ValueAbsent),
    (MemoryKind::WalkTarget, MemoryStatus::ValueAbsent),
    (MemoryKind::LookTarget, MemoryStatus::Registered),
];
const LAY_CONDITIONS: [(MemoryKind, MemoryStatus); 3] = [
    (MemoryKind::AttackTarget, MemoryStatus::ValueAbsent),
    (MemoryKind::WalkTarget, MemoryStatus::ValuePresent),
    (MemoryKind::IsPregnant, MemoryStatus::ValuePresent),
];
pub const WATER: &str = "minecraft:water";
pub const SUPPORTS_FROGSPAWN: &str = "minecraft:supports_frogspawn";

pub trait ShoreView: BrainMob {
    fn fluid_in_tag(&self, block: [i32; 3], tag: &str) -> bool;

    fn fluid_source_in_tag(&self, block: [i32; 3], tag: &str) -> bool;

    fn block_in_tag(&self, block: [i32; 3], tag: &str) -> bool;

    fn fluid_empty(&self, block: [i32; 3]) -> bool;

    fn collision_empty(&self, state_of: [i32; 3], at: [i32; 3]) -> bool;

    fn top_face_empty(&self, block: [i32; 3]) -> bool;

    fn face_sturdy_up(&self, block: [i32; 3]) -> bool;

    fn is_air(&self, block: [i32; 3]) -> bool;

    fn liquid_block(&self, block: [i32; 3]) -> bool;

    fn lay_frogspawn(&mut self, block: [i32; 3]);
}

fn below([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x, y - 1, z]
}

fn offset([x, y, z]: [i32; 3], [dx, dy, dz]: [i32; 3]) -> [i32; 3] {
    [x + dx, y + dy, z + dz]
}

fn differs_horizontally(a: [i32; 3], b: [i32; 3]) -> bool {
    a[0] != b[0] || a[2] != b[2]
}

fn head_for<C: BrainMob>(mob: &mut C, target: [i32; 3], speed: f32, close_enough: i32) {
    mob.memories_mut().set(LOOK_TARGET, PositionTracker::Block(target));
    mob.memories_mut().set(WALK_TARGET, WalkTarget { target: PositionTracker::Block(target), speed, close_enough });
}

pub struct TryFindLand {
    range: i32,
    speed: f32,
    next_ok_start_time: i64,
}

impl TryFindLand {
    pub fn new(range: i32, speed: f32) -> TryFindLand {
        TryFindLand { range, speed, next_ok_start_time: 0 }
    }

    fn can_stand_on<C: ShoreView>(mob: &C, block: [i32; 3]) -> bool {
        mob.collision_empty(block, block) && mob.face_sturdy_up(below(block))
    }
}

impl<C: ShoreView> Trigger<C> for TryFindLand {
    fn conditions(&self) -> &Conditions {
        &SEEK_CONDITIONS
    }

    fn run(&mut self, mob: &mut C, time: i64) -> bool {
        let own = mob.body().block_position();
        if !mob.fluid_in_tag(own, WATER) {
            return false;
        }
        if time < self.next_ok_start_time {
            self.next_ok_start_time = time + FIND_LAND_COOLDOWN;
            return true;
        }
        let range = self.range;
        let land = ManhattanBox::new(own, range, range, range)
            .filter(|&block| differs_horizontally(block, own))
            .find(|&block| mob.fluid_empty(block) && TryFindLand::can_stand_on(mob, block));
        if let Some(target) = land {
            head_for(mob, target, self.speed, 1);
        }
        self.next_ok_start_time = time + FIND_LAND_COOLDOWN;
        true
    }
}

pub struct TryFindLiquid {
    range: i32,
    speed: f32,
    fluid_tag: &'static str,
    next_ok_start_time: i64,
}

impl TryFindLiquid {
    pub fn new(range: i32, speed: f32, fluid_tag: &'static str) -> TryFindLiquid {
        TryFindLiquid { range, speed, fluid_tag, next_ok_start_time: 0 }
    }

    fn near<C: BrainMob>(mob: &C, [x, y, z]: [i32; 3]) -> bool {
        let [px, py, pz] = mob.body().position();
        let (dx, dy, dz) = (f64::from(x) + 0.5 - px, f64::from(y) + 0.5 - py, f64::from(z) + 0.5 - pz);
        dx * dx + dy * dy + dz * dz < FIND_LIQUID_NEAR * FIND_LIQUID_NEAR
    }
}

impl<C: ShoreView> Trigger<C> for TryFindLiquid {
    fn conditions(&self) -> &Conditions {
        &SEEK_CONDITIONS
    }

    fn run(&mut self, mob: &mut C, time: i64) -> bool {
        let own = mob.body().block_position();
        if mob.fluid_source_in_tag(own, self.fluid_tag) {
            return false;
        }
        if time < self.next_ok_start_time {
            self.next_ok_start_time = time + FIND_LIQUID_RETRY;
            return true;
        }
        let range = self.range;
        let mut found = None;
        let liquids = ManhattanBox::new(own, range, range, range)
            .filter(|&block| differs_horizontally(block, own))
            .filter(|&block| mob.liquid_block(block) && mob.fluid_source_in_tag(block, self.fluid_tag));
        for block in liquids {
            if mob.is_air(offset(block, [0, 1, 0])) {
                found = Some(block);
                break;
            }
            if found.is_none() && !TryFindLiquid::near(mob, block) {
                found = Some(block);
            }
        }
        if let Some(target) = found {
            head_for(mob, target, self.speed, 0);
        }
        self.next_ok_start_time = time + FIND_LIQUID_COOLDOWN;
        true
    }
}

pub struct TryFindLandNearLiquid {
    range: i32,
    speed: f32,
    fluid_tag: &'static str,
    next_ok_start_time: i64,
}

impl TryFindLandNearLiquid {
    pub fn new(range: i32, speed: f32, fluid_tag: &'static str) -> TryFindLandNearLiquid {
        TryFindLandNearLiquid { range, speed, fluid_tag, next_ok_start_time: 0 }
    }

    fn by_liquid<C: ShoreView>(&self, mob: &C, block: [i32; 3]) -> bool {
        if !mob.collision_empty(block, block) || mob.collision_empty(below(block), block) {
            return false;
        }
        HORIZONTAL.iter().any(|&direction| {
            let side = offset(block, direction);
            mob.is_air(side) && mob.fluid_source_in_tag(below(side), self.fluid_tag)
        })
    }
}

impl<C: ShoreView> Trigger<C> for TryFindLandNearLiquid {
    fn conditions(&self) -> &Conditions {
        &SEEK_CONDITIONS
    }

    fn run(&mut self, mob: &mut C, time: i64) -> bool {
        let own = mob.body().block_position();
        if mob.fluid_source_in_tag(own, self.fluid_tag) {
            return false;
        }
        if time < self.next_ok_start_time {
            self.next_ok_start_time = time + FIND_LAND_NEAR_LIQUID_COOLDOWN;
            return true;
        }
        let range = self.range;
        let land = ManhattanBox::new(own, range, range, range).filter(|&block| differs_horizontally(block, own)).find(|&block| self.by_liquid(mob, block));
        if let Some(target) = land {
            head_for(mob, target, self.speed, 0);
        }
        self.next_ok_start_time = time + FIND_LAND_NEAR_LIQUID_COOLDOWN;
        true
    }
}

pub struct TryLaySpawnOnFluidNearLand;

impl TryLaySpawnOnFluidNearLand {
    fn supports_spawn<C: ShoreView>(mob: &C, block: [i32; 3]) -> bool {
        mob.top_face_empty(block) && (mob.fluid_source_in_tag(block, SUPPORTS_FROGSPAWN) || mob.block_in_tag(block, SUPPORTS_FROGSPAWN))
    }
}

impl<C: ShoreView> Trigger<C> for TryLaySpawnOnFluidNearLand {
    fn conditions(&self) -> &Conditions {
        &LAY_CONDITIONS
    }

    fn run(&mut self, mob: &mut C, _time: i64) -> bool {
        if MobView::in_water(mob) || !mob.body().on_ground() {
            return false;
        }
        let under = below(mob.body().block_position());
        for direction in HORIZONTAL {
            let side = offset(under, direction);
            if !TryLaySpawnOnFluidNearLand::supports_spawn(mob, side) {
                continue;
            }
            let spawn = offset(side, [0, 1, 0]);
            if mob.is_air(spawn) {
                mob.lay_frogspawn(spawn);
                mob.memories_mut().erase(MemoryKind::IsPregnant);
                return true;
            }
        }
        true
    }
}
