use calcite_math::JavaFloat;
use std::collections::{HashSet, VecDeque};

use calcite_data::damage_type_ids::PLAYER_ATTACK;
use calcite_data::env_ids::CREAKING_ACTIVE;
use calcite_data::game_rule_ids::{SPAWN_MOBS, SPAWN_MONSTERS};
use calcite_data::{BlockState, Direction, entity_type_id};
use calcite_random::{RandomSource, shuffle};

use super::Game;
use super::blocks::shown_trail_packet;
use super::entities::Behavior;
use super::entities::mob::{self, CreakingAct, SpawnReason};
use super::play::DamageSource;
use super::sounds::sound_id;
use super::spawning::{MobSpawnTry, NearPlayers, SpawnStrategy, Spawning};
use crate::physics::Aabb;
use crate::world::blocks::{Pos, UPDATE_ALL, named};
use crate::world::creaking_heart::{ProtectorRemoval, Remover, is_awake, is_uprooted};
use crate::world::eyeblossom::TrailParticle;
use crate::world::game_events::{BLOCK_PLACE, Context};
use crate::world::interaction::{block_center, is_true, with_bool};

const CREAKING: &str = "minecraft:creaking";
const RESIN_CLUMP: &str = "minecraft:resin_clump";
const WATER: &str = "minecraft:water";
const WATERLOGGED: &str = "waterlogged";
const PALE_OAK_LOGS: &str = "minecraft:pale_oak_logs";
const HEART_HURT_SOUND: &str = "minecraft:block.creaking_heart.hurt";
const HEART_SPAWN_SOUND: &str = "minecraft:block.creaking_heart.spawn";
const RESIN_PLACE_SOUND: &str = "minecraft:block.resin.place";
const PLAYER_DETECTION_RANGE: f64 = 32.0;
const DISTANCE_CREAKING_TOO_FAR: f64 = 34.0;
const SPAWN_RANGE_XZ: i32 = 16;
const SPAWN_RANGE_Y: i32 = 8;
const ATTEMPTS_PER_SPAWN: i32 = 5;
const UPDATE_TICKS: i32 = 20;
const UPDATE_TICKS_VARIANCE: i32 = 5;
const HURT_CALL_TOTAL_TICKS: i32 = 100;
const HURT_CALL_INTERVAL: i32 = 10;
const HURT_CALL_PARTICLE_TICKS: i32 = 50;
const HURT_PARTICLES: i32 = 20;
const RESIN_CLUMPS: (i32, i32) = (2, 3);
const MAX_DEPTH: i32 = 2;
const MAX_COUNT: i32 = 64;
const TICKS_GRACE_PERIOD: i64 = 30;
const TOWARDS_COLOR: i32 = 16545810;
const AWAY_COLOR: i32 = 6250335;
const TRAIL_DURATION: (i32, i32) = (40, 10);
const MAX_SIGNAL: i32 = 15;
const PEACEFUL: u8 = 0;

fn center(area: &Aabb) -> [f64; 3] {
    std::array::from_fn(|axis| (area.min[axis] + area.max[axis]) / 2.0)
}

fn bottom_center([x, y, z]: Pos) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn distance([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by) + (az - bz) * (az - bz)).sqrt()
}

impl Game {
    pub(super) fn tick_creaking_heart(&mut self, level: usize, pos: Pos) {
        self.send_level_events(level);
        let state = self.shared.world.levels[level].block(pos);
        let Some(heart) = self.shared.world.levels[level].creaking_heart_mut(pos) else {
            return;
        };
        heart.ticks_existed += 1;
        let signal = self.creaking_heart_signal(level, pos);
        let place = &mut self.shared.world.levels[level];
        if let Some(heart) = place.creaking_heart_mut(pos)
            && heart.output_signal != signal
        {
            heart.output_signal = signal;
            place.update_neighbour_for_output_signal(pos, state.block());
        }
        self.tick_creaking_heart_emitter(level, pos);
        self.tick_creaking_heart_state(level, pos, state);
        self.send_level_events(level);
    }

