use calcite_data::tags;
use calcite_physics::HitResult;
use calcite_random::RandomSource;

use super::flight::{Hit, Struck};
use super::state;
use crate::game::entities::tick::{Effect, Heard};
use crate::game::play::body::Footstep;
use crate::game::sounds::sound_id;
use crate::game::entities::{Behavior, Entity, Member};

const ENTITY_TAGS: &str = "minecraft:entity_type";
const REDIRECTABLE: &str = "minecraft:redirectable_projectile";
const DEFLECTS: &str = "minecraft:deflects_projectiles";
const BREEZE: &str = "minecraft:breeze";
const DEFLECT_SOUND: &str = "minecraft:entity.breeze.deflect";
const DEFLECT_VOLUME: f32 = 1.0;
const DEFLECT_PITCH: f32 = 1.0;
const TURN: f32 = 170.0;
const TURN_SPREAD: f32 = 20.0;
const REVERSE_SCALE: f64 = 0.5;
const ATTACKED_ACCELERATION: f64 = 0.1;
pub const WIND_CHARGE_NO_DEFLECT_TICKS: i32 = 5;

pub struct NewOwner {
    pub uuid: Option<u128>,
    pub id: Option<i32>,
}

pub fn redirectable(kind: usize) -> bool {
    in_tag(REDIRECTABLE, kind)
}

pub fn redirected_entity(hit: &Hit<Member>) -> Option<i32> {
    match hit {
        HitResult::Entity(hit) if redirectable(hit.entity.kind) => match hit.entity.target {
            Member::Entity(id) => Some(id),
            Member::Player(_) => None,
        },
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deflector {
    Breeze,
    Plain,
}

fn in_tag(tag: &str, kind: usize) -> bool {
    tags().get(ENTITY_TAGS, tag).is_some_and(|types| types.contains(&(kind as u32)))
}

fn deflector(entity: &Entity, struck: usize) -> Option<Deflector> {
    if !in_tag(DEFLECTS, struck) {
        return None;
    }
    if calcite_data::entity_type_id(BREEZE) != Some(struck) {
        return Some(Deflector::Plain);
    }
    let wind_charge = matches!(&entity.behavior, Behavior::Projectile(projectile) if projectile.throwable.wind_charge());
    (!wind_charge).then_some(Deflector::Breeze)
}

fn last_deflected_by(behavior: &mut Behavior) -> Option<&mut Option<Member>> {
    match behavior {
        Behavior::Projectile(projectile) => Some(&mut projectile.last_deflected_by),
        Behavior::Arrow(arrow) => Some(&mut arrow.last_deflected_by),
        Behavior::Hook(hook) => Some(&mut hook.last_deflected_by),
        _ => None,
    }
}

pub fn deflected(entity: &mut Entity, struck: &Struck<Member>) -> Option<Vec<Effect>> {
    let deflector = deflector(entity, struck.kind)?;
    let mut effects = Vec::new();
    if last_deflected_by(&mut entity.behavior).is_some_and(|last| *last == Some(struck.target)) {
        return Some(effects);
    }
    if let (Deflector::Breeze, Member::Entity(id)) = (deflector, struck.target) {
        effects.push(Effect::DeflectedBy(id));
    }
    deflect_back(entity, [1.0; 3]);
    if let Behavior::Projectile(projectile) = &mut entity.behavior
        && projectile.throwable.accelerates()
    {
        projectile.acceleration *= REVERSE_SCALE;
    }
    if let Some(last) = last_deflected_by(&mut entity.behavior) {
        *last = Some(struck.target);
    }
    Some(effects)
}

pub fn deflect_back(entity: &mut Entity, power: [f64; 3]) {
    let turn = TURN + entity.random.next_float() * TURN_SPREAD;
    entity.body.delta = std::array::from_fn(|axis| entity.body.delta[axis] * (-power[axis] * REVERSE_SCALE));
    entity.body.rotation[0] += turn;
    entity.body.needs_sync = true;
}

pub fn aim_deflect(entity: &mut Entity, look: Option<[f64; 3]>, owner: NewOwner) -> bool {
    if !matches!(entity.behavior, Behavior::Projectile(_)) || state(entity).no_deflect_ticks > 0 {
        return false;
    }
    if let Some(look) = look {
        entity.body.delta = look;
        entity.body.needs_sync = true;
    }
    set_owner(entity, owner);
    let projectile = state(entity);
    if projectile.throwable.accelerates() {
        projectile.acceleration = ATTACKED_ACCELERATION;
    }
    true
}

pub fn set_owner(entity: &mut Entity, owner: NewOwner) {
    let projectile = state(entity);
    projectile.owner = owner.uuid;
    projectile.owner_id = owner.id;
}

pub fn count_down(entity: &mut Entity) {
    let projectile = state(entity);
    if projectile.no_deflect_ticks > 0 {
        projectile.no_deflect_ticks -= 1;
    }
}

impl crate::game::Game {
    pub(in crate::game::entities) fn play_deflect(&self, level: usize, deflector: i32) {
        let Some(entity) = self.entities[level].get(deflector) else {
            return;
        };
        let sound = Footstep { sound: sound_id(DEFLECT_SOUND).into(), volume: DEFLECT_VOLUME, pitch: DEFLECT_PITCH, position: entity.body.position };
        let heard = Heard { sound, source: crate::game::entities::landing::sound_source(entity), entity: true, except: None };
        self.play_heard(level, deflector, &heard);
    }
}
