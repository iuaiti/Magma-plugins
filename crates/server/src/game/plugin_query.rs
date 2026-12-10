use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

use calcite_data::damage_type_ids::{GENERIC, GENERIC_KILL};
use calcite_data::{BlockState, GameRuleKind, damage_type_id, damage_types, game_rules};
use calcite_java::date::JavaDate;
use calcite_lighting::LightLayer;
use calcite_nbt::Tag;
use calcite_protocol::{Component, plain_text, play};
use calcite_world::{ChunkSave, HeightmapKind, MAX_SIZE, RuleValue, biome_registry};

use super::play::{DamageSource, PlayListener, Relatives};
use super::text::Text;
use super::undelivered::SystemChat;
use super::{Game, Listener, send, translatable};
use crate::log;
use crate::messages::{ConnectionId, Profile};
use crate::players::BanDetails;
use crate::plugin::bridge::{
    BanIpRequest, BanPlayerRequest, BannedIpRecord, BannedPlayerRecord, BorderSnapshot, ExpOp,
    GameRuleQueryValue, HostQuery, HostReply, LivePlayerState, ServerSummary,
    SpawnLocationSnapshot, TitleKind, WhitelistEntryRecord, WorldSnapshot,
};
use crate::plugin::state::{OpSnapshot, PlayerSnapshot, StoredNbtTree};

const DEFAULT_BORDER_DAMAGE_PER_BLOCK: f64 = 0.2;
const DEFAULT_BORDER_SAFE_ZONE: f64 = 5.0;
const DEFAULT_BORDER_WARNING_BLOCKS: i32 = 5;
const DEFAULT_BORDER_WARNING_TIME: i32 = 300;
const START_RAINING: u8 = 1;
const STOP_RAINING: u8 = 2;
const RAIN_LEVEL_CHANGE: u8 = 7;
const THUNDER_LEVEL_CHANGE: u8 = 8;

#[derive(Debug, Default)]
pub(super) struct PluginRuntimeState {
    pub custom_display_names: HashMap<ConnectionId, Tag>,
    pub custom_tab_names: HashMap<ConnectionId, Tag>,
    pub permission_overrides: HashMap<(ConnectionId, String), bool>,
    pub world_custom_data: HashMap<(usize, String, String), StoredNbtTree>,
}

impl PluginRuntimeState {
    pub fn remove_player(&mut self, id: ConnectionId) {
        self.custom_display_names.remove(&id);
        self.custom_tab_names.remove(&id);
        self.permission_overrides.retain(|(conn, _), _| *conn != id);
    }
}

fn canonical_ip(address: SocketAddr) -> String {
    match address.ip().to_canonical() {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => ip.to_string(),
    }
}

fn parse_expiry(expires_at_utc: Option<&str>, duration_seconds: Option<u64>) -> Option<JavaDate> {
    if let Some(iso) = expires_at_utc
        && let Some(date) = JavaDate::parse_iso(iso)
    {
        return Some(date);
    }
    duration_seconds.map(|secs| {
        let delta_ms = i64::try_from(secs)
            .unwrap_or(i64::MAX)
            .saturating_mul(1000);
        JavaDate(JavaDate::now().millis().saturating_add(delta_ms))
    })
}

fn resolve_damage_type_index(name: &str) -> usize {
    if let Some(id) = damage_type_id(name) {
        return id;
    }
    if let Some(stripped) = name.strip_prefix("minecraft:")
        && let Some(id) = damage_type_id(stripped)
    {
        return id;
    }
    if !name.contains(':') {
        let prefixed = format!("minecraft:{name}");
        if let Some(id) = damage_type_id(&prefixed) {
            return id;
        }
    }
    damage_types()
        .iter()
        .position(|entry| entry.name == name)
        .unwrap_or_else(|| GENERIC.get())
}