    fn tick_creaking_heart_emitter(&mut self, level: usize, pos: Pos) {
        let emitter = self.shared.world.levels[level].creaking_heart(pos).map_or(0, |heart| heart.emitter);
        if emitter <= 0 {
            return;
        }
        if emitter > HURT_CALL_PARTICLE_TICKS {
            self.emit_creaking_heart_particles(level, pos, 1, true);
            self.emit_creaking_heart_particles(level, pos, 1, false);
        }
        if emitter % HURT_CALL_INTERVAL == 0 && self.shared.world.levels[level].creaking_heart(pos).is_some_and(|heart| heart.emitter_target.is_some()) {
            let refreshed = self.creaking_protector(level, pos).and_then(|id| self.entities[level].get(id)).map(|creaking| center(&creaking.bounding_box()));
            let place = &mut self.shared.world.levels[level];
            let Some(heart) = place.creaking_heart_mut(pos) else {
                return;
            };
            if refreshed.is_some() {
                heart.emitter_target = refreshed;
            }
            let target = heart.emitter_target.unwrap_or_default();
            let heart_position = block_center(pos);
            let progress = 0.2f32 + 0.8f32 * (HURT_CALL_TOTAL_TICKS - emitter) as f32 / 100.0f32;
            let location: [f64; 3] = std::array::from_fn(|axis| (heart_position[axis] - target[axis]) * f64::from(progress) + target[axis]);
            let volume = emitter as f32 / 2.0 / 100.0 + 0.5;
            place.play_sound(sound_id(HEART_HURT_SOUND), location.map(|axis| axis.floor() as i32), volume, 1.0);
        }
        if let Some(heart) = self.shared.world.levels[level].creaking_heart_mut(pos) {
            heart.emitter -= 1;
        }
    }

    fn tick_creaking_heart_state(&mut self, level: usize, pos: Pos, state: BlockState) {
        let place = &mut self.shared.world.levels[level];
        let Some(heart) = place.creaking_heart_mut(pos) else {
            return;
        };
        let due = heart.ticker < 0;
        heart.ticker -= 1;
        if !due {
            return;
        }
        let ticker = place.random.next_int_bounded(UPDATE_TICKS_VARIANCE) + UPDATE_TICKS;
        let Some(heart) = place.creaking_heart_mut(pos) else {
            return;
        };
        heart.ticker = ticker;
        let unresolved = heart.creaking.is_none();
        let updated = place.updated_creaking_heart_state(state, pos, unresolved);
        if updated != state {
            place.set_block(pos, updated, UPDATE_ALL);
            if is_uprooted(updated) {
                return;
            }
        }
        if unresolved {
            if is_awake(updated) && self.creaking_heart_may_spawn(level, pos) {
                self.spawn_protector(level, pos);
            }
            return;
        }
        let Some(id) = self.creaking_protector(level, pos) else {
            return;
        };
        if self.protector_leaves(level, pos, id) {
            self.remove_protector_now(level, pos, None);
        }
    }

    fn creaking_heart_may_spawn(&self, level: usize, [x, y, z]: Pos) -> bool {
        let rules = &self.shared.world.rules;
        if !rules.boolean(SPAWN_MOBS) || !rules.boolean(SPAWN_MONSTERS) || self.shared.difficulty() == PEACEFUL {
            return false;
        }
        let corner = [f64::from(x), f64::from(y), f64::from(z)];
        self.in_game()
            .any(|(_, player)| player.level_index() == level && !player.is_spectator() && distance(player.position(), corner) < PLAYER_DETECTION_RANGE)
    }

    fn protector_leaves(&mut self, level: usize, pos: Pos, id: i32) -> bool {
        let players = self.player_glimpses(level);
        let active = self.shared.world.levels[level].block_flag(CREAKING_ACTIVE, pos);
        let Some(creaking) = self.entities[level].get_mut(id) else {
            return false;
        };
        let persistent = matches!(&creaking.behavior, Behavior::Mob(mob) if mob.persistence_required);
        !active && !persistent || distance(creaking.body.position, bottom_center(pos)) > DISTANCE_CREAKING_TOO_FAR || mob::creaking_stuck_in(creaking, &players)
    }

    fn creaking_heart_signal(&mut self, level: usize, pos: Pos) -> i32 {
        let Some(id) = self.creaking_protector(level, pos) else {
            return 0;
        };
        let Some(creaking) = self.entities[level].get(id) else {
            return 0;
        };
        let scaled = distance(creaking.body.position, bottom_center(pos)).java_clamp(0.0, PLAYER_DETECTION_RANGE) / PLAYER_DETECTION_RANGE;
        MAX_SIGNAL - (scaled * f64::from(MAX_SIGNAL)).floor() as i32
    }

    fn creaking_protector(&mut self, level: usize, pos: Pos) -> Option<i32> {
        let heart = self.shared.world.levels[level].creaking_heart(pos)?;
        let uuid = heart.creaking?;
        if let Some(id) = heart.protector {
            if self.entities[level].get(id).is_some_and(|creaking| !creaking.removed && creaking.uuid == uuid) {
                return Some(id);
            }
            if let Some(heart) = self.shared.world.levels[level].creaking_heart_mut(pos) {
                heart.unbind();
            }
            self.shared.world.levels[level].block_entity_changed(pos);
        }
        let found = self.living_creaking(level, uuid);
        let place = &mut self.shared.world.levels[level];
        let heart = place.creaking_heart_mut(pos)?;
        match found {
            Some(id) => heart.bind(uuid, id),
            None if heart.ticks_existed >= TICKS_GRACE_PERIOD => heart.clear(),
            None => return None,
        }
        place.block_entity_changed(pos);
        found
    }

