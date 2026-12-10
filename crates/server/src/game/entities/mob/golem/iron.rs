use calcite_data::entity_data_ids::IRON_GOLEM_DATA_FLAGS_ID;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::fauna::Anger;
use super::super::interact::{Held, Interacted, Interactor, Swing, held_is};
use super::super::living::health;
use super::super::voice::sound_id;
use super::super::{MobKind, afflictions, mob_mut, state};
use super::Golem;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const PLAYER_CREATED: u8 = 1;
const SAVE_KEY: &str = "PlayerCreated";
const IRON_INGOT: &str = "minecraft:iron_ingot";
const REPAIR_SOUND: &str = "minecraft:entity.iron_golem.repair";
const REPAIR_AMOUNT: f32 = 25.0;
const REPAIR_PITCH_SPREAD: f32 = 0.2;
const CRACKS: [f32; 3] = [0.75, 0.5, 0.25];
pub const OFFER_TICKS: i32 = 400;
pub const ATTACK_ANIMATION_TICKS: i32 = 10;
pub const OFFER_EVENT: u8 = 11;
pub const WITHDRAW_EVENT: u8 = 34;
pub const ATTACK_EVENT: u8 = 4;

#[derive(Default)]
pub struct GolemTicks {
    pub attack_animation: i32,
    pub offer_flower: i32,
}

impl GolemTicks {
    pub fn count_down(&mut self) {
        if self.attack_animation > 0 {
            self.attack_animation -= 1;
        }
        if self.offer_flower > 0 {
            self.offer_flower -= 1;
        }
    }
}

#[derive(Default)]
pub struct IronGolem {
    pub ticks: GolemTicks,
    pub anger: Anger,
}

impl IronGolem {
    pub fn save(&self, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        put(SAVE_KEY, Tag::Byte(i8::from(player_created(data))));
        self.anger.save_kept(put);
    }

    pub fn load(&mut self, tag: &Compound, data: &mut SynchedData) {
        set_player_created(data, tag.boolean(SAVE_KEY).unwrap_or(false));
        self.anger.load_kept(tag);
    }
}

pub fn player_created(data: &SynchedData) -> bool {
    data.byte(IRON_GOLEM_DATA_FLAGS_ID) & PLAYER_CREATED != 0
}

pub fn set_player_created(data: &mut SynchedData, value: bool) {
    let flags = data.byte(IRON_GOLEM_DATA_FLAGS_ID);
    let flags = if value { flags | PLAYER_CREATED } else { flags & !PLAYER_CREATED };
    data.set(IRON_GOLEM_DATA_FLAGS_ID, EntityValue::Byte(flags));
}

pub fn crackiness(fraction: f32) -> usize {
    CRACKS.iter().rposition(|&threshold| fraction < threshold).map_or(0, |level| level + 1)
}

pub fn iron_golem(entity: &Entity) -> bool {
    matches!(state(entity).map(|mob| &mob.kind), Some(MobKind::Golem(Golem::Iron(_))))
}

pub fn repair_with(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    if !iron_golem(entity) || !held_is(player.held, IRON_INGOT) {
        return None;
    }
    let before = health(&entity.data);
    afflictions::heal(entity, REPAIR_AMOUNT);
    if health(&entity.data) == before {
        return None;
    }
    let random = &mut entity.random;
    let pitch = 1.0 + (random.next_float() - random.next_float()) * REPAIR_PITCH_SPREAD;
    let mut effects = Vec::new();
    if !entity.data.boolean(SILENT) {
        let step = Footstep { sound: sound_id(REPAIR_SOUND).into(), volume: 1.0, pitch, position: entity.body.position };
        effects.push(Effect::Sound(step, mob_mut(&mut entity.behavior).sound_source()));
    }
    Some(Interacted { swing: Some(Swing::Predicted), held: Held::Consumed, effects })
}
