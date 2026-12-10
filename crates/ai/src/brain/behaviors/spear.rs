use crate::brain::behavior::{BrainView, Conditions, Task};
use crate::brain::keys::{ATTACK_TARGET, LOOK_TARGET};
use crate::brain::kinds::MemoryKind;
use crate::brain::memory::{EntityRef, Memory, MemoryStatus, SpearStatus};
use crate::goals::{SpearUserView, land_pos_away};
use crate::mob::Glimpse;

use super::utils::entity_tracker;

const MIN_REPOSITION_DISTANCE: f64 = 6.0;
const MAX_REPOSITION_DISTANCE: f64 = 7.0;
const MIN_COOLDOWN_DISTANCE: f64 = 9.0;
const MAX_COOLDOWN_DISTANCE: f64 = 11.0;
const MAX_FLEEING_TIME: i32 = 100;
const AWAY_VERTICAL: i32 = 7;
const MOUNTED_DISTANCE: f64 = 2.0;

pub const SPEAR_RETREAT_DURATION: i32 = 100;
pub const SPEAR_STATUS: Memory<SpearStatus> = Memory::of(MemoryKind::SpearStatus);
pub const SPEAR_ENGAGE_TIME: Memory<i32> = Memory::of(MemoryKind::SpearEngageTime);
pub const SPEAR_CHARGE_POSITION: Memory<[f64; 3]> = Memory::of(MemoryKind::SpearChargePosition);
pub const SPEAR_FLEEING_TIME: Memory<i32> = Memory::of(MemoryKind::SpearFleeingTime);
pub const SPEAR_FLEEING_POSITION: Memory<[f64; 3]> = Memory::of(MemoryKind::SpearFleeingPosition);

const STATUS_ABSENT: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::SpearStatus, MemoryStatus::ValueAbsent)];
const STATUS_PRESENT: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::SpearStatus, MemoryStatus::ValuePresent)];

fn target<C: BrainView + SpearUserView>(mob: &C) -> Option<Glimpse> {
    let EntityRef(id) = mob.memories().get_copy(ATTACK_TARGET)?;
    mob.glimpse(id)
}

fn able_to_attack<C: BrainView + SpearUserView>(mob: &C) -> bool {
    mob.memories().has(MemoryKind::AttackTarget) && mob.kinetic_use_duration().is_some()
}

fn status<C: BrainView>(mob: &C) -> SpearStatus {
    mob.memories().get_copy(SPEAR_STATUS).unwrap_or(SpearStatus::Approach)
}

fn mount_distance<C: SpearUserView>(mob: &C) -> f64 {
    if mob.is_passenger() { MOUNTED_DISTANCE } else { 0.0 }
}

fn look_at<C: BrainView + SpearUserView>(mob: &mut C, target: &Glimpse) {
    mob.memories_mut().set(LOOK_TARGET, entity_tracker(target.id, true));
}

pub struct SpearApproach {
    speed_when_repositioning: f64,
    approach_distance_sq: f32,
}

impl SpearApproach {
    pub fn new(speed_when_repositioning: f64, approach_distance: f32) -> SpearApproach {
        SpearApproach { speed_when_repositioning, approach_distance_sq: approach_distance * approach_distance }
    }
}

impl<C: BrainView + SpearUserView> Task<C> for SpearApproach {
    fn entry_condition(&self) -> &Conditions {
        &STATUS_ABSENT
    }

    fn check_extra_start_conditions(&mut self, mob: &mut C) -> bool {
        able_to_attack(mob) && !mob.using_item()
    }

    fn start(&mut self, mob: &mut C, _time: i64) {
        mob.set_aggressive(true);
        mob.memories_mut().set(SPEAR_STATUS, SpearStatus::Approach);
    }

    fn can_still_use(&mut self, mob: &mut C, _time: i64) -> bool {
        able_to_attack(mob) && target(mob).is_some_and(|target| mob.distance_to_sqr(target.position) > f64::from(self.approach_distance_sq))
    }

    fn times_out(&self) -> bool {
        false
    }

    fn tick(&mut self, mob: &mut C, _time: i64) {
        let Some(target) = target(mob) else {
            return;
        };
        let speed = f64::from(mob.charge_speed_modifier());
        look_at(mob, &target);
        mob.move_to_entity(target.id, speed * self.speed_when_repositioning);
    }

    fn stop(&mut self, mob: &mut C, _time: i64) {
        mob.stop_navigation();
        mob.memories_mut().set(SPEAR_STATUS, SpearStatus::Charging);
    }
}

pub struct SpearAttack {
    speed_when_charging: f64,
    speed_when_repositioning: f64,
    target_in_range_radius_sq: f32,
}

impl SpearAttack {
    pub fn new(speed_when_charging: f64, speed_when_repositioning: f64, target_in_range_radius: f32) -> SpearAttack {
        SpearAttack { speed_when_charging, speed_when_repositioning, target_in_range_radius_sq: target_in_range_radius * target_in_range_radius }
    }
}

impl<C: BrainView + SpearUserView> Task<C> for SpearAttack {
    fn entry_condition(&self) -> &Conditions {
        &STATUS_PRESENT
    }

    fn check_extra_start_conditions(&mut self, mob: &mut C) -> bool {
        status(mob) == SpearStatus::Charging && able_to_attack(mob) && !mob.using_item()
    }

