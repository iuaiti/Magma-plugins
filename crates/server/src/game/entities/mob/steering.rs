use calcite_data::entity_data_ids::PIG_DATA_BOOST_TIME;
use calcite_data::registry;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::nether::{BOOST_SLOT as STRIDER_BOOST_SLOT, Nether};
use super::wearing::is_saddled;
use super::{MobKind, state};
use crate::game::entities::Entities;
use crate::game::entities::data::SynchedData;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;

const MIN_BOOST_TIME: i32 = 140;
const MAX_BOOST_TIME: i32 = 700;
const SAVED: &str = "item_based_steering";
const BOOSTING: &str = "boosting";
const BOOST_TIME: &str = "boost_time";
const BOOST_TIME_TOTAL: &str = "boost_time_total";
const ITEM_REGISTRY: &str = "minecraft:item";
const CARROT_ON_A_STICK: &str = "minecraft:carrot_on_a_stick";
const WARPED_FUNGUS_ON_A_STICK: &str = "minecraft:warped_fungus_on_a_stick";

#[derive(Default)]
pub struct ItemSteering {
    boosting: bool,
    boost_time: i32,
}

impl ItemSteering {
    pub fn boost(&mut self, random: &mut impl RandomSource, data: &mut SynchedData, slot: u8) -> bool {
        if self.boosting {
            return false;
        }
        self.boosting = true;
        self.boost_time = 0;
        data.set(slot, EntityValue::Int(random.next_int_between_inclusive(MIN_BOOST_TIME, MAX_BOOST_TIME)));
        true
    }

    pub fn tick_boost(&mut self, data: &mut SynchedData, slot: u8) {
        if !self.boosting {
            return;
        }
        let elapsed = self.boost_time;
        self.boost_time += 1;
        if elapsed > data.int(slot) {
            self.boosting = false;
            data.set(slot, EntityValue::Int(0));
        }
    }

    fn save(&self, data: &SynchedData, slot: u8, put: &mut impl FnMut(&str, Tag)) {
        let mut saved = Compound::new();
        saved.insert(BOOSTING.to_owned(), Tag::Byte(i8::from(self.boosting)));
        saved.insert(BOOST_TIME.to_owned(), Tag::Int(self.boost_time));
        saved.insert(BOOST_TIME_TOTAL.to_owned(), Tag::Int(data.int(slot)));
        put(SAVED, Tag::Compound(saved));
    }

    fn load(&mut self, tag: &Compound, data: &mut SynchedData, slot: u8) {
        let saved = tag.compound(SAVED);
        self.boosting = saved.and_then(|saved| saved.boolean(BOOSTING)).unwrap_or(false);
        self.boost_time = saved.and_then(|saved| saved.int(BOOST_TIME)).unwrap_or(0);
        let total = if self.boosting { saved.and_then(|saved| saved.int(BOOST_TIME_TOTAL)).unwrap_or(0) } else { 0 };
        data.set(slot, EntityValue::Int(total));
    }
}

pub fn save(kind: &MobKind, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
    match kind {
        MobKind::Pig(pig) => pig.steering.save(data, PIG_DATA_BOOST_TIME, put),
        MobKind::Nether(Nether::Strider(strider)) => strider.steering.save(data, STRIDER_BOOST_SLOT, put),
        _ => {}
    }
}

pub fn load(kind: &mut MobKind, tag: &Compound, data: &mut SynchedData) {
    if let Some((steering, slot)) = steerable(kind) {
        steering.load(tag, data, slot);
    }
}

fn steerable(kind: &mut MobKind) -> Option<(&mut ItemSteering, u8)> {
    match kind {
        MobKind::Pig(pig) => Some((&mut pig.steering, PIG_DATA_BOOST_TIME)),
        MobKind::Nether(Nether::Strider(strider)) => Some((&mut strider.steering, STRIDER_BOOST_SLOT)),
        _ => None,
    }
}

fn stick_of(kind: &MobKind) -> Option<&'static str> {
    match kind {
        MobKind::Pig(_) => Some(CARROT_ON_A_STICK),
        MobKind::Nether(Nether::Strider(_)) => Some(WARPED_FUNGUS_ON_A_STICK),
        _ => None,
    }
}

pub fn steering_passenger(entity: &Entity, hands_of: impl Fn(i32) -> Option<[u32; 2]>) -> Option<i32> {
    let Behavior::Mob(mob) = &entity.behavior else {
        return None;
    };
    let stick = stick_of(&mob.kind).and_then(|name| registry(ITEM_REGISTRY)?.id_of(name)).map(|id| id as u32)?;
    if !is_saddled(entity) {
        return None;
    }
    let first = *entity.passengers.first()?;
    hands_of(first).is_some_and(|hands| hands.contains(&stick)).then_some(first)
}

pub fn saddle_controller(entity: &Entity, is_player: impl Fn(i32) -> bool) -> Option<i32> {
    super::equine::controller(entity, &is_player).or_else(|| super::nautilus::controller(entity, &is_player))
}

pub fn start_jump(entity: &mut Entity, amount: i32, game_time: i64) -> Vec<Effect> {
    if super::nautilus::is_nautilus(entity) {
        return super::nautilus::handle_start_jump(entity, amount);
    }
    super::equine::handle_start_jump(entity, amount, game_time)
}

pub fn mob_controlled(entity: &Entity, store: &Entities) -> bool {
    entity.passengers.first().and_then(|id| store.get(*id)).is_some_and(|rider| state(rider).is_some_and(|mob| mob.kind.is_mob()))
}

pub fn tick_boost(entity: &mut Entity) {
    let Behavior::Mob(mob) = &mut entity.behavior else {
        return;
    };
    if let Some((steering, slot)) = steerable(&mut mob.kind) {
        steering.tick_boost(&mut entity.data, slot);
    }
}

pub fn boost(entity: &mut Entity) -> bool {
    let Behavior::Mob(mob) = &mut entity.behavior else {
        return false;
    };
    match steerable(&mut mob.kind) {
        Some((steering, slot)) => steering.boost(&mut entity.random, &mut entity.data, slot),
        None => false,
    }
}
