use calcite_ai::PlayerGlimpse;
use calcite_ai::brain::keys::{ATTACK_TARGET, NEAREST_PLAYERS};
use calcite_ai::brain::{Entities, EntityRef, MemoryKind};
use calcite_data::attribute_ids::SCALE;
use calcite_data::damage_tags::BYPASSES_INVULNERABILITY;
use calcite_data::entity_data_ids::{CREAKING_CAN_MOVE, CREAKING_IS_ACTIVE};
use calcite_data::entity_is;
use calcite_protocol::play::{self, BlockParticles, EntityValue};

use super::super::ageable::in_item_tag;
use super::super::gaze::{Gaze, is_looking_at_me};
use super::super::hurt::{Place, dead_or_dying, invulnerable_to};
use super::super::living::set_health;
use super::super::voice::{Voice, sound_effect, sound_id};
use super::super::{Stance, allied, mob_mut, state};
use super::creaking::{
    INVULNERABILITY_TICKS, MAX_PLAYER_STUCK_COUNTER, TWITCH_DEATH_TICKS, active, can_move, creaking_of_mut, home, is_creaking, set_tearing_down, set_transient, tearing_down,
};
use crate::game::entities::entity::Entity;
use crate::game::entities::game_event;
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;
use crate::game::play::body::Footstep;
use crate::physics::Aabb;
use crate::world::{Level, World};

const ENTITY_ACTION: &str = "minecraft:entity_action";
const GAZE_DISGUISE: &str = "minecraft:gaze_disguise_equipment";
const PROJECTILE: &str = "Projectile";
const ACTIVATION_RANGE_SQR: f64 = 144.0;
const GAZE_CONE: f64 = 0.5;
const GAZE: Gaze = Gaze { cone: GAZE_CONE, adjust_for_distance: false, see_through: true };
const PEACEFUL: u8 = 0;
const HURT_EVENT: u8 = 66;
const ACTIVATE_SOUND: &str = "minecraft:entity.creaking.activate";
const DEACTIVATE_SOUND: &str = "minecraft:entity.creaking.deactivate";
const FREEZE_SOUND: &str = "minecraft:entity.creaking.freeze";
const UNFREEZE_SOUND: &str = "minecraft:entity.creaking.unfreeze";
const TWITCH_SOUND: &str = "minecraft:entity.creaking.twitch";
const ATTACK_SOUND: &str = "minecraft:entity.creaking.attack";
const AMBIENT_SOUND: &str = "minecraft:entity.creaking.ambient";
const SPAWN_SOUND: &str = "minecraft:entity.creaking.spawn";
const ENTITY_PLACE: &str = "minecraft:entity_place";
const POOF_EVENT: u8 = 60;
const CRUMBLE_PARTICLE: &str = "minecraft:block_crumble";
const PALE_OAK_WOOD: &str = "minecraft:pale_oak_wood";
const CREAKING_HEART: &str = "minecraft:creaking_heart";
const HEART_STATE: &str = "creaking_heart_state";
const AWAKE: &str = "awake";
const WOOD_PARTICLES: i32 = 100;
const HEART_PARTICLES: i32 = 10;
const PARTICLE_SPREAD: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CreakingAct {
    HeartHurt([i32; 3]),
}

pub fn heart_bound(entity: &Entity) -> bool {
    is_creaking(entity) && home(&entity.data).is_some()
}

pub fn frozen(entity: &Entity) -> bool {
    is_creaking(entity) && !can_move(&entity.data)
}

fn voiced(entity: &mut Entity, name: &str) -> Option<Effect> {
    let position = entity.body.position;
    let Entity { data, random, behavior, .. } = entity;
    sound_effect(data, random, position, sound_id(name), &mob_mut(behavior).voicing())
}

pub fn attack_sound(entity: &mut Entity) -> Option<(Footstep, i32)> {
    if !is_creaking(entity) {
        return None;
    }
    match voiced(entity, ATTACK_SOUND) {
        Some(Effect::Sound(step, source)) => Some((step, source)),
        _ => None,
    }
}

pub fn placed_by_heart(entity: &mut Entity, heart: [i32; 3]) -> Vec<Effect> {
    let mut effects: Vec<Effect> = voiced(entity, AMBIENT_SOUND).into_iter().collect();
    effects.push(game_event(entity, ENTITY_PLACE));
    effects.push(Effect::EventOf(entity.id, POOF_EVENT));
    let Entity { data, behavior, .. } = entity;
    set_transient(mob_mut(behavior), data, heart);
    effects.extend(voiced(entity, SPAWN_SOUND));
    effects
}

