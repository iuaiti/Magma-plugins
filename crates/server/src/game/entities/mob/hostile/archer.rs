use calcite_ai::{ArcherView, Glimpse, Hand, SunView};
use calcite_items::EquipmentSlot;
use calcite_random::RandomSource;

use super::super::hands::hand_slot;
use super::super::view::MobCtx;
use super::super::voice::sound_id;
use super::Hostile;
use super::skeleton::{Skeleton, is_bow};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const SHOOT_SOUND: &str = "minecraft:entity.skeleton.shoot";
const PITCH_SPREAD: f32 = 0.4;
const PITCH_BASE: f32 = 0.8;
const HOSTILE: i32 = super::super::monster::HOSTILE;

pub struct Shot {
    pub target: i32,
    pub power: f32,
    pub hand: EquipmentSlot,
    pub arrow_effect: Option<(usize, i32)>,
    pub burning: bool,
    pub from: [f64; 3],
}

impl MobCtx<'_> {
    fn skeleton(&self) -> Option<&Skeleton> {
        match self.hostile.as_deref() {
            Some(Hostile::Skeleton(skeleton)) => Some(skeleton),
            _ => None,
        }
    }

    fn bow_slot(&self) -> EquipmentSlot {
        hand_slot(ArcherView::bow_hand(self))
    }
}

pub fn shoot_arrow(ctx: &mut MobCtx<'_>, target: i32, power: f32) {
    let (arrow_effect, burning) = ctx.skeleton().map_or((None, false), |skeleton| (skeleton.arrow_effect(), skeleton.hit_effect().is_some()));
    let hand = ctx.bow_slot();
    ctx.effects.push(Effect::Shoot(Box::new(Shot { target, power, hand, arrow_effect, burning, from: ctx.me.body.position })));
    let pitch = 1.0 / (ctx.random.next_float() * PITCH_SPREAD + PITCH_BASE);
    if !ctx.data.boolean(crate::game::entities::data::SILENT) {
        let step = Footstep { sound: sound_id(SHOOT_SOUND).into(), volume: 1.0, pitch, position: ctx.me.body.position };
        ctx.effects.push(Effect::Sound(step, HOSTILE));
    }
}

impl ArcherView for MobCtx<'_> {
    fn holding_bow(&self) -> bool {
        is_bow(self.equipment.get(EquipmentSlot::MainHand)) || is_bow(self.equipment.get(EquipmentSlot::OffHand))
    }

    fn bow_hand(&self) -> Hand {
        if is_bow(self.equipment.get(EquipmentSlot::MainHand)) { Hand::Main } else { Hand::Off }
    }

    fn bow_interval(&self) -> i32 {
        if self.raider.as_deref().is_some_and(super::super::raider::Raider::illusioner) {
            return super::super::raider::ILLUSIONER_BOW_INTERVAL;
        }
        self.skeleton().map_or(0, |skeleton| skeleton.bow_interval(self.me.world.difficulty))
    }

    fn vehicle_look_at(&mut self, target: &Glimpse) {
        if let Some(reins) = self.reins.as_deref() {
            self.effects.push(Effect::VehicleLookAt(reins.vehicle, *target));
        }
    }
}

impl SunView for MobCtx<'_> {
    fn head_empty(&self) -> bool {
        self.equipment.get(EquipmentSlot::Head).is_none()
    }

    fn set_avoid_sun(&mut self, avoid: bool) {
        self.navigation.path.set_avoid_sun(avoid);
    }

    fn can_see_sky(&self, block: [i32; 3]) -> bool {
        self.me.world.levels[self.me.level].can_see_sky(block)
    }
}
