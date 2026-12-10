use calcite_random::RandomSource;

use crate::combat::CombatView;
use crate::flags::{Flag, Flags};
use crate::mob::Glimpse;
use crate::goals::random_pos::within_home;
use crate::selector::{Goal, adjusted_tick_delay};

const CAN_USE_COOLDOWN: i64 = 20;
const LOOK_SPEED: f32 = 30.0;
const ATTACK_INTERVAL: i32 = 20;
const REPATH_MIN: i32 = 4;
const REPATH_SPREAD: i32 = 7;
const REPATH_CHANCE: f32 = 0.05;
const FAR: f64 = 1024.0;
const NEAR: f64 = 256.0;
const FAR_DELAY: i32 = 10;
const NEAR_DELAY: i32 = 5;
const UNREACHABLE_DELAY: i32 = 15;
const ARM_RAISE_TICKS: i32 = 5;
const WARNING_TICKS: i32 = 10;
const WARNING_REACH: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Strike {
    Swing,
    Bite,
    Rear,
}

pub struct MeleeAttackGoal {
    speed: f64,
    following_even_if_not_seen: bool,
    pathed_target: [f64; 3],
    ticks_until_next_path_recalculation: i32,
    ticks_until_next_attack: i32,
    last_can_use_check: i64,
    raise_arm_ticks: Option<i32>,
    weapon: bool,
    strike: Strike,
    attack_interval: i32,
    ranged_zombie: bool,
}

impl MeleeAttackGoal {
    pub fn new(speed: f64, following_even_if_not_seen: bool) -> MeleeAttackGoal {
        MeleeAttackGoal {
            speed,
            following_even_if_not_seen,
            pathed_target: [0.0; 3],
            ticks_until_next_path_recalculation: 0,
            ticks_until_next_attack: 0,
            last_can_use_check: 0,
            raise_arm_ticks: None,
            weapon: false,
            strike: Strike::Swing,
            attack_interval: ATTACK_INTERVAL,
            ranged_zombie: false,
        }
    }

    pub fn biting(self) -> MeleeAttackGoal {
        MeleeAttackGoal { strike: Strike::Bite, ..self }
    }

    pub fn rearing(self) -> MeleeAttackGoal {
        MeleeAttackGoal { strike: Strike::Rear, ..self }
    }

    pub fn as_weapon(self) -> MeleeAttackGoal {
        MeleeAttackGoal { weapon: true, ..self }
    }

    pub fn zombie(speed: f64, following_even_if_not_seen: bool) -> MeleeAttackGoal {
        MeleeAttackGoal {
            raise_arm_ticks: Some(0),
            ..MeleeAttackGoal::new(speed, following_even_if_not_seen)
        }
    }

    pub fn ranged_zombie(speed: f64, following_even_if_not_seen: bool, attack_interval: i32) -> MeleeAttackGoal {
        MeleeAttackGoal {
            attack_interval,
            ranged_zombie: true,
            ..MeleeAttackGoal::zombie(speed, following_even_if_not_seen)
        }
    }

    fn attack_interval(&self) -> i32 {
        adjusted_tick_delay(true, self.attack_interval)
    }

    fn check_and_perform_attack<C: CombatView>(&mut self, mob: &mut C, target: i32) {
        let Some(glimpse) = mob.glimpse(target) else {
            return;
        };
        let ready = self.ticks_until_next_attack <= 0;
        if ready && mob.within_melee_range(target) && mob.has_line_of_sight(&glimpse) {
            self.ticks_until_next_attack = self.attack_interval();
            match self.strike {
                Strike::Swing => mob.attack(target),
                Strike::Bite => mob.bite(target),
                Strike::Rear => {
                    mob.hurt_target(target);
                    mob.stand(false);
                }
            }
        } else if self.strike == Strike::Rear {
            self.rear(mob, &glimpse, ready);
        }
    }

    fn rear<C: CombatView>(&mut self, mob: &mut C, target: &Glimpse, ready: bool) {
        let reach = target.size[0] + WARNING_REACH;
        if mob.distance_to_sqr(target.position) >= f64::from(reach * reach) {
            self.ticks_until_next_attack = self.attack_interval();
            mob.stand(false);
            return;
        }
        if ready {
            mob.stand(false);
            self.ticks_until_next_attack = self.attack_interval();
        }
        if self.ticks_until_next_attack <= WARNING_TICKS {
            mob.stand(true);
            mob.warn();
        }
    }

