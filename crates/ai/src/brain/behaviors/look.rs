use calcite_math::JavaFloat;
use calcite_random::RandomSource;

use crate::brain::behavior::{Conditions, Task, Trigger};
use crate::brain::by_mob::ByTarget;
use crate::brain::keys::{GAZE_COOLDOWN_TICKS, LOOK_TARGET};
use crate::brain::kinds::MemoryKind;
use crate::brain::memory::{MemoryStatus, PositionTracker};
use crate::brain::view::{BrainBody, BrainMob, Category, Living, Seer, tracker_position, tracker_visible, visible_closest};
use crate::controls::Controlled;
use calcite_java::mth;

const LOOK_PRESENT: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::LookTarget, MemoryStatus::ValuePresent)];
const LOOK_ABSENT_VISIBLE_PRESENT: [(MemoryKind, MemoryStatus); 2] =
    [(MemoryKind::LookTarget, MemoryStatus::ValueAbsent), (MemoryKind::VisibleMobs, MemoryStatus::ValuePresent)];

pub struct LookAtTargetSink;

impl<C: BrainMob> Task<C> for LookAtTargetSink {
    fn entry_condition(&self) -> &Conditions {
        &LOOK_PRESENT
    }

    fn can_still_use(&mut self, mob: &mut C, _time: i64) -> bool {
        mob.memories().get_copy(LOOK_TARGET).is_some_and(|target| tracker_visible(mob, target))
    }

    fn stop(&mut self, mob: &mut C, _time: i64) {
        mob.memories_mut().erase(MemoryKind::LookTarget);
    }

