use calcite_random::RandomSource;

use super::panic::PanicGoal;
use crate::combat::{CombatTargeting, CombatView};
use crate::controls::Controlled;
use crate::flags::{Flag, Flags};
use super::target::Tracking;
use crate::mob::Glimpse;
use crate::selector::{Goal, adjusted_tick_delay};

const TELEPORT_DISTANCE_SQR: f64 = 144.0;
const TELEPORT_ATTEMPTS: i32 = 10;
const TELEPORT_SPREAD: i32 = 3;
const TELEPORT_MIN_OFFSET: i32 = 2;
const TELEPORT_RISE: i32 = 1;
const SIT_NEAR_OWNER_SQR: f64 = 144.0;
const RECALC_TICKS: i32 = 10;
const FOLLOW_LOOK_SPEED: f32 = 10.0;
const BLOCK_CENTER: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Owner {
    pub glimpse: Glimpse,
    pub same_level: bool,
    pub spectator: bool,
    pub retaliates: bool,
    pub hurt_by: Option<i32>,
    pub hurt_by_time: i32,
    pub hurt: Option<i32>,
    pub hurt_time: i32,
}

pub trait TamableView: CombatView {
    fn tame(&self) -> bool;

    fn ordered_to_sit(&self) -> bool;

    fn set_in_sitting_pose(&mut self, sitting: bool);

    fn owner(&self) -> Option<Owner>;

    fn passenger_or_leashed(&self) -> bool;

    fn wants_to_attack(&self, target: i32, owner: &Owner) -> bool;

    fn can_teleport_to(&mut self, block: [i32; 3]) -> bool;

    fn snap_to(&mut self, position: [f64; 3]);
}

pub fn unable_to_move_to_owner<C: TamableView>(mob: &C) -> bool {
    mob.ordered_to_sit() || mob.passenger_or_leashed() || mob.owner().is_some_and(|owner| owner.spectator)
}

pub fn should_try_teleport_to_owner<C: TamableView>(mob: &C) -> bool {
    mob.owner().is_some_and(|owner| mob.distance_to_sqr(owner.glimpse.position) >= TELEPORT_DISTANCE_SQR && owner.same_level)
}

pub fn try_to_teleport_to_owner<C: TamableView>(mob: &mut C) {
    let Some(owner) = mob.owner() else {
        return;
    };
    let [x, y, z] = owner.glimpse.position.map(|axis| axis.floor() as i32);
    for _ in 0..TELEPORT_ATTEMPTS {
        let xd = mob.random().next_int_between_inclusive(-TELEPORT_SPREAD, TELEPORT_SPREAD);
        let zd = mob.random().next_int_between_inclusive(-TELEPORT_SPREAD, TELEPORT_SPREAD);
        if xd.abs() < TELEPORT_MIN_OFFSET && zd.abs() < TELEPORT_MIN_OFFSET {
            continue;
        }
        let yd = mob.random().next_int_between_inclusive(-TELEPORT_RISE, TELEPORT_RISE);
        let block = [x + xd, y + yd, z + zd];
        if mob.can_teleport_to(block) {
            mob.snap_to([f64::from(block[0]) + BLOCK_CENTER, f64::from(block[1]), f64::from(block[2]) + BLOCK_CENTER]);
            mob.stop_navigation();
            return;
        }
    }
}

pub struct SitWhenOrderedToGoal;

impl<C: TamableView> Goal<C> for SitWhenOrderedToGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Jump, Flag::Move])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        let ordered = mob.ordered_to_sit();
        if !ordered && !mob.tame() || mob.in_water() || !mob.body().on_ground() {
            return false;
        }
        let Some(owner) = mob.owner().filter(|owner| owner.same_level) else {
            return true;
        };
        if mob.distance_to_sqr(owner.glimpse.position) < SIT_NEAR_OWNER_SQR && owner.hurt_by.is_some() {
            return false;
        }
        ordered
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        mob.ordered_to_sit()
    }

    fn start(&mut self, mob: &mut C) {
        mob.stop_navigation();
        mob.set_in_sitting_pose(true);
    }

    fn stop(&mut self, mob: &mut C) {
        mob.set_in_sitting_pose(false);
    }
}

pub struct FollowOwnerGoal {
    owner: Option<Glimpse>,
    speed_modifier: f64,
    time_to_recalc_path: i32,
    stop_distance: f32,
    start_distance: f32,
    old_water_cost: f32,
}

impl FollowOwnerGoal {
    pub fn new(speed_modifier: f64, start_distance: f32, stop_distance: f32) -> FollowOwnerGoal {
        FollowOwnerGoal {
            owner: None,
            speed_modifier,
            time_to_recalc_path: 0,
            stop_distance,
            start_distance,
            old_water_cost: 0.0,
        }
    }

    fn owner_now<C: TamableView>(&self, mob: &C) -> Option<Glimpse> {
        let owner = self.owner?;
        Some(mob.glimpse(owner.id).unwrap_or(owner))
    }
}