    fn living_creaking(&self, level: usize, uuid: u128) -> Option<i32> {
        let id = self.entities[level].entity_with_uuid(uuid)?;
        self.entities[level].get(id).filter(|entity| mob::is_creaking(entity)).map(|_| id)
    }

    fn spawn_protector(&mut self, level: usize, pos: Pos) {
        let Some(kind) = entity_type_id(CREAKING) else {
            return;
        };
        let players = NearPlayers::new(&self.shared.world.levels[level], &self.spawn_players(level));
        let difficulty = self.shared.difficulty();
        let (world, ids) = self.shared.world_and_ids();
        let clocks = &world.clocks;
        let mut spawning = Spawning { level: &mut world.levels[level], respawn: None, entities: &mut self.entities[level], players: &players, difficulty, clocks, ids, spawned: Vec::new() };
        let attempt = MobSpawnTry {
            kind,
            reason: SpawnReason::Spawner,
            attempts: ATTEMPTS_PER_SPAWN,
            range_xz: SPAWN_RANGE_XZ,
            range_y: SPAWN_RANGE_Y,
            strategy: SpawnStrategy::OnTopOfColliderNoLeaves,
            check_collisions: true,
        };
        let Some(id) = spawning.try_spawn_mob(pos, &attempt).mob else {
            return;
        };
        self.start_tracking_entity(level, id, None);
        let Some(creaking) = self.entities[level].get_mut(id) else {
            return;
        };
        let (uuid, position) = (creaking.uuid, creaking.body.position);
        let effects = mob::creaking_placed_by_heart(creaking, pos);
        let place = &mut self.shared.world.levels[level];
        if let Some(heart) = place.creaking_heart_mut(pos) {
            heart.bind(uuid, id);
        }
        place.block_entity_changed(pos);
        self.apply_entity_effects(level, id, position, effects);
        self.shared.world.levels[level].play_sound(sound_id(HEART_SPAWN_SOUND), pos, 1.0, 1.0);
    }

    pub(in crate::game) fn creaking_act(&mut self, level: usize, _: i32, act: CreakingAct) {
        match act {
            CreakingAct::HeartHurt(home) => self.creaking_heart_hurt(level, home),
        }
    }

    fn creaking_heart_hurt(&mut self, level: usize, pos: Pos) {
        let Some(id) = self.creaking_protector(level, pos) else {
            return;
        };
        if self.shared.world.levels[level].creaking_heart(pos).is_none_or(|heart| heart.emitter > 0) {
            return;
        }
        self.emit_creaking_heart_particles(level, pos, HURT_PARTICLES, false);
        let state = self.shared.world.levels[level].block(pos);
        if is_awake(state) {
            let (min, max) = RESIN_CLUMPS;
            let clumps = self.shared.world.levels[level].random.next_int_between_inclusive(min, max);
            for _ in 0..clumps {
                let Some(spot) = self.spread_resin(level, pos) else {
                    continue;
                };
                let place = &mut self.shared.world.levels[level];
                place.play_sound(sound_id(RESIN_PLACE_SOUND), spot, 1.0, 1.0);
                place.block_game_event(BLOCK_PLACE, spot, Context::of(None, Some(state)));
                self.deliver_posted(level);
            }
        }
        let target = self.entities[level].get(id).map(|creaking| center(&creaking.bounding_box()));
        if let Some(heart) = self.shared.world.levels[level].creaking_heart_mut(pos) {
            heart.emitter = HURT_CALL_TOTAL_TICKS;
            heart.emitter_target = target;
        }
        self.send_level_events(level);
    }

    fn spread_resin(&mut self, level: usize, start: Pos) -> Option<Pos> {
        let mut nodes = VecDeque::from([(start, 0)]);
        let mut visited = HashSet::new();
        let mut count = 0;
        let logs = |state: BlockState| state.is_in_tag(PALE_OAK_LOGS);
        while let Some((pos, depth)) = nodes.pop_front() {
            if !visited.insert(pos) {
                continue;
            }
            if let Some(placed) = self.place_resin_around(level, pos) {
                return Some(placed);
            }
            count += 1;
            if count >= MAX_COUNT {
                return None;
            }
            if depth < MAX_DEPTH {
                let place = &mut self.shared.world.levels[level];
                let mut directions = Direction::ALL;
                shuffle(&mut directions, &mut place.random);
                for direction in directions {
                    let neighbour = direction.relative(pos);
                    if logs(place.block(neighbour)) {
                        nodes.push_back((neighbour, depth + 1));
                    }
                }
            }
        }
        None
    }

