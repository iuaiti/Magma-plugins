use super::super::entity::Entity;
use super::super::tick::Effect;
use super::spring::elastic_pull;
use calcite_ai::PlayerGlimpse;

use super::super::Entities;
use super::{Holder, alive, elastic_distance, known_movement, snap_distance, supports_quad};
use crate::world::World;
use crate::game::play::body::{Footstep, Place};
use crate::game::sounds::{NEUTRAL, sound_id};

const BREAK_SOUND: &str = "minecraft:item.lead.break";
const AFFECTING_OFFSET: f32 = 0.500_001;
const GROUND_FRICTION: f32 = 0.91;
const AIR_FRICTION: f32 = 0.91;
const LIQUID_FRICTION: f32 = 0.8;
const PULLED_FALL: f64 = 1.0;
const PULLED_FALL_SPEED: f64 = -0.5;

#[derive(Clone, Copy, Debug)]
pub struct Unleashed {
    pub holder: i32,
    pub lead_at: Option<[f64; 3]>,
    pub packet: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Dropped,
    TooFar,
    Pulled,
    Close,
}

pub struct Leashed {
    pub me: Holder,
    pub known: [f64; 3],
    pub present: bool,
    pub entity_drops: bool,
    pub snap: f64,
    pub elastic: f64,
    pub quad: bool,
    pub notified: Option<i32>,
}

pub fn tick_leash(entity: &mut Entity, leashed: &Leashed, holder: Option<Holder>, place: &Place, effects: &mut Vec<Effect>) -> Option<(Reach, Holder)> {
    let leash = entity.leash?;
    leash.holder()?;
    let Some(holder) = holder.filter(|holder| leashed.present && holder.present) else {
        effects.extend(super::drop_leash(entity, true, leashed.entity_drops).map(Effect::Unleashed));
        return Some((Reach::Dropped, leashed.me));
    };
    effects.extend(leashed.notified.map(Effect::NotifyLeashHolder));
    let distance = distance(leashed.me.center(), holder.center());
    let mut momentum = leash.angular_momentum;
    let reach = if distance > leashed.snap {
        let sound = Footstep { sound: sound_id(BREAK_SOUND).into(), volume: 1.0, pitch: 1.0, position: holder.position };
        effects.push(Effect::Sound(sound, NEUTRAL));
        effects.extend(super::drop_leash(entity, true, true).map(Effect::Unleashed));
        Reach::TooFar
    } else if distance > leashed.elastic - f64::from(holder.size.width) - f64::from(leashed.me.size.width)
        && let Some(pull) = elastic_pull(&leashed.me, leashed.known, &holder, (leashed.elastic, leashed.quad && holder.quad))
    {
        momentum += pull.spin;
        entity.body.delta = [0, 1, 2].map(|axis| entity.body.delta[axis] + pull.impulse[axis]);
        if entity.body.delta[1] > PULLED_FALL_SPEED && entity.body.fall_distance > PULLED_FALL {
            entity.body.fall_distance = PULLED_FALL;
        }
        Reach::Pulled
    } else {
        Reach::Close
    };
    entity.body.rotation[0] = (f64::from(entity.body.rotation[0]) - momentum) as f32;
    momentum *= f64::from(angular_friction(entity, place));
    if let Some(leash) = entity.leash.as_mut() {
        leash.angular_momentum = momentum;
    }
    Some((reach, holder))
}

fn angular_friction(entity: &Entity, place: &Place) -> f32 {
    if entity.body.on_ground {
        let below = entity.body.on_pos_below(place, AFFECTING_OFFSET);
        place.world.block_state(place.level, below).friction() * GROUND_FRICTION
    } else if entity.in_water() || entity.in_lava() {
        LIQUID_FRICTION
    } else {
        AIR_FRICTION
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [x, y, z] = [0, 1, 2].map(|axis| b[axis] - a[axis]);
    (x * x + y * y + z * z).sqrt()
}

pub struct Around<'a> {
    pub store: &'a Entities,
    pub players: &'a [PlayerGlimpse],
    pub world: &'a World,
    pub level: usize,
    pub entity_drops: bool,
}

pub fn tick_held(entity: &mut Entity, around: &Around, effects: &mut Vec<Effect>) -> Option<(Reach, Holder)> {
    let leash = entity.leash?;
    let known = known_movement(entity, around.players);
    let still = super::super::mob::state(entity).is_some() && super::super::mob::no_ai(&entity.data);
    let me = Holder {
        position: entity.body.position,
        size: entity.size(),
        y_rot: entity.body.rotation[0],
        movement: if still { [0.0; 3] } else { known },
        present: alive(entity),
        quad: false,
    };
    let holder = leash.holder().and_then(|id| Holder::find(id, around.store, around.players));
    let quad = supports_quad(entity);
    let notified = leash.holder().filter(|id| quad && around.store.get(*id).is_some_and(super::super::mob::is_happy_ghast));
    let leashed = Leashed {
        me,
        known,
        present: me.present,
        entity_drops: around.entity_drops,
        snap: snap_distance(entity),
        elastic: elastic_distance(entity),
        quad,
        notified,
    };
    let place = Place { world: around.world, level: around.level, size: me.size };
    tick_leash(entity, &leashed, holder, &place, effects)
}