    fn start(&mut self, mob: &mut C, _time: i64) {
        mob.set_aggressive(true);
        let duration = mob.kinetic_use_duration().unwrap_or(0);
        mob.memories_mut().set(SPEAR_ENGAGE_TIME, duration);
        mob.memories_mut().erase(MemoryKind::SpearChargePosition);
        mob.start_using_item(crate::hands::Hand::Main);
    }

    fn can_still_use(&mut self, mob: &mut C, _time: i64) -> bool {
        mob.memories().get_copy(SPEAR_ENGAGE_TIME).unwrap_or(0) > 0 && able_to_attack(mob)
    }

    fn times_out(&self) -> bool {
        false
    }

    fn tick(&mut self, mob: &mut C, _time: i64) {
        let Some(target) = target(mob) else {
            return;
        };
        let distance_sqr = mob.distance_to_sqr(target.position);
        let speed = f64::from(mob.charge_speed_modifier());
        let mount = mount_distance(mob);
        look_at(mob, &target);
        let engage = mob.memories().get_copy(SPEAR_ENGAGE_TIME).unwrap_or(0) - 1;
        mob.memories_mut().set(SPEAR_ENGAGE_TIME, engage);
        if let Some(away) = mob.memories().get_copy(SPEAR_CHARGE_POSITION) {
            mob.move_to(away, speed * self.speed_when_repositioning);
            if mob.navigation_done() {
                mob.memories_mut().erase(MemoryKind::SpearChargePosition);
            }
            return;
        }
        mob.move_to_entity(target.id, speed * self.speed_when_charging);
        if distance_sqr < f64::from(self.target_in_range_radius_sq) || mob.navigation_done() {
            let distance = distance_sqr.sqrt();
            let bounds = [MIN_REPOSITION_DISTANCE + mount - distance, MAX_REPOSITION_DISTANCE + mount - distance];
            let away = land_pos_away(mob, bounds, AWAY_VERTICAL, target.position);
            mob.memories_mut().set_or_erase(SPEAR_CHARGE_POSITION, away);
        }
    }

    fn stop(&mut self, mob: &mut C, _time: i64) {
        mob.stop_navigation();
        mob.stop_using_item();
        let memories = mob.memories_mut();
        memories.erase(MemoryKind::SpearChargePosition);
        memories.erase(MemoryKind::SpearEngageTime);
        memories.set(SPEAR_STATUS, SpearStatus::Retreat);
    }
}

pub struct SpearRetreat {
    speed_when_repositioning: f64,
}

impl SpearRetreat {
    pub fn new(speed_when_repositioning: f64) -> SpearRetreat {
        SpearRetreat { speed_when_repositioning }
    }
}

impl<C: BrainView + SpearUserView> Task<C> for SpearRetreat {
    fn entry_condition(&self) -> &Conditions {
        &STATUS_PRESENT
    }

    fn check_extra_start_conditions(&mut self, mob: &mut C) -> bool {
        if !able_to_attack(mob) || mob.using_item() || status(mob) != SpearStatus::Retreat {
            return false;
        }
        let Some(target) = target(mob) else {
            return false;
        };
        let distance = mob.distance_to_sqr(target.position).sqrt();
        let mount = mount_distance(mob);
        let bounds = [calcite_math::java_max(0.0, MIN_COOLDOWN_DISTANCE + mount - distance), calcite_math::java_max(1.0, MAX_COOLDOWN_DISTANCE + mount - distance)];
        let Some(away) = land_pos_away(mob, bounds, AWAY_VERTICAL, target.position) else {
            return false;
        };
        mob.memories_mut().set(SPEAR_FLEEING_POSITION, away);
        true
    }

    fn start(&mut self, mob: &mut C, _time: i64) {
        mob.set_aggressive(true);
        mob.memories_mut().set(SPEAR_FLEEING_TIME, 0);
    }

    fn can_still_use(&mut self, mob: &mut C, _time: i64) -> bool {
        mob.memories().get_copy(SPEAR_FLEEING_TIME).unwrap_or(MAX_FLEEING_TIME) < MAX_FLEEING_TIME
            && mob.memories().has(MemoryKind::SpearFleeingPosition)
            && !mob.navigation_done()
            && able_to_attack(mob)
    }

    fn tick(&mut self, mob: &mut C, _time: i64) {
        let Some(target) = target(mob) else {
            return;
        };
        let speed = f64::from(mob.charge_speed_modifier());
        look_at(mob, &target);
        let fleeing = mob.memories().get_copy(SPEAR_FLEEING_TIME).unwrap_or(0) + 1;
        mob.memories_mut().set(SPEAR_FLEEING_TIME, fleeing);
        if let Some(flee) = mob.memories().get_copy(SPEAR_FLEEING_POSITION) {
            mob.move_to(flee, speed * self.speed_when_repositioning);
        }
    }

    fn stop(&mut self, mob: &mut C, _time: i64) {
        mob.stop_navigation();
        mob.set_aggressive(false);
        mob.stop_using_item();
        let memories = mob.memories_mut();
        memories.erase(MemoryKind::SpearFleeingTime);
        memories.erase(MemoryKind::SpearFleeingPosition);
        memories.erase(MemoryKind::SpearStatus);
    }
}