impl<C: TamableView> Goal<C> for FollowOwnerGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move, Flag::Look])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        let Some(owner) = mob.owner() else {
            return false;
        };
        if unable_to_move_to_owner(mob) {
            return false;
        }
        let start = f64::from(self.start_distance * self.start_distance);
        if mob.distance_to_sqr(owner.glimpse.position) < start {
            return false;
        }
        self.owner = Some(owner.glimpse);
        true
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        if mob.with_own_navigation(|mob| mob.navigation_done()) || unable_to_move_to_owner(mob) {
            return false;
        }
        let Some(owner) = self.owner_now(mob) else {
            return false;
        };
        mob.distance_to_sqr(owner.position) > f64::from(self.stop_distance * self.stop_distance)
    }

    fn start(&mut self, mob: &mut C) {
        self.time_to_recalc_path = 0;
        self.old_water_cost = mob.water_malus();
        mob.set_water_malus(0.0);
    }

    fn stop(&mut self, mob: &mut C) {
        self.owner = None;
        mob.with_own_navigation(|mob| mob.stop_navigation());
        mob.set_water_malus(self.old_water_cost);
    }

    fn tick(&mut self, mob: &mut C) {
        let Some(owner) = self.owner_now(mob) else {
            return;
        };
        let far_away = should_try_teleport_to_owner(mob);
        if !far_away {
            let angle = mob.body().max_head_x_rot() as f32;
            let wanted = [owner.position[0], owner.eye_y, owner.position[2]];
            mob.controls().look.set_look_at_with(wanted, FOLLOW_LOOK_SPEED, angle);
        }
        self.time_to_recalc_path -= 1;
        if self.time_to_recalc_path <= 0 {
            self.time_to_recalc_path = adjusted_tick_delay(false, RECALC_TICKS);
            let speed = self.speed_modifier;
            mob.with_own_navigation(|mob| {
                if far_away {
                    try_to_teleport_to_owner(mob);
                } else {
                    mob.move_to_seen(&owner, speed);
                }
            });
        }
    }
}

pub struct TamablePanicGoal {
    panic: PanicGoal,
}

impl TamablePanicGoal {
    pub fn new(speed_modifier: f64) -> TamablePanicGoal {
        TamablePanicGoal { panic: PanicGoal::new(speed_modifier) }
    }
}

impl<C: TamableView> Goal<C> for TamablePanicGoal {
    fn debug_name(&self) -> &'static str {
        "TamableAnimalPanicGoal"
    }

    fn flags(&self) -> Flags {
        Goal::<C>::flags(&self.panic)
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        self.panic.can_use(mob)
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        self.panic.can_continue_to_use(mob)
    }

    fn start(&mut self, mob: &mut C) {
        self.panic.start(mob);
    }

    fn stop(&mut self, mob: &mut C) {
        self.panic.stop(mob);
    }

    fn tick(&mut self, mob: &mut C) {
        if !unable_to_move_to_owner(mob) && should_try_teleport_to_owner(mob) {
            try_to_teleport_to_owner(mob);
        }
    }

    fn panics(&self) -> bool {
        true
    }
}

#[derive(Clone, Copy)]
enum OwnerFeud {
    HurtBy,
    Hurt,
}

pub struct OwnerTargetGoal {
    feud: OwnerFeud,
    culprit: Option<i32>,
    timestamp: i32,
    tracking: Tracking,
}

impl OwnerTargetGoal {
    fn of(feud: OwnerFeud) -> OwnerTargetGoal {
        OwnerTargetGoal { feud, culprit: None, timestamp: 0, tracking: Tracking::new(false) }
    }

    pub fn hurt_by() -> OwnerTargetGoal {
        OwnerTargetGoal::of(OwnerFeud::HurtBy)
    }

    pub fn hurt() -> OwnerTargetGoal {
        OwnerTargetGoal::of(OwnerFeud::Hurt)
    }

    fn timestamp(&self, owner: &Owner) -> i32 {
        match self.feud {
            OwnerFeud::HurtBy => owner.hurt_by_time,
            OwnerFeud::Hurt => owner.hurt_time,
        }
    }

    fn culprit(&self, owner: &Owner) -> Option<Option<i32>> {
        match self.feud {
            OwnerFeud::HurtBy if owner.retaliates => Some(owner.hurt_by),
            OwnerFeud::HurtBy => None,
            OwnerFeud::Hurt => Some(owner.hurt),
        }
    }
}

impl<C: TamableView> Goal<C> for OwnerTargetGoal {
    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Target])
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        if !mob.tame() || mob.ordered_to_sit() {
            return false;
        }
        let Some(owner) = mob.owner() else {
            return false;
        };
        let Some(culprit) = self.culprit(&owner) else {
            return false;
        };
        self.culprit = culprit;
        if self.timestamp(&owner) == self.timestamp {
            return false;
        }
        let Some(target) = culprit.and_then(|id| mob.combatant(id)) else {
            return false;
        };
        self.tracking.can_attack(mob, &target, CombatTargeting::new()) && mob.wants_to_attack(target.glimpse.id, &owner)
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        self.tracking.can_continue_to_use(mob)
    }

    fn start(&mut self, mob: &mut C) {
        mob.set_target(self.culprit);
        if let Some(owner) = mob.owner() {
            self.timestamp = self.timestamp(&owner);
        }
        self.tracking.start();
    }

    fn stop(&mut self, mob: &mut C) {
        self.tracking.stop(mob);
    }
}