    fn place_resin_around(&mut self, level: usize, pos: Pos) -> Option<Pos> {
        let place = &mut self.shared.world.levels[level];
        if !place.block(pos).is_in_tag(PALE_OAK_LOGS) {
            return None;
        }
        let resin = named(RESIN_CLUMP);
        let mut directions = Direction::ALL;
        shuffle(&mut directions, &mut place.random);
        for direction in directions {
            let neighbour = direction.relative(pos);
            let mut state = place.block(neighbour);
            let face = direction.opposite().name();
            if state.is_air() {
                state = resin.default_state();
            } else if state.block() == named(WATER) && state.fluid_state().is_source() {
                state = with_bool(resin.default_state(), WATERLOGGED, true);
            }
            if state.block() == resin && !is_true(state, face) {
                place.set_block(neighbour, with_bool(state, face, true), UPDATE_ALL);
                return Some(neighbour);
            }
        }
        None
    }

    fn emit_creaking_heart_particles(&mut self, level: usize, pos: Pos, count: i32, towards: bool) {
        let Some(id) = self.creaking_protector(level, pos) else {
            return;
        };
        let color = if towards { TOWARDS_COLOR } else { AWAY_COLOR };
        let (spread, floor) = TRAIL_DURATION;
        for _ in 0..count {
            let Some(area) = self.entities[level].get(id).map(|creaking| creaking.bounding_box()) else {
                return;
            };
            let random = &mut self.shared.world.levels[level].random;
            let source: [f64; 3] = std::array::from_fn(|axis| area.min[axis] + random.next_double() * (area.max[axis] - area.min[axis]));
            let destination: [f64; 3] = std::array::from_fn(|axis| f64::from(pos[axis]) + random.next_double());
            let (source, destination) = if towards { (destination, source) } else { (source, destination) };
            let duration = random.next_int_bounded(spread) + floor;
            let trail = TrailParticle { position: source, target: destination, color, duration };
            self.send_forced_particles(level, source, &shown_trail_packet(&trail, true));
        }
    }

    fn remove_protector_now(&mut self, level: usize, pos: Pos, source: Option<&DamageSource>) {
        let Some(id) = self.creaking_protector(level, pos) else {
            return;
        };
        self.end_protector(level, id, source);
        if let Some(heart) = self.shared.world.levels[level].creaking_heart_mut(pos) {
            heart.clear();
        }
        self.shared.world.levels[level].block_entity_changed(pos);
    }

    pub(in crate::game) fn remove_protector(&mut self, level: usize, removal: ProtectorRemoval, blast: Option<&DamageSource>) {
        let bound = removal.protector.filter(|id| self.entities[level].get(*id).is_some_and(|creaking| !creaking.removed && creaking.uuid == removal.creaking));
        let Some(id) = bound.or_else(|| self.living_creaking(level, removal.creaking)) else {
            return;
        };
        let source = match removal.by {
            Remover::Torn => None,
            Remover::Player(player) => self
                .culprit_of(level, player)
                .map(|culprit| DamageSource { causing: Some(culprit.clone()), direct: Some(culprit), ..DamageSource::of(PLAYER_ATTACK.get()) }),
            Remover::Blast => blast.cloned(),
        };
        self.end_protector(level, id, source.as_ref());
    }

    fn end_protector(&mut self, level: usize, id: i32, source: Option<&DamageSource>) {
        match source {
            None => self.affect_mob(level, id, |creaking, _, effects| effects.extend(mob::creaking_tear_down(creaking))),
            Some(source) => self.affect_mob(level, id, |creaking, place, effects| mob::creaking_death_effects(creaking, source, place, effects)),
        };
    }

    pub(in crate::game) fn remove_blasted_protectors(&mut self, level: usize, damage: &DamageSource) {
        let effects = self.shared.world.levels[level].release();
        let (blasted, rest): (Vec<_>, Vec<_>) =
            effects.into_iter().partition(|effect| matches!(effect, crate::world::interaction::Effect::Protector(removal) if removal.by == Remover::Blast));
        for effect in blasted {
            if let crate::world::interaction::Effect::Protector(removal) = effect {
                self.remove_protector(level, removal, Some(damage));
            }
        }
        self.apply_level_effects(level, rest);
    }
}
