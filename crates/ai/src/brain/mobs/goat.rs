use calcite_math::JavaFloat;
use crate::brain::Activity;
use crate::brain::behavior::{BrainView, Conditions, Task, draw_duration};
use crate::brain::behaviors::{RAM_DONE_EVENT, RamView, SpeedEffects};
use crate::brain::keys::{LONG_JUMP_COOLDOWN_TICKS, RAM_COOLDOWN_TICKS, RAM_TARGET, WALK_TARGET};
use crate::brain::kinds::MemoryKind;
use crate::brain::memory::{Memories, MemoryStatus, PositionTracker, WalkTarget};
use crate::brain::vec::{add, block_of, normalize};
use crate::brain::view::tracker_position;
use crate::controls::Controlled;
use crate::mob::AnimalView;

pub const RAM_PREPARE_TIME: i32 = 20;
pub const RAM_DISTANCES: (i32, i32) = (4, 7);
pub const ADULT_FOLLOW_RANGE: (i32, i32) = (5, 16);
pub const TIME_BETWEEN_LONG_JUMPS: (i32, i32) = (600, 1200);
pub const MAX_LONG_JUMP_HEIGHT: i32 = 5;
pub const MAX_LONG_JUMP_WIDTH: i32 = 5;
pub const MAX_JUMP_VELOCITY_MULTIPLIER: f32 = 3.5714288;
pub const TIME_BETWEEN_RAMS: (i32, i32) = (600, 6000);
pub const TIME_BETWEEN_RAMS_SCREAMER: (i32, i32) = (100, 300);
pub const RAM_SPEED: f32 = 3.0;
pub const PREPARING_TO_RAM_SPEED: f32 = 1.25;
pub const ADULT_RAM_KNOCKBACK_FORCE: f64 = 2.5;
pub const BABY_RAM_KNOCKBACK_FORCE: f64 = 1.0;
pub const RAM_TIME_OUT: i32 = 200;
const RAM_SPEED_FORCE_FACTOR: f32 = 1.65;
const MIN_SPEED_FACTOR: f32 = 0.2;
const MAX_SPEED_FACTOR: f32 = 3.0;
const EFFECT_SPEED_STEP: f32 = 0.25;
const REACHED_DISTANCE: f64 = 0.25;
const RAM_ENTRY: [(MemoryKind, MemoryStatus); 2] =
    [(MemoryKind::RamCooldownTicks, MemoryStatus::ValueAbsent), (MemoryKind::RamTarget, MemoryStatus::ValuePresent)];
pub const IDLE_REQUIREMENTS: [(MemoryKind, MemoryStatus); 2] =
    [(MemoryKind::RamCooldownTicks, MemoryStatus::ValuePresent), (MemoryKind::LongJumpCoolingDown, MemoryStatus::ValuePresent)];