impl Game {
    pub(super) fn player_display_name_for(&self, id: ConnectionId, player: &PlayListener) -> Tag {
        self.plugin_state
            .custom_display_names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| player.display_name(&self.scoreboard))
    }

    pub(super) fn player_snapshot_for(
        &self,
        id: ConnectionId,
        player: &PlayListener,
    ) -> PlayerSnapshot {
        PlayerSnapshot {
            conn_id: id,
            uuid: player.profile.id,
            name: player.profile.name.clone(),
            op_level: self.shared.players.op_level(player.profile.id),
            display_name: self.player_display_name_for(id, player),
        }
    }

    fn world_snapshot(&self, level_index: usize) -> WorldSnapshot {
        let level = &self.shared.world.levels[level_index];
        WorldSnapshot {
            level_index,
            name: level.name.clone(),
            dimension: level.dimension_type.name.to_owned(),
            sea_level: level.sea_level,
            min_y: level.min_y(),
        }
    }

    fn find_level_by_name(&self, name: &str) -> Option<usize> {
        self.shared.world.levels.iter().position(|level| {
            level.name == name
                || level
                    .name
                    .strip_prefix("minecraft:")
                    .is_some_and(|short| short == name)
        })
    }

    pub(super) fn handle_plugin_query(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::GetServerSummary
            | HostQuery::GetAllPlayers
            | HostQuery::GetPlayerByName(_)
            | HostQuery::GetPlayerByUuid(_)
            | HostQuery::GetAllWorlds
            | HostQuery::GetWorldByName(_)
            | HostQuery::HasWorld(_)
            | HostQuery::GetPlayersInWorld(_)
            | HostQuery::GetPlayerCountInWorld(_)
            | HostQuery::SaveAll
            | HostQuery::BroadcastSystemMessage(_)
            | HostQuery::BroadcastTabList { .. } => self.query_server(query),

            HostQuery::IsOp(_)
            | HostQuery::GetOp(_)
            | HostQuery::GetPermissionLevel(_)
            | HostQuery::OpPlayer { .. }
            | HostQuery::DeopPlayer(_)
            | HostQuery::ListOps
            | HostQuery::IsPlayerBanned(_)
            | HostQuery::GetPlayerBan(_)
            | HostQuery::BanPlayer(_)
            | HostQuery::UnbanPlayer(_)
            | HostQuery::ListPlayerBans
            | HostQuery::IsIpBanned(_)
            | HostQuery::GetIpBan(_)
            | HostQuery::BanIp(_)
            | HostQuery::UnbanIp(_)
            | HostQuery::ListIpBans
            | HostQuery::WhitelistIsEnabled
            | HostQuery::WhitelistSetEnabled(_)
            | HostQuery::IsWhitelisted(_)
            | HostQuery::WhitelistAdd { .. }
            | HostQuery::WhitelistRemove(_)
            | HostQuery::WhitelistList => self.query_player_lists(query),

            HostQuery::WorldInfo(_)
            | HostQuery::WorldGetBlockStateId { .. }
            | HostQuery::WorldSetBlockState { .. }
            | HostQuery::WorldGetTimeOfDay(_)
            | HostQuery::WorldSetTimeOfDay { .. }
            | HostQuery::WorldGetAge
            | HostQuery::WorldGetSpawnLocation(_)
            | HostQuery::WorldGetHeight { .. }
            | HostQuery::WorldIsRaining(_)
            | HostQuery::WorldSetRaining { .. }
            | HostQuery::WorldIsThundering(_)
            | HostQuery::WorldSetThundering { .. }
            | HostQuery::WorldBroadcastSystemMessage { .. }
            | HostQuery::WorldGetLight { .. }
            | HostQuery::WorldGetBiomeName { .. }
            | HostQuery::WorldGetGameRule(_)
            | HostQuery::WorldSetGameRule { .. }
            | HostQuery::WorldSave(_)
            | HostQuery::WorldCustomDataGet { .. }
            | HostQuery::WorldCustomDataSet { .. }
            | HostQuery::WorldCustomDataRemove { .. }
            | HostQuery::WorldCustomDataHas { .. }
            | HostQuery::WorldBorderGet(_)
            | HostQuery::WorldBorderSetCenter { .. }
            | HostQuery::WorldBorderSetSize { .. }
            | HostQuery::WorldBorderSetWarningDistance { .. }
            | HostQuery::WorldBorderSetWarningTime { .. }
            | HostQuery::WorldBorderSetDamageBuffer { .. }
            | HostQuery::WorldBorderSetDamageAmount { .. }
            | HostQuery::WorldBorderContains { .. }
            | HostQuery::WorldBorderReset(_) => self.query_world(query),

            _ => self.query_player(query),
        }
    }

    fn query_server(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::GetServerSummary => HostReply::ServerSummary(Box::new(ServerSummary {
                player_count: u32::try_from(self.joined.len()).unwrap_or(u32::MAX),
                difficulty: self.shared.difficulty(),
                whitelist: self.shared.properties.white_list,
            })),
            HostQuery::GetAllPlayers => {
                let players = self
                    .in_game()
                    .map(|(id, player)| self.player_snapshot_for(id, player))
                    .collect();
                HostReply::Players(players)
            }
            HostQuery::GetPlayerByName(name) => {
                let found = self
                    .player_by_name(&name)
                    .and_then(|id| self.player(id).map(|p| self.player_snapshot_for(id, p)));
                HostReply::Player(found)
            }
            HostQuery::GetPlayerByUuid(uuid) => {
                let found = self
                    .player_by_uuid(uuid)
                    .and_then(|id| self.player(id).map(|p| self.player_snapshot_for(id, p)));
                HostReply::Player(found)
            }
            HostQuery::GetAllWorlds => {
                let worlds = (0..self.shared.world.levels.len())
                    .map(|index| self.world_snapshot(index))
                    .collect();
                HostReply::Worlds(worlds)
            }
            HostQuery::GetWorldByName(name) => {
                HostReply::World(self.find_level_by_name(&name).map(|i| self.world_snapshot(i)))
            }
            HostQuery::HasWorld(name) => HostReply::Bool(self.find_level_by_name(&name).is_some()),
            HostQuery::GetPlayersInWorld(level) => {
                let players = self
                    .in_game()
                    .filter(|(_, player)| player.level_index() == level)
                    .map(|(id, player)| self.player_snapshot_for(id, player))
                    .collect();
                HostReply::Players(players)
            }
            HostQuery::GetPlayerCountInWorld(level) => {
                let count = self
                    .in_game()
                    .filter(|(_, player)| player.level_index() == level)
                    .count();
                HostReply::U32(u32::try_from(count).unwrap_or(u32::MAX))
            }
            HostQuery::SaveAll => {
                self.save_everything(ChunkSave::Flush, true);
                HostReply::Result(Ok(()))
            }
            HostQuery::BroadcastSystemMessage(message) => {
                self.broadcast_system_message(&message);
                HostReply::Unit
            }
            HostQuery::BroadcastTabList { header, footer } => {
                self.broadcast(&play::tab_list(&header, &footer));
                HostReply::Unit
            }
            _ => HostReply::Unavailable,
        }
    }

    fn query_player_lists(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::IsOp(uuid) => HostReply::Bool(self.shared.players.is_op(uuid)),
            HostQuery::GetOp(uuid) => {
                let found = self
                    .shared
                    .players
                    .op_entries()
                    .into_iter()
                    .find(|entry| entry.user.id == uuid)
                    .map(|entry| OpSnapshot {
                        uuid: entry.user.id,
                        name: entry.user.name,
                        level: entry.level,
                        bypasses_player_limit: entry.bypasses_player_limit,
                    });
                HostReply::Op(found)
            }
            HostQuery::GetPermissionLevel(uuid) => {
                HostReply::U8(self.shared.players.op_level(uuid))
            }
            HostQuery::OpPlayer {
                name,
                uuid,
                level,
                bypasses_player_limit,
            } => {
                let profile = Profile {
                    id: uuid,
                    name,
                    properties: Vec::new(),
                };
                self.shared
                    .players
                    .op_with(&profile, level.min(4), Some(bypasses_player_limit));
                if let Some(id) = self.player_by_uuid(uuid) {
                    self.send_player_permission_level(id);
                }
                HostReply::Unit
            }
            HostQuery::DeopPlayer(uuid) => {
                let removed = self.shared.players.deop(uuid);
                if removed && let Some(id) = self.player_by_uuid(uuid) {
                    self.send_player_permission_level(id);
                }
                self.kick_unlisted_players();
                HostReply::Bool(removed)
            }
            HostQuery::ListOps => {
                let ops = self
                    .shared
                    .players
                    .op_entries()
                    .into_iter()
                    .map(|entry| OpSnapshot {
                        uuid: entry.user.id,
                        name: entry.user.name,
                        level: entry.level,
                        bypasses_player_limit: entry.bypasses_player_limit,
                    })
                    .collect();
                HostReply::Ops(ops)
            }
            HostQuery::IsPlayerBanned(uuid) => HostReply::Bool(self.shared.players.is_banned(uuid)),
            HostQuery::GetPlayerBan(uuid) => {
                let found = self
                    .shared
                    .players
                    .user_ban_entries()
                    .into_iter()
                    .find(|entry| entry.user.id == uuid)
                    .map(|entry| {
                        Box::new(BannedPlayerRecord {
                            uuid: entry.user.id,
                            name: entry.user.name.clone(),
                            created: entry.details.created().format_iso(),
                            source: entry.details.source.clone(),
                            expires: entry.details.expires.map(JavaDate::format_iso),
                            reason: entry.details.reason.clone().unwrap_or_default(),
                        })
                    });
                HostReply::PlayerBan(found)
            }
            HostQuery::BanPlayer(req) => self.handle_ban_player(*req),
            HostQuery::UnbanPlayer(uuid) => {
                let target = self
                    .shared
                    .players
                    .user_ban_entries()
                    .into_iter()
                    .find(|entry| entry.user.id == uuid)
                    .map(|entry| entry.user.clone());
                let removed = target.is_some_and(|profile| self.shared.players.pardon(&profile));
                HostReply::Bool(removed)
            }
            HostQuery::ListPlayerBans => {
                let entries = self
                    .shared
                    .players
                    .user_ban_entries()
                    .into_iter()
                    .map(|entry| BannedPlayerRecord {
                        uuid: entry.user.id,
                        name: entry.user.name.clone(),
                        created: entry.details.created().format_iso(),
                        source: entry.details.source.clone(),
                        expires: entry.details.expires.map(JavaDate::format_iso),
                        reason: entry.details.reason.clone().unwrap_or_default(),
                    })
                    .collect();
                HostReply::PlayerBans(entries)
            }
            HostQuery::IsIpBanned(ip) => HostReply::Bool(self.shared.players.is_ip_banned(&ip)),
            HostQuery::GetIpBan(ip) => {
                let found = self
                    .shared
                    .players
                    .ip_ban_entries()
                    .into_iter()
                    .find(|(entry_ip, _)| *entry_ip == ip)
                    .map(|(entry_ip, details)| {
                        Box::new(BannedIpRecord {
                            ip: entry_ip.to_owned(),
                            created: details.created().format_iso(),
                            source: details.source.clone(),
                            expires: details.expires.map(JavaDate::format_iso),
                            reason: details.reason.clone().unwrap_or_default(),
                        })
                    });
                HostReply::IpBan(found)
            }
            HostQuery::BanIp(req) => self.handle_ban_ip(*req),
            HostQuery::UnbanIp(ip) => HostReply::Bool(self.shared.players.pardon_ip(&ip)),
            HostQuery::ListIpBans => {
                let entries = self
                    .shared
                    .players
                    .ip_ban_entries()
                    .into_iter()
                    .map(|(ip, details)| BannedIpRecord {
                        ip: ip.to_owned(),
                        created: details.created().format_iso(),
                        source: details.source.clone(),
                        expires: details.expires.map(JavaDate::format_iso),
                        reason: details.reason.clone().unwrap_or_default(),
                    })
                    .collect();
                HostReply::IpBans(entries)
            }
            HostQuery::WhitelistIsEnabled => HostReply::Bool(self.shared.properties.white_list),
            HostQuery::WhitelistSetEnabled(enabled) => {
                self.shared.properties.set_white_list(enabled);
                if enabled {
                    self.kick_unlisted_players();
                }
                HostReply::Unit
            }
            HostQuery::IsWhitelisted(uuid) => {
                HostReply::Bool(self.shared.players.is_whitelisted(uuid))
            }
            HostQuery::WhitelistAdd { name, uuid } => {
                if self.shared.players.is_whitelisted(uuid) {
                    HostReply::Bool(false)
                } else {
                    self.shared.players.add_to_whitelist(&Profile {
                        id: uuid,
                        name,
                        properties: Vec::new(),
                    });
                    HostReply::Bool(true)
                }
            }
            HostQuery::WhitelistRemove(uuid) => {
                let found = self
                    .shared
                    .players
                    .whitelist_entries()
                    .into_iter()
                    .find(|profile| profile.id == uuid);
                let removed = found
                    .is_some_and(|profile| self.shared.players.remove_from_whitelist(&profile));
                if removed {
                    self.kick_unlisted_players();
                }
                HostReply::Bool(removed)
            }
            HostQuery::WhitelistList => {
                let entries = self
                    .shared
                    .players
                    .whitelist_entries()
                    .into_iter()
                    .map(|profile| WhitelistEntryRecord {
                        uuid: profile.id,
                        name: profile.name,
                    })
                    .collect();
                HostReply::Whitelist(entries)
            }
            _ => HostReply::Unavailable,
        }
    }

    fn handle_ban_player(&mut self, req: BanPlayerRequest) -> HostReply {
        let expires = parse_expiry(req.expires_at_utc.as_deref(), req.duration_seconds);
        let source = req.source.unwrap_or_else(|| "Plugin".to_owned());
        let reason_text = req.reason.as_ref().map(plain_text);
        let details = BanDetails::timed(source, reason_text, expires);
        let profile = Profile {
            id: req.uuid,
            name: req.name.clone(),
            properties: Vec::new(),
        };
        let added = self.shared.players.ban(&profile, details);
        if req.log_to_console && added {
            log::info(&format!("Banned player {}", req.name));
        }
        if req.kick_if_online
            && let Some(id) = self.player_by_uuid(req.uuid)
        {
            let reason = req
                .reason
                .map(Component::Tag)
                .unwrap_or_else(|| translatable("multiplayer.disconnect.banned"));
            self.disconnect(id, reason);
        }
        HostReply::Unit
    }

    fn handle_ban_ip(&mut self, req: BanIpRequest) -> HostReply {
        let expires = parse_expiry(req.expires_at_utc.as_deref(), req.duration_seconds);
        let source = req.source.unwrap_or_else(|| "Plugin".to_owned());
        let reason_text = req.reason.as_ref().map(plain_text);
        let details = BanDetails::timed(source, reason_text, expires);
        let added = self.shared.players.ban_ip(&req.ip, details);
        if req.log_to_console && added {
            log::info(&format!("Banned IP {}", req.ip));
        }
        if req.kick_matching_players {
            let matching: Vec<ConnectionId> = self
                .in_game()
                .map(|(id, _)| id)
                .filter(|id| canonical_ip(self.peers[id].address) == req.ip)
                .collect();
            let reason = req
                .reason
                .map(Component::Tag)
                .unwrap_or_else(|| translatable("multiplayer.disconnect.ip_banned"));
            for id in matching {
                self.disconnect(id, reason.clone());
            }
        }
        HostReply::Unit
    }

    fn query_world(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::WorldInfo(level) => HostReply::World(
                (level < self.shared.world.levels.len()).then(|| self.world_snapshot(level)),
            ),
            HostQuery::WorldGetBlockStateId { level, pos } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                HostReply::U16(self.shared.world.levels[level].block(pos).id())
            }
            HostQuery::WorldSetBlockState {
                level,
                pos,
                state_id,
                flags,
            } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Result(Err(format!("unknown world level index {level}")));
                }
                let Some(state) = BlockState::from_id(state_id) else {
                    return HostReply::Result(Err(format!("unknown block state id {state_id}")));
                };
                let changed = self.shared.world.levels[level].set_block(pos, state, flags);
                self.broadcast_block_changes(level);
                HostReply::Bool(changed)
            }
            HostQuery::WorldGetTimeOfDay(level) => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                let ticks = world_level
                    .dimension_type
                    .default_clock
                    .and_then(|name| self.shared.world.clocks.id_of(name))
                    .map_or(0, |clock| self.shared.world.clocks.state(clock).total_ticks);
                HostReply::U64(u64::try_from(ticks.max(0)).unwrap_or(0))
            }
            HostQuery::WorldSetTimeOfDay { level, time } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                if let Some(clock) = world_level
                    .dimension_type
                    .default_clock
                    .and_then(|name| self.shared.world.clocks.id_of(name))
                {
                    self.modify_clock(clock, |state| {
                        state.total_ticks = i64::try_from(time).unwrap_or(i64::MAX);
                        state.partial_tick = 0.0;
                    });
                }
                HostReply::Unit
            }
            HostQuery::WorldGetAge => {
                let age = u64::try_from(self.shared.world.data.game_time.max(0)).unwrap_or(0);
                HostReply::U64(age)
            }
            HostQuery::WorldGetSpawnLocation(level) => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                let spawn = &self.shared.world.respawn_data;
                HostReply::SpawnLocation(SpawnLocationSnapshot {
                    x: spawn.x,
                    y: spawn.y,
                    z: spawn.z,
                    yaw: spawn.yaw,
                    pitch: spawn.pitch,
                })
            }
            HostQuery::WorldGetHeight {
                level,
                x,
                z,
                motion_blocking,
            } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                let kind = if motion_blocking {
                    HeightmapKind::MotionBlocking
                } else {
                    HeightmapKind::WorldSurface
                };
                HostReply::I32(world_level.height(kind, x, z))
            }
            HostQuery::WorldIsRaining(level) => self
                .shared
                .world
                .levels
                .get(level)
                .map_or(HostReply::Unavailable, |l| {
                    HostReply::Bool(l.weather.is_raining())
                }),
            HostQuery::WorldSetRaining { level, raining } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                let thundering = self.shared.world.weather.thundering();
                self.apply_plugin_weather(level, raining, thundering);
                HostReply::Unit
            }
            HostQuery::WorldIsThundering(level) => self
                .shared
                .world
                .levels
                .get(level)
                .map_or(HostReply::Unavailable, |l| {
                    HostReply::Bool(l.weather.is_thundering())
                }),
            HostQuery::WorldSetThundering { level, thundering } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                let raining = self.shared.world.weather.raining();
                self.apply_plugin_weather(level, raining, thundering);
                HostReply::Unit
            }
            HostQuery::WorldBroadcastSystemMessage {
                level,
                message,
                overlay,
            } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                let chat = SystemChat::new(&message, overlay);
                for (conn_id, player) in self.in_game() {
                    if player.level_index() == level && player.accepts_system_chat() {
                        self.send_system_chat(conn_id, &chat);
                    }
                }
                HostReply::Unit
            }
            HostQuery::WorldGetLight { level, pos, sky } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                let layer = if sky {
                    LightLayer::Sky
                } else {
                    LightLayer::Block
                };
                let value = u8::try_from(world_level.brightness(layer, pos).clamp(0, 15)).unwrap_or(0);
                HostReply::U8(value)
            }
            HostQuery::WorldGetBiomeName { level, pos } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                let name = world_level
                    .biome_id(pos)
                    .and_then(|id| biome_registry().get(id as usize).copied())
                    .unwrap_or("minecraft:plains");
                HostReply::String(name.to_owned())
            }
            HostQuery::WorldGetGameRule(name) => {
                let Some(id) = game_rules().iter().position(|rule| rule.name == name) else {
                    return HostReply::Unavailable;
                };
                match self.shared.world.rules.get(id) {
                    Some(RuleValue::Bool(v)) => HostReply::GameRule(GameRuleQueryValue::Bool(v)),
                    Some(RuleValue::Int(v)) => HostReply::GameRule(GameRuleQueryValue::Int(v)),
                    None => HostReply::Unavailable,
                }
            }
            HostQuery::WorldSetGameRule { name, value } => {
                let Some((id, rule)) = game_rules()
                    .iter()
                    .enumerate()
                    .find(|(_, rule)| rule.name == name && rule.enabled)
                else {
                    return HostReply::Result(Err(format!("unknown game rule '{name}'")));
                };
                let mapped = match (rule.kind, value) {
                    (GameRuleKind::Bool { .. }, GameRuleQueryValue::Bool(v)) => RuleValue::Bool(v),
                    (GameRuleKind::Int(int_rule), GameRuleQueryValue::Int(v))
                        if int_rule.admits(v) =>
                    {
                        RuleValue::Int(v)
                    }
                    _ => {
                        return HostReply::Result(Err(format!(
                            "invalid value {value:?} for game rule '{name}'"
                        )));
                    }
                };
                self.set_game_rule(id, mapped);
                HostReply::Unit
            }
            HostQuery::WorldSave(level) => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Result(Err(format!("unknown world level index {level}")));
                }
                self.save_everything(ChunkSave::Flush, true);
                HostReply::Result(Ok(()))
            }
            HostQuery::WorldCustomDataGet {
                level,
                namespace,
                key,
            } => HostReply::CustomData(
                self.plugin_state
                    .world_custom_data
                    .get(&(level, namespace, key))
                    .cloned()
                    .map(Box::new),
            ),
            HostQuery::WorldCustomDataSet {
                level,
                namespace,
                key,
                value,
            } => {
                self.plugin_state
                    .world_custom_data
                    .insert((level, namespace, key), *value);
                HostReply::Unit
            }
            HostQuery::WorldCustomDataRemove {
                level,
                namespace,
                key,
            } => {
                self.plugin_state
                    .world_custom_data
                    .remove(&(level, namespace, key));
                HostReply::Unit
            }
            HostQuery::WorldCustomDataHas {
                level,
                namespace,
                key,
            } => HostReply::Bool(
                self.plugin_state
                    .world_custom_data
                    .contains_key(&(level, namespace, key)),
            ),
            _ => self.query_world_border(query),
        }
    }

    fn apply_plugin_weather(&mut self, level_index: usize, raining: bool, thundering: bool) {
        let thundering = raining && thundering;
        let clear_time = if raining || thundering { 0 } else { 6000 };
        self.shared
            .world
            .weather
            .set(clear_time, 0, 0, raining, thundering);
        let level = &mut self.shared.world.levels[level_index];
        let rain = if level.weather.can_have_weather && raining {
            1.0
        } else {
            0.0
        };
        let thunder = if rain > 0.0 && thundering { 1.0 } else { 0.0 };
        level.weather.old_rain = rain;
        level.weather.rain = rain;
        level.weather.old_thunder = thunder;
        level.weather.thunder = thunder;
        let toggle = if rain > 0.0 {
            START_RAINING
        } else {
            STOP_RAINING
        };
        self.broadcast_in_level(level_index, &play::game_event(toggle, 0.0));
        self.broadcast_in_level(level_index, &play::game_event(RAIN_LEVEL_CHANGE, rain));
        self.broadcast_in_level(
            level_index,
            &play::game_event(THUNDER_LEVEL_CHANGE, thunder),
        );
    }

    fn query_world_border(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::WorldBorderGet(level) => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                let border = &world_level.border;
                let (center_x, center_z) = border.center();
                HostReply::Border(Box::new(BorderSnapshot {
                    center_x,
                    center_z,
                    size: border.size(),
                    target_size: border.lerp_target(),
                    target_speed: border.lerp_time(),
                    warning_distance: border.warning_blocks(),
                    warning_time: border.warning_time(),
                    damage_buffer: border.safe_zone(),
                    damage_amount: border.damage_per_block(),
                }))
            }
            HostQuery::WorldBorderSetCenter { level, x, z } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                world_level.border.set_center(x, z);
                self.broadcast_in_level(level, &play::set_border_center(x, z));
                HostReply::Unit
            }
            HostQuery::WorldBorderSetSize { level, size, ticks } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                let border = &mut world_level.border;
                let packet = if ticks > 0 {
                    border.lerp_size_between(border.size(), size, ticks);
                    play::set_border_lerp_size(
                        border.size(),
                        border.lerp_target(),
                        border.lerp_time(),
                    )
                } else {
                    border.set_size(size);
                    play::set_border_size(border.lerp_target())
                };
                self.broadcast_in_level(level, &packet);
                HostReply::Unit
            }
            HostQuery::WorldBorderSetWarningDistance { level, distance } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                world_level.border.set_warning_blocks(distance);
                self.broadcast_in_level(level, &play::set_border_warning_distance(distance));
                HostReply::Unit
            }
            HostQuery::WorldBorderSetWarningTime { level, ticks } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                world_level.border.set_warning_time(ticks);
                self.broadcast_in_level(level, &play::set_border_warning_delay(ticks));
                HostReply::Unit
            }
            HostQuery::WorldBorderSetDamageBuffer { level, buffer } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                world_level.border.set_safe_zone(buffer);
                HostReply::Unit
            }
            HostQuery::WorldBorderSetDamageAmount { level, damage } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                world_level.border.set_damage_per_block(damage);
                HostReply::Unit
            }
            HostQuery::WorldBorderContains { level, x, z } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                HostReply::Bool(world_level.border.distance_to_edge(x, z) >= 0.0)
            }
            HostQuery::WorldBorderReset(level) => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                let border = &mut world_level.border;
                border.set_center(0.0, 0.0);
                border.set_size(MAX_SIZE);
                border.set_damage_per_block(DEFAULT_BORDER_DAMAGE_PER_BLOCK);
                border.set_safe_zone(DEFAULT_BORDER_SAFE_ZONE);
                border.set_warning_blocks(DEFAULT_BORDER_WARNING_BLOCKS);
                border.set_warning_time(DEFAULT_BORDER_WARNING_TIME);
                let target = border.lerp_target();
                self.broadcast_in_level(level, &play::set_border_center(0.0, 0.0));
                self.broadcast_in_level(level, &play::set_border_size(target));
                self.broadcast_in_level(
                    level,
                    &play::set_border_warning_distance(DEFAULT_BORDER_WARNING_BLOCKS),
                );
                self.broadcast_in_level(
                    level,
                    &play::set_border_warning_delay(DEFAULT_BORDER_WARNING_TIME),
                );
                HostReply::Unit
            }
            _ => HostReply::Unavailable,
        }
    }

    fn query_player(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::PlayerGetState(conn_id) => {
                let Some(peer) = self.peers.get(&conn_id) else {
                    return HostReply::PlayerState(None);
                };
                let Listener::Play(player) = &peer.listener else {
                    return HostReply::PlayerState(None);
                };
                let snapshot = self.player_snapshot_for(conn_id, player);
                let [x, y, z] = player.position();
                let [yaw, pitch] = player.rotation();
                let level_index = player.level_index();
                let world_name = self
                    .shared
                    .world
                    .levels
                    .get(level_index)
                    .map(|l| l.name.clone())
                    .unwrap_or_else(|| "minecraft:overworld".to_owned());
                let info = player.client_information();
                let (food_level, saturation, exhaustion) = player.food_snapshot();
                let (exp_level, exp_progress, exp_points) = player.experience_snapshot();
                let abilities = player.abilities_snapshot();
                let state = LivePlayerState {
                    snapshot,
                    position: (x, y, z),
                    yaw,
                    pitch,
                    level_index,
                    world_name,
                    game_mode: player.game_mode,
                    locale: info.language.clone(),
                    ping: u32::try_from(player.latency().max(0)).unwrap_or(0),
                    ip: canonical_ip(peer.address),
                    tab_list_name: self.plugin_state.custom_tab_names.get(&conn_id).cloned(),
                    team: self
                        .scoreboard
                        .team_of(&player.profile.name)
                        .map(|team| team.name.clone()),
                    selected_slot: player.selected_hotbar_slot(),
                    health: player.health_value(),
                    max_health: player.max_health_value(),
                    food_level,
                    saturation,
                    exhaustion,
                    absorption: player.absorption_value(),
                    freeze_ticks: player.freeze_ticks_value(),
                    exp_level,
                    exp_progress,
                    exp_points,
                    invulnerable: abilities.invulnerable,
                    flying: abilities.flying,
                    allow_flying: abilities.may_fly,
                    creative: abilities.instabuild,
                    allow_modify_world: abilities.may_build,
                    fly_speed: abilities.flying_speed,
                    walk_speed: abilities.walking_speed,
                    brand: player.client_brand().to_owned(),
                    view_distance: u8::try_from(info.view_distance.max(0)).unwrap_or(0),
                    chat_mode: info.chat_visibility,
                    chat_colors: info.chat_colors,
                    skin_parts: info.model_customisation,
                    main_hand: info.main_hand,
                    text_filtering: info.text_filtering,
                    server_listing: info.allows_listing,
                };
                HostReply::PlayerState(Some(Box::new(state)))
            }
            HostQuery::PlayerSetGameMode { conn_id, mode } => {
                HostReply::Bool(self.set_game_mode(conn_id, mode))
            }
            HostQuery::PlayerSetPermissionLevel { conn_id, level } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let profile = player.profile.clone();
                if level == 0 {
                    self.shared.players.deop(profile.id);
                } else {
                    self.shared.players.op_with(&profile, level.min(4), None);
                }
                self.send_player_permission_level(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerSetPermission {
                conn_id,
                node,
                value,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                if let Some(allowed) = value {
                    self.plugin_state
                        .permission_overrides
                        .insert((conn_id, node), allowed);
                } else {
                    self.plugin_state
                        .permission_overrides
                        .remove(&(conn_id, node));
                }
                HostReply::Unit
            }
            HostQuery::PlayerGetPermissionOverride { conn_id, node } => HostReply::OptBool(
                self.plugin_state
                    .permission_overrides
                    .get(&(conn_id, node))
                    .copied(),
            ),
            HostQuery::PlayerSetDisplayName { conn_id, name } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.plugin_state
                    .custom_display_names
                    .insert(conn_id, name);
                HostReply::Unit
            }
            HostQuery::PlayerSetTabListName { conn_id, name } => {
                let Some(uuid) = self.player(conn_id).map(PlayListener::uuid) else {
                    return HostReply::Unavailable;
                };
                match name {
                    Some(tag) => {
                        self.plugin_state.custom_tab_names.insert(conn_id, tag);
                    }
                    None => {
                        self.plugin_state.custom_tab_names.remove(&conn_id);
                    }
                }
                let packet = play::player_info_display_name(
                    uuid,
                    self.plugin_state.custom_tab_names.get(&conn_id),
                );
                self.broadcast(&packet);
                HostReply::Unit
            }
            HostQuery::PlayerSendSystemMessage {
                conn_id,
                message,
                overlay,
            } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                if player.accepts_system_chat() {
                    self.send_system_chat(conn_id, &SystemChat::new(&message, overlay));
                }
                HostReply::Unit
            }
            HostQuery::PlayerSetTabListHeaderFooter {
                conn_id,
                header,
                footer,
            } => {
                let Some(peer) = self.peers.get(&conn_id) else {
                    return HostReply::Unavailable;
                };
                if !matches!(peer.listener, Listener::Play(_)) {
                    return HostReply::Unavailable;
                }
                send(&peer.commands, play::tab_list(&header, &footer));
                HostReply::Unit
            }
            HostQuery::PlayerShowTitle {
                conn_id,
                kind,
                text,
            } => {
                let Some(peer) = self.peers.get(&conn_id) else {
                    return HostReply::Unavailable;
                };
                if !matches!(peer.listener, Listener::Play(_)) {
                    return HostReply::Unavailable;
                }
                let packet = match kind {
                    TitleKind::Title => play::set_title_text(&text),
                    TitleKind::Subtitle => play::set_subtitle_text(&text),
                    TitleKind::ActionBar => play::set_action_bar_text(&text),
                };
                send(&peer.commands, packet);
                HostReply::Unit
            }
            HostQuery::PlayerSendTitleAnimation {
                conn_id,
                fade_in,
                stay,
                fade_out,
            } => {
                let Some(peer) = self.peers.get(&conn_id) else {
                    return HostReply::Unavailable;
                };
                if !matches!(peer.listener, Listener::Play(_)) {
                    return HostReply::Unavailable;
                }
                send(
                    &peer.commands,
                    play::set_titles_animation(fade_in, stay, fade_out),
                );
                HostReply::Unit
            }
            HostQuery::PlayerSendBlockChange {
                conn_id,
                pos,
                state_id,
            } => {
                let shared = &self.shared;
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                if let Some(id) = state_id {
                    let Some(state) = BlockState::from_id(id) else {
                        return HostReply::Result(Err(format!("unknown block state id {id}")));
                    };
                    player.send_transient_block_update(&peer.commands, pos, state);
                } else {
                    player.resend_block_at(&peer.commands, shared, pos);
                }
                HostReply::Unit
            }
            HostQuery::PlayerSendHurtAnimation { conn_id, yaw } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let packet = play::hurt_animation(player.entity_id(), yaw);
                self.broadcast_in_level(player.level_index(), &packet);
                HostReply::Unit
            }
            HostQuery::PlayerTeleport {
                conn_id,
                level,
                pos,
                yaw,
                pitch,
            } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                let Some(rotation) = self.player(conn_id).map(|player| {
                    let [cur_yaw, cur_pitch] = player.rotation();
                    [yaw.unwrap_or(cur_yaw), pitch.unwrap_or(cur_pitch)]
                }) else {
                    return HostReply::Unavailable;
                };
                self.set_camera(conn_id, None);
                if self
                    .player(conn_id)
                    .is_some_and(|player| player.is_sleeping())
                {
                    self.wake_up(conn_id, true);
                }
                if self
                    .player(conn_id)
                    .is_some_and(|player| player.is_removed())
                {
                    return HostReply::Unit;
                }
                if self
                    .player(conn_id)
                    .is_some_and(|player| player.level_index() != level)
                {
                    self.teleport_player_across(conn_id, level, (pos, rotation, Relatives::NONE));
                    return HostReply::Unit;
                }
                self.remove_player_vehicle(conn_id);
                if let Some(peer) = self.peers.get_mut(&conn_id)
                    && let Listener::Play(player) = &mut peer.listener
                {
                    player.teleport(&self.shared, &peer.commands, pos, rotation, Relatives::NONE);
                    let (entity, placed) = (player.entity_id(), player.position());
                    self.entities[level].move_player(entity, placed);
                }
                self.flush_signals(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerKick {
                conn_id,
                reason,
                log_to_console,
            } => {
                let Some(name) = self.player(conn_id).map(|p| p.profile.name.clone()) else {
                    return HostReply::Unavailable;
                };
                if log_to_console {
                    log::info(&format!("Kicking {name}: {}", plain_text(&reason)));
                }
                self.disconnect(conn_id, Component::Tag(reason));
                HostReply::Unit
            }
            HostQuery::PlayerSetHealth { conn_id, health } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.set_health_live(&peer.commands, health);
                HostReply::Unit
            }
            HostQuery::PlayerSetMaxHealth {
                conn_id,
                max_health,
            } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.set_max_health_live(&peer.commands, max_health);
                HostReply::Unit
            }
            HostQuery::PlayerHeal { conn_id, amount } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.heal_live(&peer.commands, amount);
                HostReply::Unit
            }
            HostQuery::PlayerDamage {
                conn_id,
                amount,
                damage_type,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let kind = resolve_damage_type_index(&damage_type);
                let mut others = Vec::new();
                self.with_arena(conn_id, &mut others, |player, arena| {
                    player.hurt(&DamageSource::of(kind), amount, arena)
                });
                self.broadcast_from(conn_id, &others);
                self.flush_signals(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerKill(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let mut others = Vec::new();
                self.with_arena(conn_id, &mut others, |player, arena| {
                    player.hurt(&DamageSource::of(GENERIC_KILL.get()), f32::MAX, arena)
                });
                self.broadcast_from(conn_id, &others);
                self.flush_signals(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerSetFood {
                conn_id,
                level,
                saturation,
                exhaustion,
            } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.set_food_live(&peer.commands, level, saturation, exhaustion);
                HostReply::Unit
            }
            HostQuery::PlayerSetAbsorption { conn_id, amount } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.set_absorption_live(amount);
                HostReply::Unit
            }
            HostQuery::PlayerSetFreezeTicks { conn_id, ticks } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.set_freeze_ticks_live(ticks);
                HostReply::Unit
            }
            HostQuery::PlayerModifyExp { conn_id, op } => {
                let mut level_up = None;
                let mut sound_pos = None;
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                match op {
                    ExpOp::SetLevel(level) => player.set_experience_levels(level),
                    ExpOp::SetProgress(progress) => player.set_experience_progress_live(progress),
                    ExpOp::SetPoints(points) => {
                        let _ = player.set_experience_points(points);
                    }
                    ExpOp::AddLevels(levels) => {
                        if let Some(vol) = player.give_experience_levels(levels) {
                            level_up = Some(vol);
                            sound_pos = Some((player.level_index(), player.position()));
                        }
                    }
                    ExpOp::AddPoints(points) => {
                        if let Some(vol) = player.give_experience_points(points) {
                            level_up = Some(vol);
                            sound_pos = Some((player.level_index(), player.position()));
                        }
                    }
                }
                player.force_sync_experience(&peer.commands);
                if let (Some(volume), Some((level_idx, pos))) = (level_up, sound_pos) {
                    self.play_sound(
                        level_idx,
                        &super::sounds::LEVEL_UP,
                        pos,
                        volume,
                        super::sounds::LEVEL_UP_PITCH,
                    );
                }
                HostReply::Unit
            }
            HostQuery::PlayerSetAbilities { conn_id, update } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.update_abilities_live(&peer.commands, &update);
                HostReply::Unit
            }
            _ => HostReply::Unavailable,
        }
    }
}
