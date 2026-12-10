use calcite_data::effect_ids::DARKNESS;
use calcite_data::game_rule_ids::SPAWN_WARDENS;
use calcite_data::{BlockState, entity_type_id};
use calcite_random::RandomSource;
use calcite_world::SavedWardenTracker;

use super::Game;
use super::play::{Arena, EffectInstance, KillingBlow, PlayListener, PlayerAdvancements};
use super::play::body::Footstep;
use super::sounds::{SoundEvent, sound_id};
use super::spawning::{NearPlayers, Spawning, WardenSummons};
use calcite_java::uuid::uuid_to_string;
use crate::messages::ConnectionId;
use crate::physics::Aabb;
use crate::world::blocks::Pos;
use crate::world::game_events::{CatalystKill, is_shrieker};
use crate::world::interaction::{block_center, is_true};

const SHRIEKING: &str = "shrieking";
const CAN_SUMMON: &str = "can_summon";
const PEACEFUL: u8 = 0;
const WARDEN: &str = "minecraft:warden";
const WARDEN_SEARCH: f64 = 24.0;
const PLAYER_SEARCH: f64 = 16.0;
const MAX_WARNING: i32 = 4;
const WARNING_COOLDOWN: i32 = 200;
const REPLY_RANGE: i32 = 10;
const REPLY_VOLUME: f32 = 5.0;
const HOSTILE: i32 = 5;
const SHRIEKER_DARKNESS_RADIUS: f64 = 40.0;
const SUMMONING_LEVEL: i32 = 4;
const AGITATED_SOUND: &str = "minecraft:entity.warden.agitated";
const AGITATED_VOLUME: f32 = 5.0;
const DARKNESS_TICKS: i32 = 260;
const DARKNESS_LIMIT: i32 = 200;
const REPLIES: [&str; 4] = [
    "minecraft:entity.warden.nearby_close",
    "minecraft:entity.warden.nearby_closer",
    "minecraft:entity.warden.nearby_closest",
    "minecraft:entity.warden.listening_angry",
];

