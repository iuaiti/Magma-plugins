use calcite_ai::brain::MemoryKind;
use calcite_ai::brain::keys::LIKED_PLAYER;
use calcite_ai::brain::vec::{normalize, subtract};
use calcite_items::EquipmentSlot;
use calcite_protocol::play;

use super::ageable::in_item_tag;
use super::allay::{DUPLICATION_COOLDOWN, can_duplicate, set_duplication_cooldown};
use super::allay_view::dancing;
use super::aquatic::Thrown;
use super::interact::{Held, Interacted, Interactor, Swing};
use super::voice::sound_id;
use super::wearing::set_item_slot;
use super::{MobKind, mob_mut};
use crate::game::entities::effect::Heard;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::play::{MAIN_HAND, animation_of};
use crate::game::sounds::NEUTRAL;

const DUPLICATES_ALLAYS: &str = "minecraft:duplicates_allays";
const DUPLICATION_EVENT: u8 = 18;
const CHIME: &str = "minecraft:block.amethyst_block.chime";
const ITEM_GIVEN: &str = "minecraft:entity.allay.item_given";
const ITEM_TAKEN: &str = "minecraft:entity.allay.item_taken";
const INTERACT_ANIMATION: &str = "minecraft:interact_animation";
const INTERACTION_VOLUME: f32 = 2.0;
const DROP_VELOCITY: f64 = 0.3_f32 as f64;
const DROP_HAND: f32 = 0.3;
const DROP_PICKUP_DELAY: i32 = 10;

fn heard(entity: &Entity, sound: &str, player: &Interactor) -> Effect {
    let sound = Footstep { sound: sound_id(sound).into(), volume: INTERACTION_VOLUME, pitch: 1.0, position: entity.body.position };
    Effect::Heard(Heard { sound, source: NEUTRAL, entity: true, except: Some(player.uuid) })
}

fn success(held: Held, effects: Vec<Effect>) -> Option<Interacted> {
    Some(Interacted { swing: Some(Swing::Predicted), held, effects })
}

pub fn interact(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    let holding = super::state(entity)?.equipment.get(EquipmentSlot::MainHand).cloned();
    if dancing(entity) && !player.held.is_empty() && in_item_tag(player.held.item, DUPLICATES_ALLAYS) && can_duplicate(&entity.data) {
        return duplicate(entity, player);
    }
    if holding.is_none() && !player.held.is_empty() {
        let mut effects = Vec::new();
        set_item_slot(entity, EquipmentSlot::MainHand, Some(player.held.copy_with_count(1)), &mut effects);
        effects.push(heard(entity, ITEM_GIVEN, player));
        if let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
            thinker.mind.memories.set(LIKED_PLAYER, player.uuid);
        }
        return success(Held::Consumed, effects);
    }
    let taken = holding.filter(|_| player.main_hand && player.held.is_empty())?;
    let mut effects = Vec::new();
    set_item_slot(entity, EquipmentSlot::MainHand, None, &mut effects);
    effects.push(heard(entity, ITEM_TAKEN, player));
    effects.extend(swing(entity, &taken));
    effects.extend(drop_inventory(entity));
    if let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
        thinker.mind.memories.erase(MemoryKind::LikedPlayer);
    }
    success(Held::Given(taken), effects)
}

fn swing(entity: &mut Entity, taken: &calcite_items::ItemStack) -> Option<Effect> {
    let animation = animation_of(taken, INTERACT_ANIMATION);
    let id = entity.id;
    super::hostility::swing(&mut mob_mut(&mut entity.behavior).living, id, MAIN_HAND, animation)
}

fn drop_inventory(entity: &mut Entity) -> Option<Effect> {
    let position = entity.body.position;
    let eye_y = position[1] + f64::from(entity.size().eye_height);
    let uuid = entity.uuid;
    let MobKind::Allay(allay) = &mut mob_mut(&mut entity.behavior).kind else {
        return None;
    };
    let stack = allay.inventory.take()?;
    let direction = normalize(subtract(position, position));
    let delta = direction.map(|axis| axis * DROP_VELOCITY);
    let at = [position[0], eye_y - f64::from(DROP_HAND), position[2]];
    Some(Effect::Throw(Box::new(Thrown { stack, position: at, delta, pickup_delay: DROP_PICKUP_DELAY, thrower: uuid })))
}

fn duplicate(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    let position = entity.body.position;
    let Entity { data, behavior, .. } = &mut *entity;
    if let MobKind::Allay(allay) = &mut mob_mut(behavior).kind {
        set_duplication_cooldown(allay, data, DUPLICATION_COOLDOWN);
    }
    let effects = vec![
        Effect::Duplicate(position),
        Effect::ToTrackers(play::entity_event(entity.id, DUPLICATION_EVENT)),
        heard(entity, CHIME, player),
    ];
    success(Held::Consumed, effects)
}