    fn tick(&mut self, mob: &mut C, _time: i64) {
        let Some(wanted) = mob.memories().get_copy(LOOK_TARGET).and_then(|target| tracker_position(mob, target)) else {
            return;
        };
        let (body, controls) = mob.parts();
        controls.look.set_look_at(body, wanted);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookable {
    Any,
    Kind(u32),
    Category(Category),
}

impl Lookable {
    pub fn matches(self, living: &Living) -> bool {
        match self {
            Lookable::Any => true,
            Lookable::Kind(kind) => living.kind == kind,
            Lookable::Category(category) => living.category == category,
        }
    }
}

fn look_at(living: &Living) -> PositionTracker {
    PositionTracker::Entity { id: living.id(), track_eye_height: true, target_eye_height: false }
}

pub struct SetEntityLookTarget {
    lookable: Lookable,
    max_dist_sqr: f32,
}

impl SetEntityLookTarget {
    pub fn new(lookable: Lookable, max_dist: f32) -> SetEntityLookTarget {
        SetEntityLookTarget { lookable, max_dist_sqr: max_dist * max_dist }
    }
}

impl<C: Seer> Trigger<C> for SetEntityLookTarget {
    fn conditions(&self) -> &Conditions {
        &LOOK_ABSENT_VISIBLE_PRESENT
    }

    fn run(&mut self, mob: &mut C, _time: i64) -> bool {
        let (lookable, max) = (self.lookable, f64::from(self.max_dist_sqr));
        let found = visible_closest(mob, |mob, living| {
            lookable.matches(living) && living.glimpse.distance_to_sqr(BrainBody::position(mob)) <= max && !mob.has_passenger(living.id())
        });
        let Some(target) = found else {
            return false;
        };
        mob.memories_mut().set(LOOK_TARGET, look_at(&target));
        true
    }
}

pub struct SetEntityLookTargetIf<P> {
    predicate: P,
    max_dist_sqr: f32,
}

impl<P> SetEntityLookTargetIf<P> {
    pub fn new(predicate: P, max_dist: f32) -> SetEntityLookTargetIf<P> {
        SetEntityLookTargetIf { predicate, max_dist_sqr: max_dist * max_dist }
    }
}

impl<C: Seer, P: ByTarget<C, bool>> Trigger<C> for SetEntityLookTargetIf<P> {
    fn conditions(&self) -> &Conditions {
        &LOOK_ABSENT_VISIBLE_PRESENT
    }

    fn run(&mut self, mob: &mut C, _time: i64) -> bool {
        let max = f64::from(self.max_dist_sqr);
        let predicate = &self.predicate;
        let found = visible_closest(mob, |mob, living| {
            predicate.of(mob, living.id()) && living.glimpse.distance_to_sqr(BrainBody::position(mob)) <= max && !mob.has_passenger(living.id())
        });
        let Some(target) = found else {
            return false;
        };
        mob.memories_mut().set(LOOK_TARGET, look_at(&target));
        true
    }
}

pub struct Ticker {
    min: i32,
    max: i32,
    until_next_start: i32,
}

impl Ticker {
    pub fn new(min: i32, max: i32) -> Ticker {
        assert!(min > 1, "a look ticker waits at least two ticks");
        Ticker { min, max, until_next_start: 0 }
    }

    pub fn tick_down_and_check(&mut self, random: &mut impl RandomSource) -> bool {
        if self.until_next_start == 0 {
            self.until_next_start = random.next_int_bounded(self.max - self.min + 1) + self.min - 1;
            return false;
        }
        self.until_next_start -= 1;
        self.until_next_start == 0
    }
}

pub struct SetEntityLookTargetSometimes {
    lookable: Lookable,
    max_dist_sqr: f32,
    ticker: Ticker,
}

impl SetEntityLookTargetSometimes {
    pub fn new(lookable: Lookable, max_dist: f32, interval: (i32, i32)) -> SetEntityLookTargetSometimes {
        SetEntityLookTargetSometimes { lookable, max_dist_sqr: max_dist * max_dist, ticker: Ticker::new(interval.0, interval.1) }
    }
}

impl<C: Seer> Trigger<C> for SetEntityLookTargetSometimes {
    fn conditions(&self) -> &Conditions {
        &LOOK_ABSENT_VISIBLE_PRESENT
    }

    fn run(&mut self, mob: &mut C, _time: i64) -> bool {
        let (lookable, max) = (self.lookable, f64::from(self.max_dist_sqr));
        let found = visible_closest(mob, |mob, living| lookable.matches(living) && living.glimpse.distance_to_sqr(BrainBody::position(mob)) <= max);
        let Some(target) = found else {
            return false;
        };
        if !self.ticker.tick_down_and_check(mob.level_random()) {
            return false;
        }
        mob.memories_mut().set(LOOK_TARGET, look_at(&target));
        true
    }
}

const LOOK_AND_GAZE_ABSENT: [(MemoryKind, MemoryStatus); 2] =
    [(MemoryKind::LookTarget, MemoryStatus::ValueAbsent), (MemoryKind::GazeCooldownTicks, MemoryStatus::ValueAbsent)];
const MAX_PITCH: f32 = 90.0;

pub fn direction_from_rotation(x_rot: f32, y_rot: f32) -> [f64; 3] {
    let y_cos = mth::cos(f64::from(-y_rot * mth::DEG_TO_RAD - std::f32::consts::PI));
    let y_sin = mth::sin(f64::from(-y_rot * mth::DEG_TO_RAD - std::f32::consts::PI));
    let x_cos = -mth::cos(f64::from(-x_rot * mth::DEG_TO_RAD));
    let x_sin = mth::sin(f64::from(-x_rot * mth::DEG_TO_RAD));
    [f64::from(y_sin * x_cos), f64::from(x_sin), f64::from(y_cos * x_cos)]
}

pub struct RandomLookAround {
    interval: (i32, i32),
    max_yaw: f32,
    min_pitch: f32,
    pitch_range: f32,
}

impl RandomLookAround {
    pub fn new(interval: (i32, i32), max_yaw: f32, min_pitch: f32, max_pitch: f32) -> RandomLookAround {
        assert!(min_pitch <= max_pitch, "Minimum pitch is larger than maximum pitch! {min_pitch} > {max_pitch}");
        RandomLookAround { interval, max_yaw, min_pitch, pitch_range: max_pitch - min_pitch }
    }
}

impl<C: BrainMob> Task<C> for RandomLookAround {
    fn entry_condition(&self) -> &Conditions {
        &LOOK_AND_GAZE_ABSENT
    }

    fn start(&mut self, mob: &mut C, _time: i64) {
        let pitch = (mob.random().next_float() * self.pitch_range + self.min_pitch).java_clamp(-MAX_PITCH, MAX_PITCH);
        let turn = 2.0 * mob.random().next_float() * self.max_yaw;
        let rotation = mth::wrap_degrees(mob.body().y_rot() + turn - self.max_yaw);
        let [x, y, z] = direction_from_rotation(pitch, rotation);
        let [ex, ey, ez] = [mob.body().position()[0], mob.body().eye_y(), mob.body().position()[2]];
        mob.memories_mut().set(LOOK_TARGET, PositionTracker::Point([ex + x, ey + y, ez + z]));
        let (min, max) = self.interval;
        let cooldown = mob.random().next_int_between_inclusive(min, max);
        mob.memories_mut().set(GAZE_COOLDOWN_TICKS, cooldown);
    }
}