    fn melee_tick<C: CombatView>(&mut self, mob: &mut C) {
        let Some(id) = mob.target() else {
            return;
        };
        let Some(target) = mob.glimpse(id) else {
            return;
        };
        mob.controls().look.set_look_at_with([target.position[0], target.eye_y, target.position[2]], LOOK_SPEED, LOOK_SPEED);
        self.ticks_until_next_path_recalculation = (self.ticks_until_next_path_recalculation - 1).max(0);
        let seen = self.following_even_if_not_seen || mob.has_line_of_sight(&target);
        if seen && self.ticks_until_next_path_recalculation <= 0 && self.target_moved(mob, target.position) {
            self.pathed_target = target.position;
            self.ticks_until_next_path_recalculation = REPATH_MIN + mob.random().next_int_bounded(REPATH_SPREAD);
            let distance = mob.distance_to_sqr(target.position);
            if distance > FAR {
                self.ticks_until_next_path_recalculation += FAR_DELAY;
            } else if distance > NEAR {
                self.ticks_until_next_path_recalculation += NEAR_DELAY;
            }
            if !mob.move_to_entity_within(id, 0, self.speed) {
                self.ticks_until_next_path_recalculation += UNREACHABLE_DELAY;
            }
            self.ticks_until_next_path_recalculation = adjusted_tick_delay(true, self.ticks_until_next_path_recalculation);
        }
        self.ticks_until_next_attack = (self.ticks_until_next_attack - 1).max(0);
        self.check_and_perform_attack(mob, id);
    }

    fn target_moved<C: CombatView>(&self, mob: &mut C, position: [f64; 3]) -> bool {
        let [x, y, z] = self.pathed_target;
        if x == 0.0 && y == 0.0 && z == 0.0 {
            return true;
        }
        let (dx, dy, dz) = (position[0] - x, position[1] - y, position[2] - z);
        let distance = dx * dx + dy * dy + dz * dz;
        distance >= 1.0 || mob.random().next_float() < REPATH_CHANCE
    }
}

impl<C: CombatView> Goal<C> for MeleeAttackGoal {
    fn debug_name(&self) -> &'static str {
        match self.strike {
            Strike::Rear => "PolarBearMeleeAttackGoal",
            _ if self.weapon => "",
            _ if self.ranged_zombie => "RangedZombieMeleeAttackGoal",
            _ if self.raise_arm_ticks.is_some() => "ZombieAttackGoal",
            _ => "MeleeAttackGoal",
        }
    }

    fn flags(&self) -> Flags {
        Flags::of(&[Flag::Move, Flag::Look])
    }

    fn weapon_goal(&self) -> bool {
        self.weapon
    }

    fn can_use(&mut self, mob: &mut C) -> bool {
        let time = mob.game_time();
        if time - self.last_can_use_check < CAN_USE_COOLDOWN {
            return false;
        }
        self.last_can_use_check = time;
        let Some(id) = mob.target() else {
            return false;
        };
        if !mob.combatant(id).is_some_and(|target| target.glimpse.alive) {
            return false;
        }
        mob.create_path_to(id) || mob.within_melee_range(id)
    }

    fn can_continue_to_use(&mut self, mob: &mut C) -> bool {
        let Some(target) = mob.target().and_then(|id| mob.combatant(id)) else {
            return false;
        };
        if !target.glimpse.alive {
            return false;
        }
        if !self.following_even_if_not_seen {
            return !mob.navigation_done();
        }
        within_home(mob, target.block()) && !(target.player && target.creative_or_spectator)
    }

    fn start(&mut self, mob: &mut C) {
        mob.follow_created_path(self.speed);
        mob.set_aggressive(true);
        self.ticks_until_next_path_recalculation = 0;
        self.ticks_until_next_attack = 0;
        if self.raise_arm_ticks.is_some() {
            self.raise_arm_ticks = Some(0);
        }
        if self.weapon {
            mob.set_aggressive(true);
        }
    }

    fn stop(&mut self, mob: &mut C) {
        if self.strike == Strike::Rear {
            mob.stand(false);
        }
        let creative_or_spectator = mob
            .target()
            .and_then(|id| mob.combatant(id))
            .is_some_and(|target| target.player && target.creative_or_spectator);
        if creative_or_spectator {
            mob.set_target(None);
        }
        mob.set_aggressive(false);
        mob.stop_navigation();
        if self.raise_arm_ticks.is_some() || self.weapon {
            mob.set_aggressive(false);
        }
    }

    fn requires_update_every_tick(&self) -> bool {
        true
    }

    fn tick(&mut self, mob: &mut C) {
        self.melee_tick(mob);
        let half_interval = self.attack_interval() / 2;
        let Some(raised) = &mut self.raise_arm_ticks else {
            return;
        };
        *raised += 1;
        let aggressive = *raised >= ARM_RAISE_TICKS && self.ticks_until_next_attack < half_interval;
        mob.set_aggressive(aggressive);
    }
}