pub const LONG_JUMP_REQUIREMENTS: [(MemoryKind, MemoryStatus); 4] = [
    (MemoryKind::TemptingPlayer, MemoryStatus::ValueAbsent),
    (MemoryKind::BreedTarget, MemoryStatus::ValueAbsent),
    (MemoryKind::WalkTarget, MemoryStatus::ValueAbsent),
    (MemoryKind::LongJumpCoolingDown, MemoryStatus::ValueAbsent),
];
pub const RAM_REQUIREMENTS: [(MemoryKind, MemoryStatus); 3] = [
    (MemoryKind::TemptingPlayer, MemoryStatus::ValueAbsent),
    (MemoryKind::BreedTarget, MemoryStatus::ValueAbsent),
    (MemoryKind::RamCooldownTicks, MemoryStatus::ValueAbsent),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RamSound {
    Impact,
    HornBreak,
}

pub trait GoatView: RamView + AnimalView + SpeedEffects {
    fn screaming(&self) -> bool;

    fn ram_targets(&mut self) -> Vec<i32>;

    fn ram(&mut self, target: i32, speed_factor: f32, force: f64, direction: [f64; 3]);

    fn snaps_goat_horn(&self, block: [i32; 3]) -> bool;

    fn drop_horn(&mut self) -> bool;

    fn play_ram_sound(&mut self, sound: RamSound);
}

pub fn time_between_rams<C: GoatView>(mob: &C) -> (i32, i32) {
    if mob.screaming() { TIME_BETWEEN_RAMS_SCREAMER } else { TIME_BETWEEN_RAMS }
}

pub fn ram_cooldown_on_fail<C: GoatView>(mob: &C) -> i32 {
    time_between_rams(mob).0
}

pub fn knockback_force<C: GoatView>(mob: &C) -> f64 {
    if crate::brain::BrainBody::baby(mob) { BABY_RAM_KNOCKBACK_FORCE } else { ADULT_RAM_KNOCKBACK_FORCE }
}

pub fn init_memories(memories: &mut Memories, random: &mut impl calcite_random::RandomSource) {
    let (min, max) = TIME_BETWEEN_LONG_JUMPS;
    let long_jump = draw_duration(random, min, max);
    memories.set(LONG_JUMP_COOLDOWN_TICKS, long_jump);
    let (min, max) = TIME_BETWEEN_RAMS;
    let ram = draw_duration(random, min, max);
    memories.set(RAM_COOLDOWN_TICKS, ram);
}

pub fn update_activity<C: BrainView>(mob: &mut C) {
    mob.mind_mut().set_active_activity_to_first_valid(&[Activity::Ram, Activity::LongJump, Activity::Idle]);
}

#[derive(Default)]
pub struct RamTarget {
    direction: [f64; 3],
}

impl RamTarget {
    fn finish<C: GoatView>(&self, mob: &mut C) {
        mob.broadcast_event(RAM_DONE_EVENT);
        let (min, max) = time_between_rams(mob);
        let cooldown = draw_duration(mob.level_random(), min, max);
        mob.memories_mut().set(RAM_COOLDOWN_TICKS, cooldown);
        mob.memories_mut().erase(MemoryKind::RamTarget);
    }

    fn rammed_horn_breaking_block<C: GoatView>(&self, mob: &C) -> bool {
        let [x, _, z] = mob.body().delta_movement();
        let facing = block_of(add(mob.body().position(), normalize([x, 0.0, z])));
        mob.snaps_goat_horn(facing) || mob.snaps_goat_horn([facing[0], facing[1] + 1, facing[2]])
    }

    fn speed_factor<C: GoatView>(&self, mob: &C) -> f32 {
        let (speed, slowness) = mob.effect_levels();
        let boost = EFFECT_SPEED_STEP * (speed - slowness) as f32;
        (mob.body().speed() * RAM_SPEED_FORCE_FACTOR).java_clamp(MIN_SPEED_FACTOR, MAX_SPEED_FACTOR) + boost
    }

    fn lost_or_reached_target<C: GoatView>(&self, mob: &C) -> bool {
        let walk = mob.memories().get_copy(WALK_TARGET);
        let ram = mob.memories().get_copy(RAM_TARGET);
        let (Some(walk), Some(ram)) = (walk, ram) else {
            return true;
        };
        tracker_position(mob, walk.target).is_some_and(|position| crate::brain::behaviors::closer_than(position, ram, REACHED_DISTANCE))
    }
}

impl<C: GoatView> Task<C> for RamTarget {
    fn entry_condition(&self) -> &Conditions {
        &RAM_ENTRY
    }

    fn check_extra_start_conditions(&mut self, mob: &mut C) -> bool {
        mob.memories().has(MemoryKind::RamTarget)
    }

    fn can_still_use(&mut self, mob: &mut C, _time: i64) -> bool {
        mob.memories().has(MemoryKind::RamTarget)
    }

    fn start(&mut self, mob: &mut C, _time: i64) {
        let own = mob.body().block_position();
        let target = mob.memories().get_copy(RAM_TARGET).expect("the entry condition holds a ram target");
        self.direction = normalize([f64::from(own[0]) - target[0], 0.0, f64::from(own[2]) - target[2]]);
        let walk = WalkTarget { target: PositionTracker::Block(block_of(target)), speed: RAM_SPEED, close_enough: 0 };
        mob.memories_mut().set(WALK_TARGET, walk);
    }

    fn tick(&mut self, mob: &mut C, _time: i64) {
        if let Some(&target) = mob.ram_targets().first() {
            let speed_factor = self.speed_factor(mob);
            let force = knockback_force(mob);
            mob.ram(target, speed_factor, force, self.direction);
            self.finish(mob);
            mob.play_ram_sound(RamSound::Impact);
        } else if self.rammed_horn_breaking_block(mob) {
            mob.play_ram_sound(RamSound::Impact);
            if mob.drop_horn() {
                mob.play_ram_sound(RamSound::HornBreak);
            }
            self.finish(mob);
        } else if self.lost_or_reached_target(mob) {
            self.finish(mob);
        }
    }
}
