use calcite_ai::brain::mobs::allay::{
    AllayView, THROW_HAND_DROP, THROW_SOUND_CHANCE, THROW_SOUND_PERIOD, THROW_SOUND_PITCHES, THROW_VELOCITY, liked_player, update_activity,
};
use calcite_ai::brain::keys::LIKED_PLAYER;
use calcite_ai::brain::vec::{normalize, subtract};
use calcite_ai::brain::{BrainView, MemoryKind};
use calcite_data::GameEvent;
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::allay::{Allay, set_duplication_cooldown};
use super::aquatic::Thrown;
use super::living::no_ai;
use super::view::MobCtx;
use super::{MobKind, mob_mut};
use crate::game::entities::effect::Heard;
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Footstep, Physique, Place};
use crate::game::sounds::NEUTRAL;
use crate::world::Level;

const NOTE_BLOCK: &str = "minecraft:note_block";
const JUKEBOX: &str = "minecraft:jukebox";
const JUKEBOX_PLAY: &str = "minecraft:jukebox_play";
const THROW_SOUND: &str = "minecraft:entity.allay.item_thrown";
const THROWN_PICKUP_DELAY: i32 = 10;
const HEAL_INTERVAL: i32 = 10;
const HEAL_AMOUNT: f32 = 1.0;
const DANCE_CHECK_INTERVAL: i32 = 20;
const TARGET_LIFT: f64 = 1.0;

impl AllayView for MobCtx<'_> {
    fn note_block_at(&self, pos: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, pos).block().name() == NOTE_BLOCK
    }

    fn player_in_level(&self, uuid: u128) -> Option<(i32, [f64; 3], bool)> {
        let player = self.players.iter().find(|player| player.uuid == uuid)?;
        Some((player.glimpse.id, player.glimpse.position, !player.spectator && !player.adventure))
    }

    fn has_item_to_throw(&self) -> bool {
        self.allay.as_deref().is_some_and(|allay| allay.inventory.is_some())
    }
}

pub fn throw_item(mob: &mut MobCtx, target: [f64; 3]) {
    let Some(allay) = mob.allay.as_deref_mut() else {
        return;
    };
    let Some(held) = allay.inventory.as_mut() else {
        return;
    };
    let stack = held.split(1);
    if held.is_empty() {
        allay.inventory = None;
    }
    if stack.is_empty() {
        return;
    }
    let [x, y, z] = mob.me.body.position;
    let lifted = [target[0], target[1] + TARGET_LIFT, target[2]];
    let direction = normalize(subtract(lifted, [x, y, z]));
    let delta = [0, 1, 2].map(|axis| direction[axis] * THROW_VELOCITY[axis]);
    let position = [x, y + f64::from(mob.me.size.eye_height) - f64::from(THROW_HAND_DROP), z];
    let liked = liked_player(mob).and_then(|_| mob.memories().get_copy(LIKED_PLAYER));
    let dropped = liked.map(|player| (player, [target[0].floor() as i32, target[1].floor() as i32 - 1, target[2].floor() as i32], stack.clone()));
    mob.effects.push(Effect::Throw(Box::new(Thrown { stack, position, delta, pickup_delay: THROWN_PICKUP_DELAY, thrower: mob.uuid })));
    if let Some((player, below, stack)) = dropped {
        mob.effects.push(Effect::AllayDropped(player, below, Box::new(stack)));
    }
    if BrainView::game_time(mob) % THROW_SOUND_PERIOD == 0 && mob.level_random.next_double() < THROW_SOUND_CHANCE {
        let pitch = THROW_SOUND_PITCHES[mob.level_random.next_int_bounded(THROW_SOUND_PITCHES.len() as i32) as usize];
        let sound = Footstep { sound: super::voice::sound_id(THROW_SOUND).into(), volume: 1.0, pitch, position: [x, y, z] };
        mob.effects.push(Effect::Heard(Heard { sound, source: NEUTRAL, entity: true, except: None }));
    }
}

pub fn after_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
}

fn allay_mut(entity: &mut Entity) -> Option<&mut Allay> {
    match &mut mob_mut(&mut entity.behavior).kind {
        MobKind::Allay(allay) => Some(allay),
        _ => None,
    }
}

pub fn panicking(entity: &Entity) -> bool {
    super::state(entity).and_then(|mob| mob.thinker.as_deref()).is_some_and(|thinker| thinker.mind.memories.has(MemoryKind::IsPanicking))
}

pub fn dancing(entity: &Entity) -> bool {
    entity.data.boolean(calcite_data::entity_data_ids::ALLAY_DATA_DANCING)
}

pub fn set_dancing(entity: &mut Entity, dancing: bool) {
    if !no_ai(&entity.data) && (!dancing || !panicking(entity)) {
        entity.data.set(calcite_data::entity_data_ids::ALLAY_DATA_DANCING, EntityValue::Bool(dancing));
    }
}

pub fn set_jukebox_playing(entity: &mut Entity, jukebox: [i32; 3], playing: bool) {
    let was_dancing = dancing(entity);
    let Some(allay) = allay_mut(entity) else {
        return;
    };
    if playing {
        if !was_dancing {
            allay.jukebox = Some(jukebox);
            set_dancing(entity, true);
        }
    } else if allay.jukebox.is_none_or(|current| current == jukebox) {
        allay.jukebox = None;
        set_dancing(entity, false);
    }
}

fn should_stop_dancing(entity: &Entity, level: &Level) -> bool {
    let Some(jukebox) = super::allay::allay_of(entity).and_then(|allay| allay.jukebox) else {
        return true;
    };
    let radius = f64::from(GameEvent::named(JUKEBOX_PLAY).notification_radius());
    let distance: f64 = (0..3).map(|axis| (f64::from(jukebox[axis]) + 0.5 - entity.body.position[axis]).powi(2)).sum();
    distance >= radius * radius || level.block(jukebox).block().name() != JUKEBOX
}

pub fn ai_step(entity: &mut Entity, level: &Level) {
    if !super::allay::is_allay(entity) {
        return;
    }
    if super::tick::alive(entity) && entity.tick_count % HEAL_INTERVAL == 0 {
        super::afflictions::heal(entity, HEAL_AMOUNT);
    }
    let stops = should_stop_dancing(entity, level);
    if dancing(entity) && stops && entity.tick_count % DANCE_CHECK_INTERVAL == 0 {
        set_dancing(entity, false);
        if let Some(allay) = allay_mut(entity) {
            allay.jukebox = None;
        }
    }
    let Entity { data, behavior, .. } = entity;
    if let MobKind::Allay(allay) = &mut mob_mut(behavior).kind
        && allay.duplication_cooldown > 0
    {
        let cooldown = allay.duplication_cooldown - 1;
        set_duplication_cooldown(allay, data, cooldown);
    }
}

pub fn tick_end(entity: &mut Entity, level: &Level, effects: &mut Vec<Effect>) {
    if !super::allay::is_allay(entity) {
        return;
    }
    super::hearing::tick_vibrations(entity, level, effects);
    if panicking(entity) {
        set_dancing(entity, false);
    }
}

pub fn travel(entity: &mut Entity, place: &Place, physique: &Physique, (input, speed): ([f32; 3], f32)) -> bool {
    if !super::allay::is_allay(entity) {
        return false;
    }
    super::flight::travel_flying(entity, place, physique, input, speed);
    true
}