pub fn tick_start(entity: &mut Entity, level: &Level) {
    if !is_creaking(entity) {
        return;
    }
    let Some(home) = home(&entity.data) else {
        return;
    };
    if !level.creaking_heart_protects(home, entity.uuid) {
        let Entity { data, behavior, .. } = entity;
        set_health(data, &mob_mut(behavior).living, 0.0);
    }
}

pub fn ai_step_start(entity: &mut Entity, players: &[PlayerGlimpse], (world, level): (&World, usize), effects: &mut Vec<Effect>) {
    let Some(creaking) = creaking_of_mut(mob_mut(&mut entity.behavior)) else {
        return;
    };
    if creaking.invulnerable_ticks > 0 {
        creaking.invulnerable_ticks -= 1;
    }
    if creaking.attack_ticks > 0 {
        creaking.attack_ticks -= 1;
    }
    let could_move = can_move(&entity.data);
    let moves = check_can_move(entity, players, (world, level), effects);
    if moves != could_move {
        effects.push(game_event(entity, ENTITY_ACTION));
        if moves {
            effects.extend(voiced(entity, UNFREEZE_SOUND));
        } else {
            super::super::navigation::stop_entity_in_place(entity);
            effects.extend(voiced(entity, FREEZE_SOUND));
        }
    }
    entity.data.set(CREAKING_CAN_MOVE, EntityValue::Bool(moves));
    mob_mut(&mut entity.behavior).controls.frozen = !moves;
}

fn nearest_players(entity: &Entity) -> Vec<i32> {
    let memories = state(entity).and_then(|mob| mob.thinker.as_deref()).map(|thinker| &thinker.mind.memories);
    memories.and_then(|memories| memories.get(NEAREST_PLAYERS)).map(|Entities(players)| players.clone()).unwrap_or_default()
}

fn check_can_move(entity: &mut Entity, players: &[PlayerGlimpse], (world, level): (&World, usize), effects: &mut Vec<Effect>) -> bool {
    let nearest = nearest_players(entity);
    let active = active(&entity.data);
    if nearest.is_empty() {
        if active {
            deactivate(entity, effects);
        }
        return true;
    }
    let position = entity.body.position;
    let eye_y = position[1] + f64::from(entity.size().eye_height);
    let scale = mob_mut(&mut entity.behavior).living.attributes.value(SCALE);
    let heights = [eye_y, position[1] + 0.5 * scale, (eye_y + position[1]) / 2.0];
    let peaceful = world.difficulty == PEACEFUL;
    let teams = &world.loot.scores;
    let me = Stance::of_entity(entity, teams.entity_team(entity.uuid));
    let mut potential_target = false;
    for player in nearest.iter().filter_map(|id| players.iter().find(|player| player.glimpse.id == *id)) {
        if peaceful || player.invulnerable || !player.seen_by_anyone || allied(&me, &Stance::of_player(player.uuid, teams), &|_| None) {
            continue;
        }
        potential_target = true;
        let disguised = in_item_tag(player.head, GAZE_DISGUISE);
        if (!active || !disguised) && is_looking_at_me(&world.levels[level], position, player, &GAZE, &heights) {
            if active {
                return false;
            }
            if player.glimpse.distance_to_sqr(position) < ACTIVATION_RANGE_SQR {
                activate(entity, player.glimpse.id, effects);
                return false;
            }
        }
    }
    if !potential_target && active {
        deactivate(entity, effects);
    }
    true
}

fn activate(entity: &mut Entity, player: i32, effects: &mut Vec<Effect>) {
    if let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
        thinker.mind.memories.set(ATTACK_TARGET, EntityRef(player));
    }
    effects.push(game_event(entity, ENTITY_ACTION));
    effects.extend(voiced(entity, ACTIVATE_SOUND));
    entity.data.set(CREAKING_IS_ACTIVE, EntityValue::Bool(true));
}

fn deactivate(entity: &mut Entity, effects: &mut Vec<Effect>) {
    if let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
        thinker.mind.memories.erase(MemoryKind::AttackTarget);
    }
    effects.push(game_event(entity, ENTITY_ACTION));
    effects.extend(voiced(entity, DEACTIVATE_SOUND));
    entity.data.set(CREAKING_IS_ACTIVE, EntityValue::Bool(false));
}

pub fn stuck_in(entity: &mut Entity, players: &[PlayerGlimpse]) -> bool {
    let nearest = nearest_players(entity);
    let area = entity.bounding_box();
    let stuck = nearest.iter().filter_map(|id| players.iter().find(|player| player.glimpse.id == *id)).any(|player| {
        let [x, _, z] = player.glimpse.position;
        contains(&area, [x, player.glimpse.eye_y, z])
    });
    let Some(creaking) = creaking_of_mut(mob_mut(&mut entity.behavior)) else {
        return false;
    };
    if nearest.is_empty() || !stuck {
        creaking.stuck_counter = 0;
        return false;
    }
    creaking.stuck_counter += 1;
    creaking.stuck_counter > MAX_PLAYER_STUCK_COUNTER
}

