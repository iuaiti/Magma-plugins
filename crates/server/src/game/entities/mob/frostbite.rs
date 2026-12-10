use calcite_ai::{CombatView, MobView, RangedZombieView};
use calcite_items::EquipmentSlot;
use calcite_random::RandomSource;

use super::equipment::MobEquipment;
use super::view::MobCtx;
use super::{MobKind, MobState, held_is, sound_id};
use crate::game::entities::data::SILENT;
use crate::game::entities::default_stack;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

pub const ICE_BALL: &str = "minecraft:ice_ball";
const THROW_SOUND: &str = "minecraft:entity.frostbite.throw";
const THROW_PITCH: f32 = 0.4;
const THROW_PITCH_SPREAD: f32 = 0.4;
const THROW_PITCH_BASE: f32 = 0.8;
const ICE_BALL_CHANCE: f64 = 0.75;
const MAX_RANGED_DISTANCE: f32 = 16.0;
const MELEE_MODE_DISTANCE_SQR: f64 = 9.0;
const RANGED_MODE_DISTANCE_SQR: f64 = 25.0;
const TICKS_PER_SECOND: f32 = 20.0;
const EASY: u8 = 1;
const HARD: u8 = 3;
const NORMAL_INTERVALS: [f32; 2] = [1.0, 2.0];
const EASY_INTERVALS: [f32; 2] = [3.0, 3.0];
const HARD_INTERVALS: [f32; 2] = [0.75, 1.5];
const HOSTILE: i32 = super::monster::HOSTILE;

pub fn ice_ball_in(equipment: &MobEquipment) -> bool {
    equipment.get(EquipmentSlot::MainHand).is_some_and(|stack| held_is(stack, ICE_BALL))
}

pub fn populate_equipment(mob: &mut MobState, random: &mut impl RandomSource) {
    if f64::from(random.next_float()) > ICE_BALL_CHANCE {
        mob.equipment.set(EquipmentSlot::MainHand, default_stack(ICE_BALL));
    }
}

pub fn is_frostbite(kind: &MobKind) -> bool {
    matches!(kind, MobKind::Zombie(zombie) if zombie.frostbite())
}

pub fn throw_ice_ball(ctx: &mut MobCtx<'_>, target: i32) {
    ctx.effects.push(Effect::ThrowIceBall(target, ctx.me.body.position));
    let pitch = THROW_PITCH / (ctx.random.next_float() * THROW_PITCH_SPREAD + THROW_PITCH_BASE);
    if !ctx.data.boolean(SILENT) {
        let step = Footstep { sound: sound_id(THROW_SOUND).into(), volume: 1.0, pitch, position: ctx.me.body.position };
        ctx.effects.push(Effect::Sound(step, HOSTILE));
    }
    ctx.swing_main_hand();
}

fn intervals(difficulty: u8) -> [f32; 2] {
    match difficulty {
        EASY => EASY_INTERVALS,
        HARD => HARD_INTERVALS,
        _ => NORMAL_INTERVALS,
    }
}

impl RangedZombieView for MobCtx<'_> {
    fn should_do_ranged_attack(&mut self) -> bool {
        if !ice_ball_in(self.equipment) {
            return false;
        }
        let Some(target) = CombatView::target(self).and_then(|id| self.combatant(id)).filter(|target| target.glimpse.alive) else {
            return false;
        };
        let distance = self.distance_to_sqr(target.glimpse.position);
        if distance > f64::from(MAX_RANGED_DISTANCE * MAX_RANGED_DISTANCE) {
            return false;
        }
        let ranged = self.zombie.as_deref().is_some_and(|zombie| zombie.ranged);
        if distance >= if ranged { MELEE_MODE_DISTANCE_SQR } else { RANGED_MODE_DISTANCE_SQR } {
            return true;
        }
        if self.within_melee_range(target.glimpse.id) {
            return false;
        }
        let block = target.glimpse.position.map(|value| value.floor() as i32);
        let reaches = match self.navigation.path.path() {
            Some(path) => Some((path.target(), path.can_reach())),
            None => self
                .navigate_own(|navigation, view, cache, walker| navigation.create_path_to_entity(view, Some(cache), walker, block, 0))
                .map(|path| (path.target(), path.can_reach())),
        };
        reaches.is_some_and(|(end, can_reach)| end == block && !can_reach)
    }

    fn set_ranged(&mut self, ranged: bool) {
        if let Some(zombie) = self.zombie.as_deref_mut() {
            zombie.ranged = ranged;
        }
    }

    fn ranged_attack_intervals(&self) -> [i32; 2] {
        intervals(self.me.world.difficulty).map(|seconds| (TICKS_PER_SECOND * seconds) as i32)
    }
}