fn closer_than(a: [f64; 3], b: [f64; 3], distance: f64) -> bool {
    (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum::<f64>() < distance * distance
}

fn increase_warning(tracker: &mut SavedWardenTracker) {
    if tracker.cooldown_ticks <= 0 {
        tracker.ticks_since_last_warning = 0;
        tracker.cooldown_ticks = WARNING_COOLDOWN;
        tracker.warning_level = (tracker.warning_level + 1).clamp(0, MAX_WARNING);
    }
}

impl Game {
    pub(in crate::game) fn try_shriek(&mut self, level: usize, pos: Pos, player: u128) {
        let state = self.shared.world.levels[level].block(pos);
        let Some(trigger) = self.player_by_uuid(player) else {
            return;
        };
        if !is_shrieker(state.block()) || is_true(state, SHRIEKING) {
            return;
        }
        self.shared.world.levels[level].reset_shrieker_warning(pos);
        if self.can_respond(state) && !self.try_warn(level, pos, trigger) {
            return;
        }
        let source = self.player(trigger).map(|player| player.vibration_source());
        self.shared.world.levels[level].shriek(pos, state, source);
        self.send_level_events(level);
    }

    fn can_respond(&self, state: BlockState) -> bool {
        is_true(state, CAN_SUMMON) && self.shared.difficulty() != PEACEFUL && self.shared.world.rules.boolean(SPAWN_WARDENS)
    }

    fn try_warn(&mut self, level: usize, pos: Pos, trigger: ConnectionId) -> bool {
        if self.warden_nearby(level, pos) {
            return false;
        }
        let center = block_center(pos);
        let mut warned: Vec<ConnectionId> = self
            .in_game()
            .filter(|(_, player)| player.level_index() == level && !player.is_spectator() && player.is_alive())
            .filter(|(_, player)| closer_than(player.position(), center, PLAYER_SEARCH))
            .map(|(id, _)| id)
            .collect();
        if !warned.contains(&trigger) {
            warned.push(trigger);
        }
        let trackers: Vec<SavedWardenTracker> = warned.iter().filter_map(|&id| self.player(id)).map(|player| player.warden_tracker()).collect();
        if trackers.iter().any(|tracker| tracker.cooldown_ticks > 0) {
            return false;
        }
        let Some(mut highest) = trackers.into_iter().reduce(|kept, next| if next.warning_level > kept.warning_level { next } else { kept }) else {
            return false;
        };
        increase_warning(&mut highest);
        for &id in &warned {
            if let Some(player) = self.player_mut(id) {
                player.set_warden_tracker(highest);
            }
        }
        self.shared.world.levels[level].set_shrieker_warning(pos, highest.warning_level);
        true
    }

    fn warden_nearby(&self, level: usize, pos: Pos) -> bool {
        let Some(warden) = entity_type_id(WARDEN) else {
            return false;
        };
        let [x, y, z] = block_center(pos);
        let half = WARDEN_SEARCH;
        let area = Aabb::new([x - half, y - half, z - half], [x + half, y + half, z + half]);
        let store = &self.entities[level];
        store.search(&area).into_iter().filter_map(|id| store.get(id)).any(|entity| entity.kind == warden && !entity.removed)
    }

    pub(in crate::game) fn shrieker_respond(&mut self, level: usize, pos: Pos, state: BlockState, warning: i32) {
        if !self.can_respond(state) || warning <= 0 {
            return;
        }
        if warning < SUMMONING_LEVEL || self.summon_warden(level, pos).is_none() {
            self.play_warden_reply(level, pos, warning);
        }
        self.apply_darkness(level, block_center(pos), SHRIEKER_DARKNESS_RADIUS, None);
    }

    fn summon_warden(&mut self, level: usize, pos: Pos) -> Option<i32> {
        let players = NearPlayers::new(&self.shared.world.levels[level], &self.spawn_players(level));
        let difficulty = self.shared.difficulty();
        let (world, ids) = self.shared.world_and_ids();
        let clocks = &world.clocks;
        let mut spawning = Spawning { level: &mut world.levels[level], respawn: None, entities: &mut self.entities[level], players: &players, difficulty, clocks, ids, spawned: Vec::new() };
        let summons: WardenSummons = spawning.try_spawn_warden(pos);
        let agitated = sound_id(AGITATED_SOUND);
        for position in summons.agitated {
            self.play_footstep(level, &Footstep { sound: agitated.into(), volume: AGITATED_VOLUME, pitch: 1.0, position }, HOSTILE, None);
        }
        let warden = summons.warden?;
        self.start_tracking_entity(level, warden, None);
        Some(warden)
    }

    fn play_warden_reply(&mut self, level: usize, pos: Pos, warning: i32) {
        let Some(&name) = usize::try_from(warning - 1).ok().and_then(|index| REPLIES.get(index)) else {
            return;
        };
        let random = &mut self.shared.world.levels[level].random;
        let offset = pos.map(|axis| axis + random.next_int_bounded(2 * REPLY_RANGE + 1) - REPLY_RANGE);
        let position = offset.map(f64::from);
        self.play_sound(level, &SoundEvent { name, source: HOSTILE }, position, REPLY_VOLUME, 1.0);
    }

    pub(in crate::game) fn apply_darkness(&mut self, level: usize, center: [f64; 3], radius: f64, source: Option<(u128, calcite_loot::EntityFacts)>) {
        let darkness = EffectInstance::new(DARKNESS, DARKNESS_TICKS, 0, false, false);
        let source_team = source.as_ref().and_then(|(uuid, _)| self.scoreboard.team_of(&uuid_to_string(*uuid))).map(|team| team.name.clone());
        let darkened: Vec<ConnectionId> = self
            .in_game()
            .filter(|(_, player)| player.level_index() == level && player.takes_darkness(center, radius, &darkness, DARKNESS_LIMIT))
            .filter(|(_, player)| source_team.is_none() || self.scoreboard.team_of(&player.profile.name).map(|team| &team.name) != source_team.as_ref())
            .map(|(id, _)| id)
            .collect();
        for id in darkened {
            let mut others = Vec::new();
            self.with_arena(id, &mut others, |player, arena| player.add_effect_from(darkness.clone(), source.as_ref().map(|(_, facts)| facts), arena));
            self.broadcast_from(id, &others);
            self.flush_signals(id);
        }
    }

    pub(in crate::game) fn avoided_vibration(&mut self, player: u128) {
        self.trigger_player(player, PlayListener::trigger_avoid_vibration);
    }

    pub(in crate::game) fn killed_near_catalyst(&mut self, kill: CatalystKill) {
        let facts = |uuid: u128| self.target_by_uuid(uuid).and_then(|target| self.loot_facts(target));
        let Some(victim) = facts(kill.victim) else {
            return;
        };
        let blow = KillingBlow { kind: kill.blow.kind, source: kill.blow.causing.and_then(facts), direct: kill.blow.direct.and_then(facts) };
        self.trigger_player(kill.killer, |player, arena| player.trigger_kill(PlayerAdvancements::kill_mob_near_sculk_catalyst, (victim, &blow), arena));
    }

    pub(in crate::game) fn trigger_player(&mut self, player: u128, fire: impl FnOnce(&mut PlayListener, &mut Arena)) {
        let Some(id) = self.player_by_uuid(player) else {
            return;
        };
        let mut others = Vec::new();
        self.with_arena(id, &mut others, fire);
        self.broadcast_from(id, &others);
        self.flush_signals(id);
    }
}
