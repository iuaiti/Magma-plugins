use calcite_data::entity_data_ids::{THROWN_TRIDENT_ID_FOIL, THROWN_TRIDENT_ID_LOYALTY};
use calcite_items::{ItemStack, Value};
use calcite_protocol::play::EntityValue;

use super::{Pickup, state, state_of};
use crate::game::enchanted::{entity_scene, weapon_value};
use crate::game::enchanted_conditions::entity_checks;
use crate::game::entities::{Behavior, Entity};
use crate::game::entities::loot_facts::plain_facts;
use crate::world::Level;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::sound_id;

const RETURN_ACCELERATION: &str = "minecraft:trident_return_acceleration";
const LOYALTY: u8 = THROWN_TRIDENT_ID_LOYALTY;
const FOIL: u8 = THROWN_TRIDENT_ID_FOIL;
const GLINT: &str = "minecraft:enchantment_glint_override";
const RETURN_SOUND: &str = "minecraft:item.trident.return";
const RETURN_VOLUME: f32 = 10.0;
const NEUTRAL: i32 = 6;
const DEALT_AFTER_GROUND_TICKS: i32 = 4;
const RETURN_LIFT: f64 = 0.015;
const RETURN_PULL: f64 = 0.05;
const RETURN_KEEP: f64 = 0.95;
const NEAR_OWNER: f64 = 1.0;
const DROP_LIFT: f64 = 0.1;
const MAX_LOYALTY: i32 = 127;
const NORMALIZE_EPSILON: f64 = 1.0e-5;

pub struct Anchor {
    pub eye: [f64; 3],
    pub width: f32,
    pub player: bool,
    pub acceptable: bool,
}

fn has_foil(item: &ItemStack) -> bool {
    match item.component(GLINT) {
        Some(Value::Bool(glint)) => *glint,
        _ => item.is_enchanted(),
    }
}

pub fn settle_loyalty(entity: &mut Entity, place: &Level) {
    let Behavior::Arrow(arrow) = &mut entity.behavior else {
        return;
    };
    if !std::mem::take(&mut arrow.loyalty_unsettled) {
        return;
    }
    let item = arrow.item.clone();
    let facts = calcite_data::reads_loot(&item.enchantments(), RETURN_ACCELERATION).then(|| plain_facts(entity));
    let scene = entity_scene(entity.kind);
    let mut filter = entity_checks(place, (facts, entity.body.position), &mut entity.random);
    let loyalty = (weapon_value(&item, RETURN_ACCELERATION, &scene, &mut filter, 0.0) as i32).clamp(0, MAX_LOYALTY);
    entity.data.set(LOYALTY, EntityValue::Byte(loyalty as u8));
}

pub fn set_foil(data: &mut SynchedData, item: &ItemStack) {
    data.set(FOIL, EntityValue::Bool(has_foil(item)));
}

pub fn loyalty(data: &SynchedData) -> u8 {
    match data.get(LOYALTY) {
        EntityValue::Byte(value) => *value,
        _ => 0,
    }
}

fn normalized([x, y, z]: [f64; 3]) -> [f64; 3] {
    let length = (x * x + y * y + z * z).sqrt();
    if length < NORMALIZE_EPSILON { [0.0; 3] } else { [x / length, y / length, z / length] }
}

pub fn returns(entity: &mut Entity, anchor: Option<&Anchor>, effects: &mut Vec<Effect>) -> bool {
    let arrow = state(entity);
    if arrow.in_ground_time > DEALT_AFTER_GROUND_TICKS {
        arrow.dealt_damage = true;
    }
    let loyalty = loyalty(&entity.data);
    let Some(anchor) = anchor.filter(|_| loyalty > 0 && (state_of(entity).dealt_damage || entity.no_physics)) else {
        return true;
    };
    let position = entity.body.position;
    if !anchor.acceptable {
        if state_of(entity).pickup == Pickup::Allowed {
            effects.push(Effect::DropAt(state_of(entity).item.clone(), [position[0], position[1] + DROP_LIFT, position[2]]));
        }
        effects.push(Effect::Discard);
        return false;
    }
    let gap: [f64; 3] = std::array::from_fn(|axis| anchor.eye[axis] - position[axis]);
    if !anchor.player && (gap[0] * gap[0] + gap[1] * gap[1] + gap[2] * gap[2]).sqrt() < f64::from(anchor.width) + NEAR_OWNER {
        effects.push(Effect::Discard);
        return false;
    }
    super::set_no_physics(entity);
    let loyalty = f64::from(loyalty);
    entity.body.position[1] += gap[1] * RETURN_LIFT * loyalty;
    let pull = normalized(gap).map(|axis| axis * RETURN_PULL * loyalty);
    entity.body.delta = std::array::from_fn(|axis| entity.body.delta[axis] * RETURN_KEEP + pull[axis]);
    if state_of(entity).return_ticks == 0 && !entity.data.boolean(SILENT) {
        effects.push(Effect::Sound(Footstep { sound: sound_id(RETURN_SOUND).into(), volume: RETURN_VOLUME, pitch: 1.0, position: entity.body.position }, NEUTRAL));
    }
    state(entity).return_ticks += 1;
    true
}
