use super::ranged::{RangedAttackGoal, RangedAttackMob};
use crate::flags::Flags;
use crate::selector::Goal;

pub trait RangedZombieView: RangedAttackMob {
    fn should_do_ranged_attack(&mut self) -> bool;
    fn set_ranged(&mut self, ranged: bool);
    fn ranged_attack_intervals(&self) -> [i32; 2];
}

pub struct RangedZombieRangedAttackGoal {
    ranged: RangedAttackGoal,
}

impl RangedZombieRangedAttackGoal {
    pub fn new(speed_modifier: f64, attack_radius: f32) -> RangedZombieRangedAttackGoal {
        RangedZombieRangedAttackGoal { ranged: RangedAttackGoal::new(speed_modifier, 0, attack_radius).walking_in_range() }
    }
}

impl<C: RangedZombieView> Goal<C> for RangedZombieRangedAttackGoal {
    fn debug_name(&self) -> &'static str {
        "RangedZombieRangedAttackGoal"
    }

    fn flags(&self) -> Flags {
        Goal::<C>::flags(&self.ranged)
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        Goal::<C>::can_use(&mut self.ranged, mob) && mob.should_do_ranged_attack()
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        (self.can_use(mob) || self.ranged.target_alive(mob) && !mob.navigation_done()) && mob.should_do_ranged_attack()
    }

    fn start(&mut self, mob: &mut C) {
        Goal::<C>::start(&mut self.ranged, mob);
        mob.set_aggressive(true);
        mob.set_ranged(true);
    }

    fn stop(&mut self, mob: &mut C) {
        Goal::<C>::stop(&mut self.ranged, mob);
        mob.set_aggressive(false);
        mob.set_ranged(false);
    }

    fn requires_update_every_tick(&self) -> bool {
        true
    }

    fn tick(&mut self, mob: &mut C) {
        self.ranged.set_intervals(mob.ranged_attack_intervals());
        Goal::<C>::tick(&mut self.ranged, mob);
    }
}