fn contains(area: &Aabb, [x, y, z]: [f64; 3]) -> bool {
    x >= area.min[0] && x < area.max[0] && y >= area.min[1] && y < area.max[1] && z >= area.min[2] && z < area.max[2]
}

pub fn tick_death(entity: &mut Entity, effects: &mut Vec<Effect>) -> bool {
    if !heart_bound(entity) || !tearing_down(&entity.data) {
        return false;
    }
    let living = &mut mob_mut(&mut entity.behavior).living;
    living.death_time += 1;
    if living.death_time > TWITCH_DEATH_TICKS && !entity.removed {
        effects.extend(tear_down(entity));
    }
    true
}

pub fn tear_down(entity: &mut Entity) -> Vec<Effect> {
    let area = entity.bounding_box();
    let center = std::array::from_fn(|axis| (area.min[axis] + area.max[axis]) / 2.0);
    let spread: [f32; 3] = std::array::from_fn(|axis| ((area.max[axis] - area.min[axis]) * PARTICLE_SPREAD) as f32);
    let wood = crate::world::blocks::named(PALE_OAK_WOOD).default_state();
    let heart = crate::world::interaction::with(crate::world::blocks::named(CREAKING_HEART).default_state(), HEART_STATE, AWAKE);
    let mut effects = vec![crumble(wood, center, spread, WOOD_PARTICLES), crumble(heart, center, spread, HEART_PARTICLES)];
    let position = entity.body.position;
    let Entity { data, random, behavior, .. } = entity;
    effects.extend(mob_mut(behavior).make_sound(data, random, (position, false), Voice::Death));
    effects.push(Effect::Discard);
    entity.removed = true;
    effects
}

fn crumble(state: calcite_data::BlockState, center: [f64; 3], spread: [f32; 3], count: i32) -> Effect {
    let particle = calcite_data::particle_id(CRUMBLE_PARTICLE);
    let packet = play::block_particles(&BlockParticles { particle, state: i32::from(state.id()), position: center, spread, speed: 0.0, count });
    Effect::Nearby(packet, center)
}

pub fn death_effects(entity: &mut Entity, source: &DamageSource, place: &Place, effects: &mut Vec<Effect>) {
    blame(entity, source);
    super::super::death::die(entity, source, place, effects);
    effects.extend(voiced(entity, TWITCH_SOUND));
    let Entity { data, behavior, .. } = entity;
    set_tearing_down(data);
    set_health(data, &mob_mut(behavior).living, 0.0);
}

fn blame(entity: &mut Entity, source: &DamageSource) -> bool {
    let (tick_count, kind) = (entity.tick_count, entity.kind);
    let combat = &mut mob_mut(&mut entity.behavior).combat;
    if let Some(culprit) = &source.causing {
        combat.remember(culprit, tick_count, super::super::hurt::PLAYER_MEMORY_TICKS, source.angers(kind));
    }
    combat.hurt_by_player.is_some()
}

pub fn hurt(entity: &mut Entity, source: &DamageSource, place: &Place, effects: &mut Vec<Effect>) -> Option<bool> {
    if !is_creaking(entity) || source.is(BYPASSES_INVULNERABILITY) {
        return None;
    }
    let home = home(&entity.data)?;
    let invulnerable_ticks = creaking_of_mut(mob_mut(&mut entity.behavior)).map_or(0, |creaking| creaking.invulnerable_ticks);
    if invulnerable_to(entity, source, place) || invulnerable_ticks > 0 || dead_or_dying(entity) {
        return Some(false);
    }
    let player = blame(entity, source);
    let direct = source.direct.as_ref().is_some_and(|direct| direct.living() || entity_is(direct.kind, PROJECTILE));
    if !direct && !player {
        return Some(false);
    }
    if let Some(creaking) = creaking_of_mut(mob_mut(&mut entity.behavior)) {
        creaking.invulnerable_ticks = INVULNERABILITY_TICKS;
    }
    effects.push(Effect::EventOf(entity.id, HURT_EVENT));
    effects.push(game_event(entity, ENTITY_ACTION));
    if place.world.levels[place.level].creaking_heart_protects(home, entity.uuid) {
        if player {
            effects.push(Effect::Creaking(CreakingAct::HeartHurt(home)));
        }
        let position = (entity.body.position, entity.in_water());
        super::super::tick::reset_ambient_sound_time(entity);
        let Entity { data, random, behavior, .. } = entity;
        let mob = mob_mut(behavior);
        effects.extend(mob.make_hurt_sound(data, random, position, source));
    }
    Some(true)
}
