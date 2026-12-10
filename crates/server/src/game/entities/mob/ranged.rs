use calcite_ai::RangedAttackMob;

use super::hostile::{Hostile, shoot_arrow};
use super::view::MobCtx;

impl RangedAttackMob for MobCtx<'_> {
    fn perform_ranged_attack(&mut self, target: i32, power: f32) {
        if matches!(self.hostile.as_deref(), Some(Hostile::Skeleton(_))) || self.raider.as_deref().is_some_and(super::raider::Raider::illusioner) {
            shoot_arrow(self, target, power);
        }
        if self.steed.as_ref().is_some_and(|steed| steed.breed.llama()) {
            self.spit(target);
        }
        if matches!(self.nether, Some(super::nether::NetherCtx::Piglin(_))) {
            self.shoot_crossbow();
        }
        if self.raider.as_deref().is_some_and(super::raider::Raider::pillager) {
            self.shoot_crossbow();
        }
        if self.raider.as_deref().is_some_and(|raider| raider.witch().is_some()) {
            self.effects.push(crate::game::entities::tick::Effect::WitchThrow(target));
        }
        if self.zombie.as_deref().is_some_and(super::zombie::Zombie::drowned) {
            super::drowned::throw_trident(self, target);
        }
        if self.zombie.as_deref().is_some_and(super::zombie::Zombie::frostbite) {
            super::frostbite::throw_ice_ball(self, target);
        }
        if matches!(self.hostile.as_deref(), Some(Hostile::Wither(_))) {
            self.wither_ranged_attack(target);
        }
        if matches!(self.golem, Some(super::golem::GolemCtx::Snow)) {
            super::golem::perform_ranged_attack(self, target);
        }
    }
}
