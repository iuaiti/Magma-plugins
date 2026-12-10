use calcite_ai::{CaravanView, Caravaner, SpitterView, TraderGuardView};
use calcite_random::RandomSource;

use super::super::view::{MobCtx, entity_glimpse};
use super::{LLAMA, TRADER_LLAMA, equine};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};

const SPIT_SOUND: &str = "minecraft:entity.llama.spit";
const SPIT_VOLUME: f32 = 1.0;
const SPIT_PITCH_SPREAD: f32 = 0.2;
const WANDERING_TRADER: &str = "minecraft:wandering_trader";
const SIDE_REACH: f32 = 1.0;
const SIDE_SHARE: f64 = 0.5;
const EYE_DROP: f32 = 0.1;

pub struct Spit {
    pub target: i32,
    pub from: [f64; 3],
    pub origin: [f64; 3],
}

fn spit_origin(position: [f64; 3], width: f32, eye_height: f32, y_body_rot: f32) -> [f64; 3] {
    let radians = y_body_rot * calcite_java::mth::DEG_TO_RAD;
    let reach = f64::from(width + SIDE_REACH) * SIDE_SHARE;
    let x = position[0] - reach * f64::from(calcite_java::mth::sin(f64::from(radians)));
    let z = position[2] + reach * f64::from(calcite_java::mth::cos(f64::from(radians)));
    [x, position[1] + f64::from(eye_height) - f64::from(EYE_DROP), z]
}

fn is_llama(entity: &Entity) -> bool {
    let name = entity.definition().name;
    name == LLAMA || name == TRADER_LLAMA
}

fn caravaner(entity: &Entity) -> Option<Caravaner> {
    let pack = &equine(entity)?.pack;
    Some(Caravaner { glimpse: entity_glimpse(entity), head: pack.caravan_head, has_tail: pack.caravan_tail.is_some(), leashed: entity.leash.is_some() })
}

pub fn is_wandering_trader(entity: &Entity) -> bool {
    entity.definition().name == WANDERING_TRADER
}

pub fn trader_despawn_delay(trader: &Entity) -> Option<i32> {
    super::super::wandering_trader::trader_of(trader).map(|trader| trader.despawn_delay)
}

impl MobCtx<'_> {
    fn pack(&mut self) -> &mut super::Pack {
        self.steed.as_mut().map(|steed| &mut *steed.pack).expect("only llamas join caravans")
    }

    fn pack_ref(&self) -> &super::Pack {
        self.steed.as_ref().map(|steed| &*steed.pack).expect("only llamas join caravans")
    }

    fn leash_holder(&self) -> Option<&Entity> {
        self.leash.as_deref().and_then(crate::game::entities::leash::Leash::holder).and_then(|id| self.store.get(id))
    }

    pub fn spit(&mut self, target: i32) {
        let from = self.me.body.position;
        let origin = spit_origin(from, self.me.size.width, self.me.size.eye_height, self.me.living.y_body_rot);
        self.effects.push(Effect::Spit(Box::new(Spit { target, from, origin })));
        if !self.data.boolean(SILENT) {
            let pitch = 1.0 + (self.random.next_float() - self.random.next_float()) * SPIT_PITCH_SPREAD;
            let step = Footstep { sound: sound_id(SPIT_SOUND).into(), volume: SPIT_VOLUME, pitch, position: self.me.body.position };
            self.effects.push(Effect::Sound(step, NEUTRAL));
        }
        self.pack().did_spit = true;
    }
}

impl CaravanView for MobCtx<'_> {
    fn llamas_nearby(&self, inflate: [f64; 3]) -> Vec<Caravaner> {
        let area = self.nearby_box(inflate);
        self.store.search(&area).into_iter().filter_map(|id| self.store.get(id)).filter(|entity| is_llama(entity)).filter_map(caravaner).collect()
    }

    fn caravaner(&self, id: i32) -> Option<Caravaner> {
        self.store.get(id).filter(|entity| is_llama(entity)).and_then(caravaner)
    }

    fn caravan_head(&self) -> Option<i32> {
        self.pack_ref().caravan_head
    }

    fn join_caravan(&mut self, head: i32) {
        self.pack().caravan_head = Some(head);
        let id = self.id;
        self.effects.push(Effect::CaravanTail(head, Some(id)));
    }

    fn leave_caravan(&mut self) {
        if let Some(head) = self.pack().caravan_head.take() {
            self.effects.push(Effect::CaravanTail(head, None));
        }
    }

    fn leashed_to_fence(&self) -> bool {
        self.leash_holder().is_some_and(|holder| matches!(holder.behavior, Behavior::Knot(_)))
    }
}

impl SpitterView for MobCtx<'_> {
    fn take_spit(&mut self) -> bool {
        std::mem::take(&mut self.pack().did_spit)
    }
}

impl TraderGuardView for MobCtx<'_> {
    fn trader_hurt_by(&self) -> Option<Option<(i32, i32)>> {
        let trader = self.leash_holder().filter(|holder| is_wandering_trader(holder))?;
        let hurt_by = super::super::state(trader)?.combat.hurt_by_mob;
        Some(hurt_by.and_then(|hurt_by| Some((hurt_by.id.or_else(|| self.store.entity_with_uuid(hurt_by.uuid))?, hurt_by.time))))
    }
}
