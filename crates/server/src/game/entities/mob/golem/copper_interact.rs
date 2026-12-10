use calcite_items::{EquipmentSlot, ItemStack};

use super::super::ageable::in_item_tag;
use super::super::interact::{Held, Interacted, Interactor, Swing, held_is, sheared_by};
use super::super::villager_social::thrown_from;
use super::super::voice::sound_id;
use super::super::wearing::set_item_slot;
use super::super::state;
use super::copper::{IGNORE_WEATHERING, UNAFFECTED, UNSET_WEATHERING, copper_golem, copper_golem_mut, force_weather_state, previous_weather, weather_state};
use crate::game::entities::effect::Heard;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::PLAYERS;
use crate::world::interaction::{SOUND_SOURCE_BLOCKS, block_center};

const SHEARS: &str = "minecraft:shears";
const HONEYCOMB: &str = "minecraft:honeycomb";
const AXES: &str = "minecraft:axes";
const SHEARABLE: &str = "minecraft:shearable_from_copper_golem";
const SHEAR_SOUND: &str = "minecraft:entity.copper_golem.shear";
const WAX_ON_SOUND: &str = "minecraft:item.honeycomb.wax_on";
const SCRAPE_SOUND: &str = "minecraft:item.axe.scrape";
const WAX_ON_EVENT: i32 = 3003;
const WAX_OFF_EVENT: i32 = 3004;
const SCRAPE_EVENT: i32 = 3005;
const DROP_HEIGHT: f64 = 1.5;

fn entity_sound(entity: &Entity, name: &str, source: i32) -> Effect {
    let sound = Footstep { sound: sound_id(name).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
    Effect::Heard(Heard { sound, source, entity: true, except: None })
}

fn own_source(entity: &Entity) -> i32 {
    state(entity).map_or(PLAYERS, |mob| mob.sound_source())
}

pub fn ready_for_shearing(entity: &Entity) -> bool {
    copper_golem(entity).is_some()
        && state(entity).and_then(|mob| mob.equipment.get(EquipmentSlot::Saddle)).is_some_and(|antenna| in_item_tag(antenna.item, SHEARABLE))
}

pub fn shear(entity: &mut Entity, source: i32) -> Vec<Effect> {
    let mut effects = vec![entity_sound(entity, SHEAR_SOUND, source)];
    let antenna = state(entity).and_then(|mob| mob.equipment.get(EquipmentSlot::Saddle)).cloned();
    set_item_slot(entity, EquipmentSlot::Saddle, None, &mut effects);
    if let Some(antenna) = antenna.filter(|antenna| !antenna.is_empty()) {
        let [x, y, z] = entity.body.position;
        effects.push(Effect::DropAt(antenna, [x, y + DROP_HEIGHT, z]));
    }
    effects
}

pub fn sheared_by_dispenser(entity: &mut Entity) -> Option<Vec<Effect>> {
    ready_for_shearing(entity).then(|| shear(entity, SOUND_SOURCE_BLOCKS))
}

fn give_back(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    let held = state(entity)?.equipment.get(EquipmentSlot::MainHand).filter(|stack| !stack.is_empty())?.clone();
    let eye_height = f64::from(entity.size().eye_height);
    let thrown = thrown_from(entity.body.position, eye_height, held, player.position, entity.uuid);
    let mut effects = vec![Effect::Throw(Box::new(thrown))];
    set_item_slot(entity, EquipmentSlot::MainHand, None, &mut effects);
    Some(Interacted { swing: Some(Swing::Predicted), held: Held::Kept, effects })
}

fn scraped(entity: &Entity, event: i32) -> Vec<Effect> {
    vec![entity_sound(entity, SCRAPE_SOUND, own_source(entity)), Effect::LevelEvent(event, entity.body.block_position(), 0)]
}

pub fn interact(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    copper_golem(entity)?;
    if player.held.is_empty()
        && let Some(given) = give_back(entity, player)
    {
        return Some(given);
    }
    if held_is(player.held, SHEARS) && ready_for_shearing(entity) {
        let mut effects = shear(entity, PLAYERS);
        effects.push(sheared_by(entity, player));
        return Some(Interacted { swing: Some(Swing::Predicted), held: Held::Worn, effects });
    }
    let next = copper_golem(entity)?.next_weathering_tick;
    if held_is(player.held, HONEYCOMB) && next != IGNORE_WEATHERING {
        let block = entity.body.block_position();
        let sound = Footstep { sound: sound_id(WAX_ON_SOUND).into(), volume: 1.0, pitch: 1.0, position: block_center(block) };
        let effects = vec![Effect::LevelEvent(WAX_ON_EVENT, block, 0), Effect::Heard(Heard { sound, source: SOUND_SOURCE_BLOCKS, entity: false, except: None })];
        copper_golem_mut(entity)?.next_weathering_tick = IGNORE_WEATHERING;
        return Some(Interacted { swing: Some(Swing::Server), held: Held::Used, effects });
    }
    if !is_axe(player.held) {
        return None;
    }
    if next == IGNORE_WEATHERING {
        let effects = scraped(entity, WAX_OFF_EVENT);
        copper_golem_mut(entity)?.next_weathering_tick = UNSET_WEATHERING;
        return Some(Interacted { swing: Some(Swing::Server), held: Held::Worn, effects });
    }
    let weather = weather_state(&entity.data);
    if weather == UNAFFECTED {
        return None;
    }
    let effects = scraped(entity, SCRAPE_EVENT);
    copper_golem_mut(entity)?.next_weathering_tick = UNSET_WEATHERING;
    force_weather_state(&mut entity.data, previous_weather(weather));
    Some(Interacted { swing: Some(Swing::Server), held: Held::Worn, effects })
}

fn is_axe(stack: &ItemStack) -> bool {
    !stack.is_empty() && in_item_tag(stack.item, AXES)
}
