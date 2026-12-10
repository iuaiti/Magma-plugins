use calcite_data::entity_data_ids::SNOW_GOLEM_DATA_PUMPKIN_ID;
use calcite_items::ItemStack;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;

use super::super::conversion::{Shearing, Shorn};
use super::super::interact::{Held, Interacted, Interactor, Swing, held_is, sheared_by};
use super::super::voice::sound_id;
use super::super::{MobKind, state};
use super::Golem;
use crate::game::entities::data::SynchedData;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::{Effect, Heard};
use crate::game::play::body::Footstep;
use crate::game::sounds::PLAYERS;

const PUMPKIN: u8 = 16;
const SAVE_KEY: &str = "Pumpkin";
const SHEARS: &str = "minecraft:shears";
const SHEAR_SOUND: &str = "minecraft:entity.snow_golem.shear";
const SHEARING_TABLE: &str = "minecraft:shearing/snow_golem";

pub fn has_pumpkin(data: &SynchedData) -> bool {
    data.byte(SNOW_GOLEM_DATA_PUMPKIN_ID) & PUMPKIN != 0
}

fn set_pumpkin(data: &mut SynchedData, pumpkin: bool) {
    let flags = data.byte(SNOW_GOLEM_DATA_PUMPKIN_ID);
    let flags = if pumpkin { flags | PUMPKIN } else { flags & !PUMPKIN };
    data.set(SNOW_GOLEM_DATA_PUMPKIN_ID, EntityValue::Byte(flags));
}

pub fn save(data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
    put(SAVE_KEY, Tag::Byte(i8::from(has_pumpkin(data))));
}

pub fn load(tag: &Compound, data: &mut SynchedData) {
    set_pumpkin(data, tag.boolean(SAVE_KEY).unwrap_or(true));
}

fn snow_golem(entity: &Entity) -> bool {
    matches!(state(entity).map(|mob| &mob.kind), Some(MobKind::Golem(Golem::Snow)))
}

pub fn ready_for_shearing(entity: &Entity) -> bool {
    snow_golem(entity) && has_pumpkin(&entity.data)
}

pub fn shear_with(entity: &Entity, player: &Interactor) -> Option<Interacted> {
    if !held_is(player.held, SHEARS) || !ready_for_shearing(entity) {
        return None;
    }
    Some(Interacted {
        swing: Some(Swing::Predicted),
        held: Held::Worn,
        effects: shear_effects(entity, PLAYERS, player.held).into_iter().chain([sheared_by(entity, player)]).collect(),
    })
}

pub fn shear_effects(entity: &Entity, source: i32, tool: &ItemStack) -> Vec<Effect> {
    let sound = Footstep { sound: sound_id(SHEAR_SOUND).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
    let heard = Heard { sound, source, entity: true, except: None };
    let eye_height = f64::from(entity.size().eye_height);
    let shearing = Shearing { table: SHEARING_TABLE, tool: tool.clone(), shorn: Shorn::Dropped(eye_height) };
    vec![Effect::Heard(heard), Effect::Shear(Box::new(shearing))]
}

pub fn mark_sheared(entity: &mut Entity) {
    if snow_golem(entity) {
        set_pumpkin(&mut entity.data, false);
    }
}
