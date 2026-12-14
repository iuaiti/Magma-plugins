#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};

use calcite_data::damage_type_ids::{GENERIC, GENERIC_KILL};
use calcite_data::game_rule_ids::PVP;
use calcite_data::packets::play::clientbound::CUSTOM_CHAT_COMPLETIONS;
use calcite_data::{
    BlockState, GameRuleKind, damage_type_id, damage_types, entity_type_id, game_rules, registry,
};
use calcite_items::ItemStack;
use calcite_java::date::JavaDate;
use calcite_lighting::LightLayer;
use calcite_nbt::Tag;
use calcite_protocol::{Component, PacketWriter, plain_text, play};
use calcite_random::RandomSource;
use calcite_world::{HeightmapKind, MAX_SIZE, RuleValue, biome_registry};

use super::chat::PlayerChatMessage;
use super::clocks::clock_updates;
use super::commands::{parse_line, trim_slash};
use super::component::{self, Decoding, NAMED_COLORS};
use super::entities::{Behavior, create_entity};
use super::explosion::{Explosion, Interaction};
use super::filtering::Chained;
use super::play::{DamageSource, EffectInstance, INFINITE, PlayListener, Relatives, effect_id};
use super::plugin_gui::{ActivePluginGui, GuiBacking, PluginGuiState};
use super::scoreboard::{
    CollisionRule, Criteria, Holder, NumberFormat, Objective, RenderType, SLOT_COUNT, Team,
    Visibility,
};
use super::sounds::PlacedSound;
use super::undelivered::SystemChat;
use super::{Game, Listener, send, translatable};
use crate::clock::Moment;
use crate::log;
use crate::messages::{Command, ConnectionId, Profile};
use crate::players::BanDetails;
use crate::plugin::bridge::{
    BanIpRequest, BanPlayerRequest, BannedIpRecord, BannedPlayerRecord, BorderSnapshot,
    BossBarSnapshot, ExpOp, GameRuleQueryValue, GuiSnapshot, HostQuery, HostReply, LivePlayerState,
    ParticleRequest, ScoreboardNumberFormatWire, ScoreboardTeamSettingsWire, ServerExtendedInfo,
    ServerLinkWire, ServerSummary, ServerTickInfoWire, SoundRequest, SpawnLocationSnapshot,
    TitleKind, WhitelistEntryRecord, WorldSnapshot,
};
use crate::plugin::host_item_stack::item_registry_key;
use crate::plugin::host_media::encode_particle_wire;
use crate::plugin::state::{
    InventoryTarget, OpSnapshot, PlayerSnapshot, ScoreboardTarget, StoredNbtTree,
};
use crate::world::ChunkSave;
use crate::world::boss_event::{CREATE_WORLD_FOG, DARKEN_SCREEN, PLAY_BOSS_MUSIC};
use crate::world::explosion::Calculator;

const DEFAULT_BORDER_DAMAGE_PER_BLOCK: f64 = 0.2;
const DEFAULT_BORDER_SAFE_ZONE: f64 = 5.0;
const DEFAULT_BORDER_WARNING_BLOCKS: i32 = 5;
const DEFAULT_BORDER_WARNING_TIME: i32 = 300;
const START_RAINING: u8 = 1;
const STOP_RAINING: u8 = 2;
const RAIN_LEVEL_CHANGE: u8 = 7;
const THUNDER_LEVEL_CHANGE: u8 = 8;

#[derive(Debug, Default)]
pub(super) struct PluginPlayerScoreboard {
    pub objectives: HashSet<String>,
    pub display: [Option<String>; SLOT_COUNT],
    pub scores: HashMap<(String, String), (i32, Option<ScoreboardNumberFormatWire>)>,
    pub teams: HashMap<String, (ScoreboardTeamSettingsWire, Vec<String>)>,
    pub player_teams: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub(super) struct PluginBossBarState {
    pub title: Tag,
    pub health: f32,
    pub color: i32,
    pub division: i32,
    pub darken_sky: bool,
    pub dragon_bar: bool,
    pub create_fog: bool,
    pub viewers: Vec<ConnectionId>,
}

#[derive(Debug, Default)]
pub(super) struct PluginRuntimeState {
    pub custom_display_names: HashMap<ConnectionId, Tag>,
    pub custom_tab_names: HashMap<ConnectionId, Tag>,
    pub permission_overrides: HashMap<(ConnectionId, String), bool>,
    pub world_custom_data: HashMap<(usize, String, String), StoredNbtTree>,
    pub server_links: Option<Vec<ServerLinkWire>>,
    pub player_scoreboards: HashMap<ConnectionId, PluginPlayerScoreboard>,
    pub plugin_boss_bars: HashMap<u128, PluginBossBarState>,
    pub hidden_players: HashMap<ConnectionId, HashSet<ConnectionId>>,
    pub player_times: HashMap<ConnectionId, (u64, bool)>,
    pub player_weathers: HashMap<ConnectionId, bool>,
    pub compass_targets: HashMap<ConnectionId, [f64; 3]>,
    pub plugin_guis: HashMap<u64, PluginGuiState>,
    pub next_gui_id: u64,
    pub active_plugin_guis: HashMap<ConnectionId, ActivePluginGui>,
    pub pending_visibility_events: Vec<(ConnectionId, i32, bool)>,
    pub draining_visibility: bool,
    pub entity_custom_data: HashMap<(u128, String, String), StoredNbtTree>,
    pub block_entity_custom_data: HashMap<(usize, [i32; 3], String, String), StoredNbtTree>,
    pub block_entity_maps: HashMap<(usize, [i32; 3]), (i32, Vec<u8>)>,
    pub block_entity_dirty_cleared: HashSet<(usize, [i32; 3])>,
    pub movement_locked_players: HashSet<ConnectionId>,
}

impl PluginRuntimeState {
    pub fn remove_player(&mut self, id: ConnectionId) {
        self.custom_display_names.remove(&id);
        self.custom_tab_names.remove(&id);
        self.permission_overrides.retain(|(conn, _), _| *conn != id);
        self.player_scoreboards.remove(&id);
        self.player_times.remove(&id);
        self.player_weathers.remove(&id);
        self.compass_targets.remove(&id);
        self.active_plugin_guis.remove(&id);
        self.hidden_players.remove(&id);
        self.movement_locked_players.remove(&id);
        self.pending_visibility_events
            .retain(|(viewer, _, _)| *viewer != id);
        for hidden in self.hidden_players.values_mut() {
            hidden.remove(&id);
        }
        for bar in self.plugin_boss_bars.values_mut() {
            bar.viewers.retain(|&viewer| viewer != id);
        }
    }

    pub fn hidden_for(&self, viewer: ConnectionId) -> Option<&HashSet<ConnectionId>> {
        self.hidden_players.get(&viewer)
    }

    pub fn is_player_hidden(&self, viewer: ConnectionId, target: ConnectionId) -> bool {
        self.hidden_players
            .get(&viewer)
            .is_some_and(|set| set.contains(&target))
    }
}

pub(super) fn component_from_tag(tag: &Tag) -> component::Component {
    component::decode(&Decoding::new(), tag)
        .into_result()
        .unwrap_or_else(|_| component::Component::literal(plain_text(tag)))
}

fn format_from_wire(wire: &ScoreboardNumberFormatWire) -> NumberFormat {
    match wire {
        ScoreboardNumberFormatWire::Blank => NumberFormat::Blank,
        ScoreboardNumberFormatWire::Fixed(tag) => NumberFormat::Fixed(component_from_tag(tag)),
    }
}

fn protocol_format_from_wire(wire: &ScoreboardNumberFormatWire) -> play::NumberFormat {
    match wire {
        ScoreboardNumberFormatWire::Blank => play::NumberFormat::Blank,
        ScoreboardNumberFormatWire::Fixed(tag) => play::NumberFormat::Fixed(tag.clone()),
    }
}

fn visibility_from_id(id: i32) -> Visibility {
    match id {
        1 => Visibility::Never,
        2 => Visibility::HideForOtherTeams,
        3 => Visibility::HideForOwnTeam,
        _ => Visibility::Always,
    }
}

fn collision_from_id(id: i32) -> CollisionRule {
    match id {
        1 => CollisionRule::Never,
        2 => CollisionRule::PushOtherTeams,
        3 => CollisionRule::PushOwnTeam,
        _ => CollisionRule::Always,
    }
}

fn team_settings_to_team(name: &str, settings: &ScoreboardTeamSettingsWire) -> Team {
    let mut team = Team::new(name);
    apply_team_settings(&mut team, settings);
    team
}

fn apply_team_settings(team: &mut Team, settings: &ScoreboardTeamSettingsWire) {
    team.display_name = component_from_tag(&settings.display_name);
    team.friendly_fire = settings.friendly_fire;
    team.see_invisibles = settings.see_friendly_invisibles;
    team.name_tag_visibility = visibility_from_id(settings.nametag_visibility);
    team.collision_rule = collision_from_id(settings.collision_rule);
    team.color = usize::try_from(settings.color)
        .ok()
        .filter(|&c| c < NAMED_COLORS.len());
    team.prefix = component_from_tag(&settings.prefix);
    team.suffix = component_from_tag(&settings.suffix);
}

fn team_display_wire(settings: &ScoreboardTeamSettingsWire) -> play::TeamDisplay {
    let mut options = 0_u8;
    if settings.friendly_fire {
        options |= 1;
    }
    if settings.see_friendly_invisibles {
        options |= 2;
    }
    play::TeamDisplay {
        display_name: settings.display_name.clone(),
        prefix: settings.prefix.clone(),
        suffix: settings.suffix.clone(),
        name_tag_visibility: settings.nametag_visibility,
        collision_rule: settings.collision_rule,
        color: Some(settings.color),
        options,
    }
}

fn boss_bar_properties_flags(bar: &PluginBossBarState) -> u8 {
    let mut flags = 0_u8;
    if bar.darken_sky {
        flags |= DARKEN_SCREEN;
    }
    if bar.dragon_bar {
        flags |= PLAY_BOSS_MUSIC;
    }
    if bar.create_fog {
        flags |= CREATE_WORLD_FOG;
    }
    flags
}

fn build_sound_packet(request: &SoundRequest, pos: [f64; 3], seed: i64) -> Option<Vec<u8>> {
    let sound = play::Sound {
        source: request.category,
        position: pos,
        volume: request.volume,
        pitch: request.pitch,
        seed,
    };
    if !request.is_custom
        && let Some(id) =
            registry("minecraft:sound_event").and_then(|r| r.id_of(&request.sound_name))
    {
        return Some(play::sound(id as i32, &sound));
    }
    play::direct_sound(&request.sound_name, None, &sound).ok()
}

fn build_particle_packet(request: &ParticleRequest) -> Option<Vec<u8>> {
    let bytes = encode_particle_wire(&request.particle_name)?;
    Some(play::level_particles(&play::Particles {
        particle: &bytes,
        override_limiter: false,
        position: request.pos,
        spread: request.offset,
        speed: request.max_speed,
        count: request.count,
        always_show: false,
    }))
}

fn build_server_links_packet(links: &[ServerLinkWire]) -> Option<Vec<u8>> {
    let encoded: Vec<(play::ServerLinkLabel<'_>, &str)> = links
        .iter()
        .map(|entry| {
            let label = match (&entry.known_id, &entry.custom_label) {
                (Some(id), _) => play::ServerLinkLabel::Known(*id),
                (None, Some(tag)) => play::ServerLinkLabel::Custom(tag),
                (None, None) => play::ServerLinkLabel::Known(0),
            };
            (label, entry.url.as_str())
        })
        .collect();
    play::server_links(&encoded).ok()
}

pub(super) fn canonical_ip(address: SocketAddr) -> String {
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
        let delta_ms = i64::try_from(secs).unwrap_or(i64::MAX).saturating_mul(1000);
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
            | HostQuery::BroadcastTabList { .. }
            | HostQuery::ServerSetServerLinks(_)
            | HostQuery::ReloadCommandsForEveryone
            | HostQuery::ServerGetExtendedInfo
            | HostQuery::ServerSetDifficulty(_)
            | HostQuery::ServerSetDifficultyLocked(_)
            | HostQuery::ServerSetIdleTimeout(_)
            | HostQuery::ServerSetDefaultGameMode(_)
            | HostQuery::ServerGetTickInfo
            | HostQuery::ServerSetTickRate(_)
            | HostQuery::ServerSetTickFrozen(_)
            | HostQuery::ServerShutdown { .. } => self.query_server(query),

            HostQuery::ScoreboardAddObjective { .. }
            | HostQuery::ScoreboardUpdateObjective { .. }
            | HostQuery::ScoreboardRemoveObjective { .. }
            | HostQuery::ScoreboardSetDisplaySlot { .. }
            | HostQuery::ScoreboardUpdateScore { .. }
            | HostQuery::ScoreboardAddScore { .. }
            | HostQuery::ScoreboardRemoveScore { .. }
            | HostQuery::ScoreboardResetEntityScores { .. }
            | HostQuery::ScoreboardCreateTeam { .. }
            | HostQuery::ScoreboardRemoveTeam { .. }
            | HostQuery::ScoreboardUpdateTeam { .. }
            | HostQuery::ScoreboardAddPlayerToTeam { .. }
            | HostQuery::ScoreboardRemovePlayerFromTeam { .. }
            | HostQuery::ScoreboardClearTeamPlayers { .. }
            | HostQuery::ScoreboardGetTeams(_)
            | HostQuery::ScoreboardGetTeam { .. }
            | HostQuery::ScoreboardGetTeamPlayers { .. }
            | HostQuery::ScoreboardGetPlayerTeam { .. }
            | HostQuery::PlayerResetScoreboard(_) => self.query_scoreboard(query),

            HostQuery::BossBarCreate { .. }
            | HostQuery::BossBarGet(_)
            | HostQuery::BossBarSetTitle { .. }
            | HostQuery::BossBarSetHealth { .. }
            | HostQuery::BossBarSetColor { .. }
            | HostQuery::BossBarSetDivision { .. }
            | HostQuery::BossBarSetMetadata { .. }
            | HostQuery::BossBarAddPlayer { .. }
            | HostQuery::BossBarRemovePlayer { .. }
            | HostQuery::BossBarGetPlayers(_)
            | HostQuery::BossBarRemoveAll(_) => self.query_boss_bar(query),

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
            | HostQuery::WorldSetLight { .. }
            | HostQuery::WorldGetBiomeName { .. }
            | HostQuery::WorldGetChunk { .. }
            | HostQuery::ChunkGetBlockStateId { .. }
            | HostQuery::ChunkSetBlockState { .. }
            | HostQuery::ChunkGetBiomeName { .. }
            | HostQuery::ChunkGetTopBlockY { .. }
            | HostQuery::ChunkGetLight { .. }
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
            | HostQuery::WorldBorderReset(_)
            | HostQuery::WorldPlaySound { .. }
            | HostQuery::WorldSpawnParticle { .. }
            | HostQuery::WorldCreateExplosion { .. }
            | HostQuery::WorldStrikeLightning { .. } => self.query_world(query),

            HostQuery::SpawnEntity { .. }
            | HostQuery::WorldGetEntities(_)
            | HostQuery::GetEntity(_)
            | HostQuery::EntityGetNearby { .. }
            | HostQuery::EntityGetCustomData { .. }
            | HostQuery::EntityHasCustomData { .. }
            | HostQuery::MutateEntity { .. }
            | HostQuery::GetLiving(_)
            | HostQuery::LivingGetAttribute { .. }
            | HostQuery::LivingGetEquipment { .. }
            | HostQuery::GetMob(_)
            | HostQuery::MobCanReach { .. }
            | HostQuery::MobGetPathfindingMalus { .. }
            | HostQuery::RaycastBlock { .. }
            | HostQuery::RaycastEntities { .. }
            | HostQuery::EntityRaycastBlock { .. }
            | HostQuery::EntityRaycastEntity { .. }
            | HostQuery::GetBlockEntity { .. }
            | HostQuery::GetBlockEntityNbt { .. }
            | HostQuery::SetBlockEntityNbt { .. }
            | HostQuery::BlockEntityGetCustomData { .. }
            | HostQuery::BlockEntityHasCustomData { .. }
            | HostQuery::BlockEntityMapGet { .. }
            | HostQuery::MutateBlockEntity { .. }
            | HostQuery::GetDisplayEntity(_)
            | HostQuery::MutateDisplayEntity { .. } => self.query_entity_and_block_entity(query),

            HostQuery::PlayerSetCamera { .. }
            | HostQuery::PlayerSetCameraEntityId { .. }
            | HostQuery::PlayerOpenBook { .. }
            | HostQuery::PlayerOpenSignEditor { .. }
            | HostQuery::PlayerSetMovementLocked { .. }
            | HostQuery::PlayerIsMovementLocked(_)
            | HostQuery::PlayerTransfer { .. }
            | HostQuery::PlayerStartCooldown { .. }
            | HostQuery::PlayerGetCooldown { .. }
            | HostQuery::PlayerSetItemCooldown { .. }
            | HostQuery::PlayerGetItemCooldown { .. }
            | HostQuery::PlayerGetSkin(_)
            | HostQuery::PlayerSetSkin { .. }
            | HostQuery::PlayerSetSkinParts { .. }
            | HostQuery::PlayerLaunchProjectile { .. }
            | HostQuery::PlayerGetServerAddress(_)
            | HostQuery::PlayerDeleteMessage { .. }
            | HostQuery::PlayerGetStatistic { .. }
            | HostQuery::PlayerSetStatistic { .. }
            | HostQuery::PlayerGetCustomStatistic { .. }
            | HostQuery::PlayerSetCustomStatistic { .. }
            | HostQuery::PlayerSendStats(_) => self.query_player_phase43(query),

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
            HostQuery::GetWorldByName(name) => HostReply::World(
                self.find_level_by_name(&name)
                    .map(|i| self.world_snapshot(i)),
            ),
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
            HostQuery::ServerSetServerLinks(links) => {
                if let Some(packet) = build_server_links_packet(&links) {
                    self.broadcast(&packet);
                }
                self.plugin_state.server_links = Some(links);
                HostReply::Unit
            }
            HostQuery::ReloadCommandsForEveryone => {
                self.broadcast_command_trees();
                HostReply::Unit
            }
            HostQuery::ServerGetExtendedInfo => {
                let props = &self.shared.properties;
                HostReply::ServerExtendedInfo(Box::new(ServerExtendedInfo {
                    difficulty_locked: self.shared.world.data.difficulty_locked,
                    spawn_protection_radius: u32::try_from(props.spawn_protection.max(0))
                        .unwrap_or(0),
                    port: u16::try_from(props.server_port).unwrap_or(25565),
                    java_ip: props.server_ip.clone(),
                    pvp_enabled: self.shared.world.rules.boolean(PVP),
                    whitelist_enforced: props.enforce_whitelist,
                    op_permission_level: props.op_permission_level,
                    idle_timeout: props.player_idle_timeout,
                    default_gamemode: self.shared.settings.default_game_mode,
                }))
            }
            HostQuery::ServerSetDifficulty(difficulty) => {
                self.change_difficulty(difficulty.min(3));
                HostReply::Unit
            }
            HostQuery::ServerSetDifficultyLocked(locked) => {
                self.shared.world.data.difficulty_locked = locked;
                let packet = play::change_difficulty(self.shared.difficulty(), locked);
                self.broadcast(&packet);
                HostReply::Unit
            }
            HostQuery::ServerSetIdleTimeout(minutes) => {
                self.shared
                    .properties
                    .set_player_idle_timeout(minutes.max(0));
                HostReply::Unit
            }
            HostQuery::ServerSetDefaultGameMode(mode) => {
                let mode = mode.min(3);
                self.shared.settings.default_game_mode = mode;
                self.shared.properties.game_mode = mode;
                HostReply::Unit
            }
            HostQuery::ServerGetTickInfo => {
                let average_tick_time =
                    self.tick_times.average(self.tick_count) as f64 / 1_000_000.0;
                let tick_times_nanos = self
                    .tick_times
                    .samples()
                    .iter()
                    .map(|&ns| i64::try_from(ns).unwrap_or(i64::MAX))
                    .collect();
                HostReply::ServerTickInfo(Box::new(ServerTickInfoWire {
                    tick_rate: self.shared.tick_rate.rate(),
                    is_frozen: self.shared.tick_rate.frozen(),
                    is_sprinting: self.shared.tick_rate.sprinting(),
                    is_stepping: self.shared.tick_rate.stepping(),
                    average_tick_time,
                    tick_count: i32::try_from(self.tick_count).unwrap_or(i32::MAX),
                    tick_times_nanos,
                }))
            }
            HostQuery::ServerSetTickRate(rate) => {
                self.shared.tick_rate.set_rate(rate);
                let packet = self.shared.tick_rate.state_packet();
                self.broadcast(&packet);
                HostReply::Unit
            }
            HostQuery::ServerSetTickFrozen(frozen) => {
                self.shared.tick_rate.set_frozen(frozen);
                let packet = self.shared.tick_rate.state_packet();
                self.broadcast(&packet);
                HostReply::Unit
            }
            HostQuery::ServerShutdown { save } => {
                // Only flag shutdown; never call self.stop() reentrantly inside a query.
                self.no_save = !save;
                self.stopping = true;
                HostReply::Result(Ok(()))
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
                let value =
                    u8::try_from(world_level.brightness(layer, pos).clamp(0, 15)).unwrap_or(0);
                HostReply::U8(value)
            }
            HostQuery::WorldSetLight {
                level,
                pos,
                sky,
                value,
            } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                let layer = if sky {
                    LightLayer::Sky
                } else {
                    LightLayer::Block
                };
                if world_level.set_light(layer, pos, value) {
                    HostReply::Unit
                } else {
                    HostReply::Unavailable
                }
            }
            HostQuery::WorldGetChunk { level, x, z } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                if world_level.loaded_chunk(x, z).is_some() {
                    HostReply::Bool(true)
                } else {
                    HostReply::Bool(false)
                }
            }
            HostQuery::ChunkGetBlockStateId { level, x, z, pos } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                if world_level.loaded_chunk(x, z).is_none() {
                    return HostReply::Unavailable;
                }
                let world_pos = [(x << 4) + pos[0], pos[1], (z << 4) + pos[2]];
                HostReply::U16(world_level.block(world_pos).id())
            }
            HostQuery::ChunkSetBlockState {
                level,
                x,
                z,
                pos,
                state_id,
            } => {
                let Some(world_level) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Unavailable;
                };
                if world_level.loaded_chunk(x, z).is_none() {
                    return HostReply::Unavailable;
                }
                let Some(state) = BlockState::from_id(state_id) else {
                    return HostReply::Result(Err(format!("unknown block state id {state_id}")));
                };
                let world_pos = [(x << 4) + pos[0], pos[1], (z << 4) + pos[2]];
                let changed =
                    world_level.set_block(world_pos, state, crate::world::blocks::UPDATE_ALL);
                self.broadcast_block_changes(level);
                HostReply::Bool(changed)
            }
            HostQuery::ChunkGetBiomeName { level, x, z, pos } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                if world_level.loaded_chunk(x, z).is_none() {
                    return HostReply::Unavailable;
                }
                let world_pos = [(x << 4) + pos[0], pos[1], (z << 4) + pos[2]];
                let name = world_level
                    .biome_id(world_pos)
                    .and_then(|id| biome_registry().get(id as usize).copied())
                    .unwrap_or("minecraft:plains");
                HostReply::String(name.to_owned())
            }
            HostQuery::ChunkGetTopBlockY {
                level,
                x,
                z,
                local_x,
                local_z,
            } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                if world_level.loaded_chunk(x, z).is_none() {
                    return HostReply::Unavailable;
                }
                let world_x = (x << 4) + local_x;
                let world_z = (z << 4) + local_z;
                HostReply::I32(world_level.height(HeightmapKind::WorldSurface, world_x, world_z))
            }
            HostQuery::ChunkGetLight {
                level,
                x,
                z,
                pos,
                sky,
            } => {
                let Some(world_level) = self.shared.world.levels.get(level) else {
                    return HostReply::Unavailable;
                };
                if world_level.loaded_chunk(x, z).is_none() {
                    return HostReply::Unavailable;
                }
                let layer = if sky {
                    LightLayer::Sky
                } else {
                    LightLayer::Block
                };
                let world_pos = [(x << 4) + pos[0], pos[1], (z << 4) + pos[2]];
                let value = u8::try_from(world_level.brightness(layer, world_pos).clamp(0, 15))
                    .unwrap_or(0);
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
            HostQuery::WorldPlaySound { level, request } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                let pos = request.pos.unwrap_or([0.0; 3]);
                let seed = self.shared.world.levels[level]
                    .sound_seeds
                    .borrow_mut()
                    .next_long();
                if let Some(packet) = build_sound_packet(&request, pos, seed) {
                    self.send_sound(
                        &PlacedSound {
                            range: None,
                            level,
                            position: pos,
                            volume: request.volume,
                            packet,
                        },
                        None,
                    );
                }
                HostReply::Unit
            }
            HostQuery::WorldSpawnParticle { level, request } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                if let Some(packet) = build_particle_packet(&request) {
                    self.send_nearby_packet(level, request.pos, packet);
                }
                HostReply::Unit
            }
            HostQuery::WorldCreateExplosion {
                level,
                pos,
                power,
                create_fire,
                interaction,
            } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                let interaction = match interaction {
                    1 => Interaction::Block,
                    2 => Interaction::Mob,
                    3 => Interaction::Tnt,
                    4 => Interaction::Trigger,
                    _ => Interaction::Inert,
                };
                self.explode(
                    level,
                    Explosion {
                        center: pos,
                        radius: power,
                        fire: create_fire,
                        interaction,
                        calculator: Calculator::Default,
                        source: None,
                        owner: None,
                        silent: false,
                        damage: None,
                        wind: None,
                        shaped: None,
                    },
                );
                HostReply::Unit
            }
            HostQuery::WorldStrikeLightning {
                level,
                pos,
                effect_only,
            } => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Unavailable;
                }
                if let Some(kind) = entity_type_id("minecraft:lightning_bolt")
                    && let Some(mut bolt) = create_entity(kind, self.shared.next_entity_id())
                {
                    bolt.snap_to(pos);
                    if let Behavior::Lightning(state) = &mut bolt.behavior {
                        state.visual_only = effect_only;
                    }
                    self.spawn_entity_seen(level, bolt, None);
                }
                HostReply::Unit
            }
            _ => HostReply::Unavailable,
        }
    }

    fn send_world_scoreboard_packets(&self, packets: Vec<Vec<u8>>) {
        for (id, _) in self.in_game() {
            if self.plugin_state.player_scoreboards.contains_key(&id) {
                continue;
            }
            let commands = &self.peers[&id].commands;
            for packet in &packets {
                send(commands, packet.clone());
            }
        }
    }

    fn ensure_player_scoreboard(
        &mut self,
        conn_id: ConnectionId,
    ) -> Option<&mut PluginPlayerScoreboard> {
        self.player(conn_id)?;
        if !self.plugin_state.player_scoreboards.contains_key(&conn_id) {
            if let Some(peer) = self.peers.get(&conn_id) {
                let mut seen = Vec::new();
                for slot in 0..SLOT_COUNT {
                    if let Some(obj) = self.scoreboard.display_objective(slot)
                        && !seen.iter().any(|existing| existing == obj)
                    {
                        seen.push(obj.to_owned());
                        send(&peer.commands, play::remove_objective(obj));
                    }
                }
                for team in self.scoreboard.teams() {
                    send(&peer.commands, play::remove_team(&team.name));
                }
            }
            self.plugin_state
                .player_scoreboards
                .insert(conn_id, PluginPlayerScoreboard::default());
        }
        self.plugin_state.player_scoreboards.get_mut(&conn_id)
    }

    pub(super) fn send_to_peer(&self, conn_id: ConnectionId, packet: Vec<u8>) {
        if let Some(peer) = self.peers.get(&conn_id) {
            send(&peer.commands, packet);
        }
    }

    fn query_scoreboard(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::PlayerResetScoreboard(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let Some(board) = self.plugin_state.player_scoreboards.remove(&conn_id) else {
                    return HostReply::Unit;
                };
                if let Some(peer) = self.peers.get(&conn_id) {
                    for obj in board.objectives {
                        send(&peer.commands, play::remove_objective(&obj));
                    }
                    for team in board.teams.keys() {
                        send(&peer.commands, play::remove_team(team));
                    }
                    for packet in self.scoreboard.join_packets() {
                        send(&peer.commands, packet);
                    }
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardAddObjective {
                target: ScoreboardTarget::World(_),
                name,
                display_name,
                render_type,
                number_format,
            } => {
                let display_name = component_from_tag(&display_name);
                let render_type = if render_type == 1 {
                    RenderType::Hearts
                } else {
                    RenderType::Integer
                };
                let number_format = number_format.as_ref().map(format_from_wire);
                if self.scoreboard.objective(&name).is_none() {
                    self.scoreboard.add_objective(Objective {
                        name,
                        serial: 0,
                        criteria: Criteria::dummy(),
                        display_name,
                        render_type,
                        display_auto_update: false,
                        number_format,
                    });
                } else {
                    let mut out = Vec::new();
                    self.scoreboard.modify_objective(
                        &name,
                        |obj| {
                            obj.display_name = display_name;
                            obj.render_type = render_type;
                            obj.number_format = number_format;
                        },
                        &mut out,
                    );
                    self.send_world_scoreboard_packets(out);
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardAddObjective {
                target: ScoreboardTarget::Player(conn_id),
                name,
                display_name,
                render_type,
                number_format,
            } => {
                let proto_fmt = number_format.as_ref().map(protocol_format_from_wire);
                let display = play::ObjectiveDisplay {
                    display_name: display_name.clone(),
                    render_type,
                    number_format: proto_fmt,
                };
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                let packet = if board.objectives.insert(name.clone()) {
                    play::add_objective(&name, &display)
                } else {
                    play::change_objective(&name, &display)
                };
                self.send_to_peer(conn_id, packet);
                HostReply::Unit
            }
            HostQuery::ScoreboardUpdateObjective {
                target: ScoreboardTarget::World(_),
                name,
                display_name,
                render_type,
                number_format,
            } => {
                let display_name = component_from_tag(&display_name);
                let render_type = if render_type == 1 {
                    RenderType::Hearts
                } else {
                    RenderType::Integer
                };
                let number_format = number_format.as_ref().map(format_from_wire);
                let mut out = Vec::new();
                self.scoreboard.modify_objective(
                    &name,
                    |obj| {
                        obj.display_name = display_name;
                        obj.render_type = render_type;
                        obj.number_format = number_format;
                    },
                    &mut out,
                );
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardUpdateObjective {
                target: ScoreboardTarget::Player(conn_id),
                name,
                display_name,
                render_type,
                number_format,
            } => {
                let proto_fmt = number_format.as_ref().map(protocol_format_from_wire);
                let display = play::ObjectiveDisplay {
                    display_name: display_name.clone(),
                    render_type,
                    number_format: proto_fmt,
                };
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                if board.objectives.contains(&name) {
                    self.send_to_peer(conn_id, play::change_objective(&name, &display));
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardRemoveObjective {
                target: ScoreboardTarget::World(_),
                name,
            } => {
                let mut out = Vec::new();
                self.scoreboard.remove_objective(&name, &mut out);
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardRemoveObjective {
                target: ScoreboardTarget::Player(conn_id),
                name,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                if board.objectives.remove(&name) {
                    for slot in &mut board.display {
                        if slot.as_deref() == Some(name.as_str()) {
                            *slot = None;
                        }
                    }
                    board.scores.retain(|(_, obj), _| obj != &name);
                    self.send_to_peer(conn_id, play::remove_objective(&name));
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardSetDisplaySlot {
                target: ScoreboardTarget::World(_),
                slot,
                objective,
            } => {
                if slot < SLOT_COUNT {
                    let mut out = Vec::new();
                    self.scoreboard
                        .set_display_objective(slot, objective, &mut out);
                    self.send_world_scoreboard_packets(out);
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardSetDisplaySlot {
                target: ScoreboardTarget::Player(conn_id),
                slot,
                objective,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                if slot < SLOT_COUNT {
                    board.display[slot].clone_from(&objective);
                    let packet = play::set_display_objective(
                        slot as i32,
                        objective.as_deref().unwrap_or(""),
                    );
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardUpdateScore {
                target: ScoreboardTarget::World(_),
                entity,
                objective,
                value,
                number_format,
            } => {
                let holder = Holder::named(&entity);
                let mut out = Vec::new();
                let mut access = self.scoreboard.access(&holder, &objective, true);
                let _ = access.set(&mut self.scoreboard, value, &mut out);
                access.set_number_format(
                    &mut self.scoreboard,
                    number_format.as_ref().map(format_from_wire),
                    &mut out,
                );
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardUpdateScore {
                target: ScoreboardTarget::Player(conn_id),
                entity,
                objective,
                value,
                number_format,
            } => {
                let proto_fmt = number_format.as_ref().map(protocol_format_from_wire);
                let packet = play::set_score(&entity, &objective, value, None, proto_fmt.as_ref());
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                board
                    .scores
                    .insert((entity, objective), (value, number_format));
                self.send_to_peer(conn_id, packet);
                HostReply::Unit
            }
            HostQuery::ScoreboardAddScore {
                target: ScoreboardTarget::World(_),
                entity,
                objective,
                delta,
            } => {
                let holder = Holder::named(&entity);
                let mut out = Vec::new();
                let mut access = self.scoreboard.access(&holder, &objective, true);
                let new_val = access
                    .add(&mut self.scoreboard, delta, &mut out)
                    .unwrap_or(0);
                self.send_world_scoreboard_packets(out);
                HostReply::I32(new_val)
            }
            HostQuery::ScoreboardAddScore {
                target: ScoreboardTarget::Player(conn_id),
                entity,
                objective,
                delta,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                let (val, fmt) = board
                    .scores
                    .entry((entity.clone(), objective.clone()))
                    .or_insert((0, None));
                *val = val.wrapping_add(delta);
                let new_val = *val;
                let proto_fmt = fmt.as_ref().map(protocol_format_from_wire);
                let packet =
                    play::set_score(&entity, &objective, new_val, None, proto_fmt.as_ref());
                self.send_to_peer(conn_id, packet);
                HostReply::I32(new_val)
            }
            HostQuery::ScoreboardRemoveScore {
                target: ScoreboardTarget::World(_),
                entity,
                objective,
            } => {
                if let Some(serial) = self.scoreboard.objective_serial(&objective) {
                    let holder = Holder::named(&entity);
                    let mut out = Vec::new();
                    self.scoreboard
                        .reset_single(holder.key(), &objective, serial, &mut out);
                    self.send_world_scoreboard_packets(out);
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardRemoveScore {
                target: ScoreboardTarget::Player(conn_id),
                entity,
                objective,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                board.scores.remove(&(entity.clone(), objective.clone()));
                self.send_to_peer(conn_id, play::reset_score(&entity, Some(&objective)));
                HostReply::Unit
            }
            HostQuery::ScoreboardResetEntityScores {
                target: ScoreboardTarget::World(_),
                entity,
            } => {
                let mut out = Vec::new();
                self.scoreboard.reset_all(&entity, &mut out);
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardResetEntityScores {
                target: ScoreboardTarget::Player(conn_id),
                entity,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                board.scores.retain(|(owner, _), _| owner != &entity);
                self.send_to_peer(conn_id, play::reset_score(&entity, None));
                HostReply::Unit
            }
            HostQuery::ScoreboardCreateTeam {
                target: ScoreboardTarget::World(_),
                name,
                settings,
            } => {
                let mut out = Vec::new();
                if self.scoreboard.team(&name).is_some() {
                    self.scoreboard.modify_team(
                        &name,
                        |team| apply_team_settings(team, &settings),
                        &mut out,
                    );
                } else {
                    self.scoreboard
                        .add_team(team_settings_to_team(&name, &settings), &mut out);
                }
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardCreateTeam {
                target: ScoreboardTarget::Player(conn_id),
                name,
                settings,
            } => {
                let display = team_display_wire(&settings);
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                let packet = if let Some((existing, _)) = board.teams.get_mut(&name) {
                    *existing = *settings;
                    play::change_team(&name, &display)
                } else {
                    board.teams.insert(name.clone(), (*settings, Vec::new()));
                    play::add_team(&name, &display, &[])
                };
                self.send_to_peer(conn_id, packet);
                HostReply::Unit
            }
            HostQuery::ScoreboardRemoveTeam {
                target: ScoreboardTarget::World(_),
                name,
            } => {
                let mut out = Vec::new();
                self.scoreboard.remove_team(&name, &mut out);
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardRemoveTeam {
                target: ScoreboardTarget::Player(conn_id),
                name,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                if let Some((_, members)) = board.teams.remove(&name) {
                    for member in members {
                        board.player_teams.remove(&member);
                    }
                    self.send_to_peer(conn_id, play::remove_team(&name));
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardUpdateTeam {
                target: ScoreboardTarget::World(_),
                name,
                settings,
            } => {
                let mut out = Vec::new();
                self.scoreboard.modify_team(
                    &name,
                    |team| apply_team_settings(team, &settings),
                    &mut out,
                );
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardUpdateTeam {
                target: ScoreboardTarget::Player(conn_id),
                name,
                settings,
            } => {
                let display = team_display_wire(&settings);
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                if let Some((existing, _)) = board.teams.get_mut(&name) {
                    *existing = *settings;
                    self.send_to_peer(conn_id, play::change_team(&name, &display));
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardAddPlayerToTeam {
                target: ScoreboardTarget::World(_),
                team,
                player,
            } => {
                let mut out = Vec::new();
                self.scoreboard.add_to_team(&player, &team, &mut out);
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardAddPlayerToTeam {
                target: ScoreboardTarget::Player(conn_id),
                team,
                player,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                let mut packets = Vec::new();
                if let Some(prev) = board.player_teams.remove(&player)
                    && prev != team
                    && let Some((_, prev_members)) = board.teams.get_mut(&prev)
                {
                    prev_members.retain(|m| m != &player);
                    packets.push(play::leave_team(&prev, &player));
                }
                if let Some((_, members)) = board.teams.get_mut(&team) {
                    if !members.contains(&player) {
                        members.push(player.clone());
                    }
                    board.player_teams.insert(player.clone(), team.clone());
                    packets.push(play::join_team(&team, &player));
                }
                for packet in packets {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardRemovePlayerFromTeam {
                target: ScoreboardTarget::World(_),
                team: _,
                player,
            } => {
                let mut out = Vec::new();
                self.scoreboard.remove_from_team(&player, &mut out);
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardRemovePlayerFromTeam {
                target: ScoreboardTarget::Player(conn_id),
                team,
                player,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                if board.player_teams.get(&player).map(String::as_str) == Some(team.as_str()) {
                    board.player_teams.remove(&player);
                    if let Some((_, members)) = board.teams.get_mut(&team) {
                        members.retain(|m| m != &player);
                    }
                    self.send_to_peer(conn_id, play::leave_team(&team, &player));
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardClearTeamPlayers {
                target: ScoreboardTarget::World(_),
                team,
            } => {
                let members: Vec<String> = self
                    .scoreboard
                    .team(&team)
                    .map(|t| t.members().into_iter().map(str::to_owned).collect())
                    .unwrap_or_default();
                let mut out = Vec::new();
                for member in members {
                    self.scoreboard.remove_from_team(&member, &mut out);
                }
                self.send_world_scoreboard_packets(out);
                HostReply::Unit
            }
            HostQuery::ScoreboardClearTeamPlayers {
                target: ScoreboardTarget::Player(conn_id),
                team,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                let members = board
                    .teams
                    .get_mut(&team)
                    .map(|(_, m)| std::mem::take(m))
                    .unwrap_or_default();
                let mut packets = Vec::new();
                for member in members {
                    board.player_teams.remove(&member);
                    packets.push(play::leave_team(&team, &member));
                }
                for packet in packets {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::ScoreboardGetTeams(ScoreboardTarget::World(_)) => HostReply::Strings(
                self.scoreboard
                    .teams()
                    .map(|team| team.name.clone())
                    .collect(),
            ),
            HostQuery::ScoreboardGetTeams(ScoreboardTarget::Player(conn_id)) => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                HostReply::Strings(board.teams.keys().cloned().collect())
            }
            HostQuery::ScoreboardGetTeam {
                target: ScoreboardTarget::World(_),
                name,
            } => HostReply::TeamSettings(self.scoreboard.team(&name).map(|team| {
                Box::new(ScoreboardTeamSettingsWire {
                    display_name: super::component::encode(&team.display_name),
                    friendly_fire: team.friendly_fire,
                    see_friendly_invisibles: team.see_invisibles,
                    nametag_visibility: team.name_tag_visibility as i32,
                    collision_rule: team.collision_rule as i32,
                    color: team.color.unwrap_or(15) as i32,
                    prefix: super::component::encode(&team.prefix),
                    suffix: super::component::encode(&team.suffix),
                })
            })),
            HostQuery::ScoreboardGetTeam {
                target: ScoreboardTarget::Player(conn_id),
                name,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                HostReply::TeamSettings(
                    board
                        .teams
                        .get(&name)
                        .map(|(settings, _)| Box::new(settings.clone())),
                )
            }
            HostQuery::ScoreboardGetTeamPlayers {
                target: ScoreboardTarget::World(_),
                team,
            } => HostReply::Strings(
                self.scoreboard
                    .team(&team)
                    .map(|t| t.members().into_iter().map(str::to_owned).collect())
                    .unwrap_or_default(),
            ),
            HostQuery::ScoreboardGetTeamPlayers {
                target: ScoreboardTarget::Player(conn_id),
                team,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                HostReply::Strings(
                    board
                        .teams
                        .get(&team)
                        .map(|(_, members)| members.clone())
                        .unwrap_or_default(),
                )
            }
            HostQuery::ScoreboardGetPlayerTeam {
                target: ScoreboardTarget::World(_),
                player,
            } => HostReply::OptString(self.scoreboard.team_of(&player).map(|t| t.name.clone())),
            HostQuery::ScoreboardGetPlayerTeam {
                target: ScoreboardTarget::Player(conn_id),
                player,
            } => {
                let Some(board) = self.ensure_player_scoreboard(conn_id) else {
                    return HostReply::Unavailable;
                };
                HostReply::OptString(board.player_teams.get(&player).cloned())
            }
            _ => HostReply::Unavailable,
        }
    }

    fn query_boss_bar(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::BossBarCreate {
                id,
                title,
                color,
                division,
            } => {
                self.plugin_state.plugin_boss_bars.insert(
                    id,
                    PluginBossBarState {
                        title,
                        health: 1.0,
                        color,
                        division,
                        darken_sky: false,
                        dragon_bar: false,
                        create_fog: false,
                        viewers: Vec::new(),
                    },
                );
                HostReply::Unit
            }
            HostQuery::BossBarGet(id) => {
                HostReply::BossBar(self.plugin_state.plugin_boss_bars.get(&id).map(|bar| {
                    Box::new(BossBarSnapshot {
                        title: bar.title.clone(),
                        health: bar.health,
                        color: bar.color,
                        division: bar.division,
                        darken_sky: bar.darken_sky,
                        dragon_bar: bar.dragon_bar,
                        create_fog: bar.create_fog,
                    })
                }))
            }
            HostQuery::BossBarSetTitle { id, title } => {
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                bar.title = title.clone();
                let viewers = bar.viewers.clone();
                let packet = play::boss_bar_name(id, &title);
                for viewer in viewers {
                    self.send_to_peer(viewer, packet.clone());
                }
                HostReply::Unit
            }
            HostQuery::BossBarSetHealth { id, health } => {
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                bar.health = health;
                let viewers = bar.viewers.clone();
                let packet = play::boss_bar_progress(id, health);
                for viewer in viewers {
                    self.send_to_peer(viewer, packet.clone());
                }
                HostReply::Unit
            }
            HostQuery::BossBarSetColor { id, color } => {
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                bar.color = color;
                let division = bar.division;
                let viewers = bar.viewers.clone();
                let packet = play::boss_bar_style(id, color, division);
                for viewer in viewers {
                    self.send_to_peer(viewer, packet.clone());
                }
                HostReply::Unit
            }
            HostQuery::BossBarSetDivision { id, division } => {
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                bar.division = division;
                let color = bar.color;
                let viewers = bar.viewers.clone();
                let packet = play::boss_bar_style(id, color, division);
                for viewer in viewers {
                    self.send_to_peer(viewer, packet.clone());
                }
                HostReply::Unit
            }
            HostQuery::BossBarSetMetadata {
                id,
                darken_sky,
                dragon_bar,
                create_fog,
            } => {
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                bar.darken_sky = darken_sky;
                bar.dragon_bar = dragon_bar;
                bar.create_fog = create_fog;
                let props = boss_bar_properties_flags(bar);
                let viewers = bar.viewers.clone();
                let packet = play::boss_bar_properties(id, props);
                for viewer in viewers {
                    self.send_to_peer(viewer, packet.clone());
                }
                HostReply::Unit
            }
            HostQuery::BossBarAddPlayer { id, conn_id } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unit;
                }
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                if !bar.viewers.contains(&conn_id) {
                    bar.viewers.push(conn_id);
                    let props = boss_bar_properties_flags(bar);
                    let packet = play::add_boss_bar(
                        id,
                        &play::BossBarLook {
                            name: &bar.title,
                            progress: bar.health,
                            color: bar.color,
                            overlay: bar.division,
                            properties: props,
                        },
                    );
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::BossBarRemovePlayer { id, conn_id } => {
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                let before = bar.viewers.len();
                bar.viewers.retain(|&v| v != conn_id);
                if bar.viewers.len() != before {
                    self.send_to_peer(conn_id, play::remove_boss_bar(id));
                }
                HostReply::Unit
            }
            HostQuery::BossBarGetPlayers(id) => {
                let viewers = self
                    .plugin_state
                    .plugin_boss_bars
                    .get(&id)
                    .map(|bar| bar.viewers.clone())
                    .unwrap_or_default();
                let players = viewers
                    .into_iter()
                    .filter_map(|conn_id| {
                        self.player(conn_id)
                            .map(|p| self.player_snapshot_for(conn_id, p))
                    })
                    .collect();
                HostReply::Players(players)
            }
            HostQuery::BossBarRemoveAll(id) => {
                let Some(bar) = self.plugin_state.plugin_boss_bars.get_mut(&id) else {
                    return HostReply::Unit;
                };
                let viewers = std::mem::take(&mut bar.viewers);
                let packet = play::remove_boss_bar(id);
                for viewer in viewers {
                    self.send_to_peer(viewer, packet.clone());
                }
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
                let dims = player.dimensions(&self.shared);
                let camera_entity_id = match player.camera() {
                    Some(super::commands::Target::Player(target_id)) => self
                        .player(target_id)
                        .map_or_else(|| player.entity_id(), PlayListener::entity_id),
                    Some(super::commands::Target::Entity(_, id)) => id,
                    None => player.entity_id(),
                };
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
                    entity_id: u32::try_from(player.entity_id().max(0)).unwrap_or(0),
                    camera_entity_id: u32::try_from(camera_entity_id.max(0)).unwrap_or(0),
                    head_yaw: player.head_yaw(),
                    eye_height: dims.eye_height,
                    width: dims.width,
                    height: dims.height,
                    sneaking: player.is_sneaking(),
                    sprinting: player.is_sprinting(),
                    swimming: player.is_swimming(),
                    invisible: player.is_invisible(),
                    on_ground: player.is_on_ground(),
                    sleeping: player.is_sleeping(),
                    port: peer.address.port(),
                    last_death: player.last_death_location(),
                    respawn_full: player.respawn_full_snapshot(),
                    exp_to_level: player.exp_to_level(),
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
                self.plugin_state.custom_display_names.insert(conn_id, name);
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
            HostQuery::PlayerSetServerLinks { conn_id, links } => {
                let Some(peer) = self.peers.get(&conn_id) else {
                    return HostReply::Unavailable;
                };
                if !matches!(peer.listener, Listener::Play(_)) {
                    return HostReply::Unavailable;
                }
                if let Some(packet) = build_server_links_packet(&links) {
                    send(&peer.commands, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerPlaySound { conn_id, request } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let pos = request.pos.unwrap_or_else(|| player.position());
                let level = player.level_index();
                let seed = self.shared.world.levels[level]
                    .sound_seeds
                    .borrow_mut()
                    .next_long();
                if let Some(packet) = build_sound_packet(&request, pos, seed) {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerStopSound {
                conn_id,
                sound_name,
                category,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                if let Ok(packet) = play::stop_sound(sound_name.as_deref(), category) {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerSpawnParticles { conn_id, request } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                if let Some(packet) = build_particle_packet(&request) {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerRespawn(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let now = self.shared.millis(Moment::now());
                self.respawn_from_plugin(conn_id, now);
                HostReply::Unit
            }
            HostQuery::PlayerSetVelocity { conn_id, velocity } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.set_velocity_live(&peer.commands, velocity);
                HostReply::Unit
            }
            HostQuery::PlayerApplyKnockback {
                conn_id,
                strength,
                x,
                z,
            } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.apply_knockback_live(&peer.commands, strength, x, z);
                HostReply::Unit
            }
            HostQuery::PlayerAddEffect { conn_id, effect } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let Some(id) = effect_id(&effect.effect_name) else {
                    return HostReply::Unit;
                };
                let duration = if effect.duration == u32::MAX {
                    INFINITE
                } else {
                    i32::try_from(effect.duration).unwrap_or(i32::MAX)
                };
                let mut instance = EffectInstance::new(
                    id,
                    duration,
                    i32::from(effect.amplifier),
                    effect.ambient,
                    effect.show_particles,
                );
                instance.show_icon = effect.show_icon;
                let mut others = Vec::new();
                self.with_arena(conn_id, &mut others, |player, arena| {
                    player.add_effect(instance, arena)
                });
                self.broadcast_from(conn_id, &others);
                self.flush_signals(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerRemoveEffect {
                conn_id,
                effect_name,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                if let Some(id) = effect_id(&effect_name) {
                    let mut others = Vec::new();
                    self.with_arena(conn_id, &mut others, |player, arena| {
                        player.remove_effect(id, arena)
                    });
                    self.broadcast_from(conn_id, &others);
                    self.flush_signals(conn_id);
                }
                HostReply::Unit
            }
            HostQuery::PlayerClearEffects(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let mut others = Vec::new();
                self.with_arena(conn_id, &mut others, |player, arena| {
                    player.remove_all_effects(arena)
                });
                self.broadcast_from(conn_id, &others);
                self.flush_signals(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerHasEffect {
                conn_id,
                effect_name,
            } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let has = effect_id(&effect_name).is_some_and(|id| player.has_effect(id));
                HostReply::Bool(has)
            }
            HostQuery::PlayerGetEffect {
                conn_id,
                effect_name,
            } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let found = effect_id(&effect_name).and_then(|id| player.effect_snapshot(id));
                HostReply::StatusEffect(found)
            }
            HostQuery::PlayerGetActiveEffects(conn_id) => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                HostReply::StatusEffects(player.effects_snapshot())
            }
            HostQuery::PlayerHidePlayer { viewer, target } => {
                if self.player(viewer).is_none() || self.player(target).is_none() {
                    return HostReply::Unavailable;
                }
                if viewer == target {
                    return HostReply::Unit;
                }
                self.plugin_state
                    .hidden_players
                    .entry(viewer)
                    .or_default()
                    .insert(target);
                if let Some(t) = self.player(target) {
                    let (level, entity, uuid) = (t.level_index(), t.entity_id(), t.uuid());
                    self.refresh_player_visibility(level, entity, viewer);
                    self.send_to_peer(viewer, play::player_info_remove(&[uuid]));
                }
                HostReply::Unit
            }
            HostQuery::PlayerShowPlayer { viewer, target } => {
                if self.player(viewer).is_none() || self.player(target).is_none() {
                    return HostReply::Unavailable;
                }
                if viewer == target {
                    return HostReply::Unit;
                }
                if let Some(set) = self.plugin_state.hidden_players.get_mut(&viewer) {
                    set.remove(&target);
                }
                let info_packets = self.player(target).map(|t| {
                    let uuid = t.uuid();
                    let level = t.level_index();
                    let entity = t.entity_id();
                    let add = play::player_info_add(&[t.entry()]).ok();
                    let custom_tab = self
                        .plugin_state
                        .custom_tab_names
                        .get(&target)
                        .map(|tag| play::player_info_display_name(uuid, Some(tag)));
                    (level, entity, add, custom_tab)
                });
                if let Some((level, entity, add, custom_tab)) = info_packets {
                    if let Some(packet) = add {
                        self.send_to_peer(viewer, packet);
                    }
                    if let Some(packet) = custom_tab {
                        self.send_to_peer(viewer, packet);
                    }
                    self.refresh_player_visibility(level, entity, viewer);
                }
                HostReply::Unit
            }
            HostQuery::PlayerCanSee { viewer, target } => {
                if self.player(viewer).is_none() {
                    return HostReply::Unavailable;
                }
                if self.player(target).is_none() {
                    return HostReply::Bool(false);
                }
                HostReply::Bool(!self.plugin_state.is_player_hidden(viewer, target))
            }
            HostQuery::PlayerSetTime {
                conn_id,
                time,
                relative,
            } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let level = player.level_index();
                self.plugin_state
                    .player_times
                    .insert(conn_id, (time, relative));
                let world = &self.shared.world;
                let clock_id = world
                    .levels
                    .get(level)
                    .and_then(|l| l.dimension_type.default_clock)
                    .and_then(|name| world.clocks.id_of(name))
                    .unwrap_or(0);
                if clock_id < world.clocks.states().len() {
                    let state = world.clocks.state(clock_id);
                    let total_ticks = if relative {
                        state.total_ticks.wrapping_add(time as i64)
                    } else {
                        time as i64
                    };
                    let rate = if !relative || state.paused {
                        0.0
                    } else {
                        state.rate
                    };
                    let packet = play::set_time(
                        world.data.game_time,
                        &[play::ClockUpdate {
                            id: clock_id as i32,
                            total_ticks,
                            partial_tick: 0.0,
                            rate,
                        }],
                    );
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerResetTime(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.plugin_state.player_times.remove(&conn_id);
                let packet = play::set_time(
                    self.shared.world.data.game_time,
                    &clock_updates(&self.shared.world),
                );
                self.send_to_peer(conn_id, packet);
                HostReply::Unit
            }
            HostQuery::PlayerGetTime(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                HostReply::PlayerTime(self.plugin_state.player_times.get(&conn_id).copied())
            }
            HostQuery::PlayerSetWeather { conn_id, rain } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.plugin_state.player_weathers.insert(conn_id, rain);
                if rain {
                    self.send_to_peer(conn_id, play::game_event(START_RAINING, 0.0));
                    self.send_to_peer(conn_id, play::game_event(RAIN_LEVEL_CHANGE, 1.0));
                } else {
                    self.send_to_peer(conn_id, play::game_event(STOP_RAINING, 0.0));
                    self.send_to_peer(conn_id, play::game_event(RAIN_LEVEL_CHANGE, 0.0));
                    self.send_to_peer(conn_id, play::game_event(THUNDER_LEVEL_CHANGE, 0.0));
                }
                HostReply::Unit
            }
            HostQuery::PlayerResetWeather(conn_id) => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let level = player.level_index();
                self.plugin_state.player_weathers.remove(&conn_id);
                let sky = &self.shared.world.levels[level].weather;
                if sky.is_raining() {
                    self.send_to_peer(conn_id, play::game_event(START_RAINING, 0.0));
                    self.send_to_peer(
                        conn_id,
                        play::game_event(RAIN_LEVEL_CHANGE, sky.rain_level()),
                    );
                    self.send_to_peer(
                        conn_id,
                        play::game_event(THUNDER_LEVEL_CHANGE, sky.thunder_level()),
                    );
                } else {
                    self.send_to_peer(conn_id, play::game_event(STOP_RAINING, 0.0));
                    self.send_to_peer(conn_id, play::game_event(RAIN_LEVEL_CHANGE, 0.0));
                    self.send_to_peer(conn_id, play::game_event(THUNDER_LEVEL_CHANGE, 0.0));
                }
                HostReply::Unit
            }
            HostQuery::PlayerGetWeather(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                HostReply::OptBool(self.plugin_state.player_weathers.get(&conn_id).copied())
            }
            HostQuery::PlayerSetCompassTarget { conn_id, pos } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let level = player.level_index();
                let dim = self
                    .shared
                    .world
                    .levels
                    .get(level)
                    .map(|l| l.name.clone())
                    .unwrap_or_else(|| "minecraft:overworld".to_owned());
                self.plugin_state.compass_targets.insert(conn_id, pos);
                let block = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                if let Ok(packet) =
                    play::set_default_spawn_position(&dim, play::pack_position(block), 0.0, 0.0)
                {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerGetCompassTarget(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let pos = self
                    .plugin_state
                    .compass_targets
                    .get(&conn_id)
                    .copied()
                    .unwrap_or_else(|| {
                        let s = &self.shared.world.respawn_data;
                        [f64::from(s.x), f64::from(s.y), f64::from(s.z)]
                    });
                HostReply::Position(pos)
            }
            HostQuery::PlayerSetRespawnLocation { conn_id, pos } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                let dim = self
                    .shared
                    .world
                    .levels
                    .get(player.level_index())
                    .map(|l| l.name.clone())
                    .unwrap_or_else(|| "minecraft:overworld".to_owned());
                let block = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                player.set_respawn_location_live(dim, block);
                HostReply::Unit
            }
            HostQuery::PlayerGetRespawnLocation(conn_id) => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                HostReply::OptPosition(player.respawn_location_snapshot())
            }
            HostQuery::PlayerSetTabListLatency { conn_id, latency } => {
                let Some(uuid) = self.player(conn_id).map(PlayListener::uuid) else {
                    return HostReply::Unavailable;
                };
                self.broadcast(&play::player_info_latency(&[(uuid, latency)]));
                HostReply::Unit
            }
            HostQuery::PlayerSetTabListListed { conn_id, listed } => {
                let Some(uuid) = self.player(conn_id).map(PlayListener::uuid) else {
                    return HostReply::Unavailable;
                };
                self.broadcast(&play::player_info_listed(uuid, listed));
                HostReply::Unit
            }
            HostQuery::PlayerSetTabListOrder { conn_id, order } => {
                let Some(uuid) = self.player(conn_id).map(PlayListener::uuid) else {
                    return HostReply::Unavailable;
                };
                self.broadcast(&play::player_info_list_order(uuid, order));
                HostReply::Unit
            }
            HostQuery::PlayerSendResourcePack { conn_id, pack } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                if let Ok(packet) =
                    play::resource_pack_push(&calcite_protocol::configuration::ResourcePackPush {
                        id: pack.id,
                        url: &pack.url,
                        hash: &pack.hash,
                        required: pack.required,
                        prompt: pack.prompt.as_ref(),
                    })
                {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerRemoveResourcePack { conn_id, id } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.send_to_peer(conn_id, play::resource_pack_pop(Some(id)));
                HostReply::Unit
            }
            HostQuery::PlayerClearResourcePacks(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.send_to_peer(conn_id, play::resource_pack_pop(None));
                HostReply::Unit
            }
            HostQuery::PlayerSendGameEvent {
                conn_id,
                event,
                value,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.send_to_peer(conn_id, play::game_event(event, value));
                HostReply::Unit
            }
            HostQuery::PlayerSendEntityStatus {
                conn_id,
                entity_id,
                status,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.send_to_peer(conn_id, play::entity_event(entity_id, status));
                HostReply::Unit
            }
            HostQuery::InventorySize(target) => {
                let Some(items) = self.inventory_snapshot(target) else {
                    return HostReply::Unavailable;
                };
                HostReply::U32(items.len() as u32)
            }
            HostQuery::InventoryIsEmpty(target) => {
                let Some(items) = self.inventory_snapshot(target) else {
                    return HostReply::Unavailable;
                };
                let empty = items
                    .iter()
                    .all(|opt| opt.as_ref().is_none_or(ItemStack::is_empty));
                HostReply::Bool(empty)
            }
            HostQuery::InventoryGetItem { target, slot } => {
                let Some(items) = self.inventory_snapshot(target) else {
                    return HostReply::Unavailable;
                };
                let item = items
                    .get(slot as usize)
                    .and_then(|opt| opt.as_ref())
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .map(Box::new);
                HostReply::Item(item)
            }
            HostQuery::InventorySetItem { target, slot, item } => {
                if !self.inventory_write_slot(target, slot as usize, item.map(|b| *b)) {
                    return HostReply::Unavailable;
                }
                HostReply::Unit
            }
            HostQuery::InventoryRemoveItem { target, slot } => {
                let Some(prev) = self.inventory_swap_slot(target, slot as usize, None) else {
                    return HostReply::Unavailable;
                };
                HostReply::Item(prev.map(Box::new))
            }
            HostQuery::InventoryClear(target) => {
                if !self.inventory_clear_target(target) {
                    return HostReply::Unavailable;
                }
                HostReply::Unit
            }
            HostQuery::InventoryGetAll(target) => {
                let Some(items) = self.inventory_snapshot(target) else {
                    return HostReply::Unavailable;
                };
                HostReply::Items(items)
            }
            HostQuery::InventorySetAll { target, items } => {
                if !self.inventory_set_all_target(target, items) {
                    return HostReply::Unavailable;
                }
                HostReply::Unit
            }
            HostQuery::InventoryCountItem { target, item_id } => {
                let Some(items) = self.inventory_snapshot(target) else {
                    return HostReply::Unavailable;
                };
                let total: u32 = items
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty() && item_registry_key(s.item) == item_id)
                    .map(|s| u32::try_from(s.count.max(0)).unwrap_or(0))
                    .sum();
                HostReply::U32(total)
            }
            HostQuery::InventoryContainsItem { target, item_id } => {
                let Some(items) = self.inventory_snapshot(target) else {
                    return HostReply::Unavailable;
                };
                let found = items
                    .into_iter()
                    .flatten()
                    .any(|s| !s.is_empty() && item_registry_key(s.item) == item_id);
                HostReply::Bool(found)
            }
            HostQuery::PlayerGetEquip { conn_id, slot } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                HostReply::Item(player.equip_slot(slot).map(Box::new))
            }
            HostQuery::PlayerSetEquip {
                conn_id,
                slot,
                item,
            } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                let item = item.map(|b| *b);
                let packets = player.set_equip_slot_live(&peer.commands, &self.shared, slot, item);
                self.broadcast_from(conn_id, &packets);
                self.sync_active_plugin_gui(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerSetSelectedSlot { conn_id, slot } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                let packets = player.set_selected_slot_live(&peer.commands, slot);
                self.broadcast_from(conn_id, &packets);
                HostReply::Unit
            }
            HostQuery::PlayerClearArmor(conn_id) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                let packets = player.clear_armor_live(&peer.commands, &self.shared);
                self.broadcast_from(conn_id, &packets);
                HostReply::Unit
            }
            HostQuery::PlayerClearAllInventory(conn_id) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                let packets = player.clear_all_inventory_live(&peer.commands, &self.shared);
                self.broadcast_from(conn_id, &packets);
                self.sync_active_plugin_gui(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerOpenEnderChest(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.open_plugin_gui(conn_id, GuiBacking::EnderChest);
                HostReply::Unit
            }
            HostQuery::GuiCreate { screen_id, title } => {
                HostReply::U64(self.create_plugin_gui(screen_id, title))
            }
            HostQuery::GuiGet(gui_id) => {
                HostReply::Gui(self.plugin_state.plugin_guis.get(&gui_id).map(|gui| {
                    Box::new(GuiSnapshot {
                        screen_id: gui.screen_id,
                        title: gui.title.clone(),
                        size: gui.slots.len() as u32,
                        allow_grab: gui.allow_grab,
                        allow_put: gui.allow_put,
                    })
                }))
            }
            HostQuery::GuiSetAllowGrab { gui_id, allow } => {
                if let Some(gui) = self.plugin_state.plugin_guis.get_mut(&gui_id) {
                    gui.allow_grab = allow;
                }
                HostReply::Unit
            }
            HostQuery::GuiSetAllowPut { gui_id, allow } => {
                if let Some(gui) = self.plugin_state.plugin_guis.get_mut(&gui_id) {
                    gui.allow_put = allow;
                }
                HostReply::Unit
            }
            HostQuery::PlayerOpenGui { conn_id, gui_id } => {
                if self.player(conn_id).is_none()
                    || !self.plugin_state.plugin_guis.contains_key(&gui_id)
                {
                    return HostReply::Unavailable;
                }
                self.open_plugin_gui(conn_id, GuiBacking::Virtual(gui_id));
                HostReply::Unit
            }
            HostQuery::PlayerSendRawPacket { conn_id, bytes } => {
                let Some(peer) = self.peers.get(&conn_id).filter(|peer| {
                    peer.closing.is_none() && matches!(peer.listener, Listener::Play(_))
                }) else {
                    return HostReply::Unavailable;
                };
                HostReply::Result(
                    peer.commands
                        .send(crate::messages::Command::Send(bytes))
                        .map_err(|_| "player connection is closed".to_owned()),
                )
            }
            HostQuery::PlayerSendCustomPayload {
                conn_id,
                channel,
                data,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                match play::custom_payload(&channel, &data) {
                    Ok(packet) => {
                        self.send_to_peer(conn_id, packet);
                        HostReply::Result(Ok(()))
                    }
                    Err(err) => HostReply::Result(Err(format!(
                        "failed to encode custom payload '{channel}': {err:?}"
                    ))),
                }
            }
            HostQuery::PlayerClearDisplayName(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.plugin_state.custom_display_names.remove(&conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerSendHealth(conn_id) => {
                let Some(peer) = self.peers.get(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &peer.listener else {
                    return HostReply::Unavailable;
                };
                player.send_health_live(&peer.commands);
                HostReply::Unit
            }
            HostQuery::PlayerResetTitle(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.send_to_peer(conn_id, play::clear_titles(true));
                HostReply::Unit
            }
            HostQuery::PlayerStopAllSounds(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                if let Ok(packet) = play::stop_sound(None, None) {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerSendBlockDamage {
                conn_id,
                pos,
                progress,
            } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let stage = if (0.0..=1.0).contains(&progress) {
                    (progress * 9.0).round() as i32
                } else {
                    -1
                };
                let packet = play::block_destruction(player.entity_id(), pos, stage);
                self.send_to_peer(conn_id, packet);
                HostReply::Unit
            }
            HostQuery::PlayerLookAt { conn_id, target } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                self.send_to_peer(conn_id, play::player_look_at(true, target, None));
                HostReply::Unit
            }
            HostQuery::PlayerSwingHand { conn_id, offhand } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.swing_hand_live(&peer.commands, offhand);
                self.flush_signals(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerClearRespawnLocation(conn_id) => {
                let Some(player) = self.player_mut(conn_id) else {
                    return HostReply::Unavailable;
                };
                player.clear_respawn_location_live();
                HostReply::Unit
            }
            HostQuery::PlayerSetRespawnLocationFull {
                conn_id,
                level,
                pos,
                yaw,
                pitch,
                force,
            } => {
                let Some(dim) = self
                    .shared
                    .world
                    .levels
                    .get(level)
                    .map(|l| l.name.clone())
                else {
                    return HostReply::Unavailable;
                };
                let Some(player) = self.player_mut(conn_id) else {
                    return HostReply::Unavailable;
                };
                player.set_respawn_location_full_live(dim, pos, yaw, pitch, force);
                HostReply::Unit
            }
            HostQuery::PlayerWakeUp(conn_id) => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                if player.is_sleeping() {
                    self.wake_up(conn_id, false);
                }
                HostReply::Unit
            }
            HostQuery::PlayerSendCustomChatCompletions {
                conn_id,
                action,
                entries,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let mut writer = PacketWriter::new(CUSTOM_CHAT_COMPLETIONS);
                writer
                    .varint(action.clamp(0, 2))
                    .varint(i32::try_from(entries.len()).unwrap_or(i32::MAX));
                for entry in &entries {
                    if writer.utf(entry, 32_767).is_err() {
                        return HostReply::Result(Err(
                            "custom chat completion entry too long".to_owned()
                        ));
                    }
                }
                self.send_to_peer(conn_id, writer.finish());
                HostReply::Unit
            }
            HostQuery::PlayerPlaySoundWithSeed {
                conn_id,
                sound,
                category,
                pos,
                volume,
                pitch,
                seed,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let req = SoundRequest {
                    sound_name: sound,
                    is_custom: false,
                    category,
                    pos: Some(pos),
                    volume,
                    pitch,
                };
                if let Some(packet) = build_sound_packet(&req, pos, seed) {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerPlayEntitySound {
                conn_id,
                entity_id,
                sound,
                category,
                volume,
                pitch,
                seed,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let packet = if let Some(id) =
                    registry("minecraft:sound_event").and_then(|r| r.id_of(&sound))
                {
                    Some(play::sound_entity(
                        id as i32, category, entity_id, volume, pitch, seed,
                    ))
                } else {
                    play::direct_sound_entity(
                        &sound,
                        None,
                        (category, entity_id),
                        (volume, pitch),
                        seed,
                    )
                    .ok()
                };
                if let Some(packet) = packet {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerSendBossbarRaw {
                conn_id,
                id,
                action,
                title,
                health,
                color,
                division,
                flags,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let title_tag = title.unwrap_or_else(|| Tag::String(String::new()));
                let packet = match action {
                    0 => Some(play::add_boss_bar(
                        id,
                        &play::BossBarLook {
                            name: &title_tag,
                            progress: health,
                            color: i32::from(color),
                            overlay: i32::from(division),
                            properties: flags,
                        },
                    )),
                    1 => Some(play::remove_boss_bar(id)),
                    2 => Some(play::boss_bar_progress(id, health)),
                    3 => Some(play::boss_bar_name(id, &title_tag)),
                    4 => Some(play::boss_bar_style(id, i32::from(color), i32::from(division))),
                    5 => Some(play::boss_bar_properties(id, flags)),
                    _ => None,
                };
                if let Some(packet) = packet {
                    self.send_to_peer(conn_id, packet);
                }
                HostReply::Unit
            }
            HostQuery::PlayerPerformCommand { conn_id, command } => {
                let cmd = trim_slash(&command).to_owned();
                let Some(source) = self.player_source(conn_id) else {
                    return HostReply::Unavailable;
                };
                let parsed = parse_line(&self.shared.commands, &cmd, &source);
                let ok = parsed.is_ok();
                self.perform_finished(source, parsed, &cmd);
                HostReply::Bool(ok)
            }
            HostQuery::PlayerChat { conn_id, message } => {
                if let Some(cmd) = message.strip_prefix('/') {
                    let Some(source) = self.player_source(conn_id) else {
                        return HostReply::Unavailable;
                    };
                    self.perform_unsigned_player_command(conn_id, source, cmd);
                    return HostReply::Unit;
                }
                let Some(uuid) = self.player(conn_id).map(PlayListener::uuid) else {
                    return HostReply::Unavailable;
                };
                let msg = PlayerChatMessage::unsigned(uuid, message.clone());
                self.chain_chat(conn_id, Chained::Chat(msg), Some(message));
                HostReply::Unit
            }
            HostQuery::PlayerSetSneaking { conn_id, sneaking } => {
                let Some(player) = self.player_mut(conn_id) else {
                    return HostReply::Unavailable;
                };
                player.set_entity_sneaking(sneaking);
                self.sync_player_dirty(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerSetSprinting { conn_id, sprinting } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return HostReply::Unavailable;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return HostReply::Unavailable;
                };
                player.set_entity_sprinting(&peer.commands, sprinting);
                self.sync_player_dirty(conn_id);
                HostReply::Unit
            }
            HostQuery::PlayerSendRawPacketUnobserved { conn_id, bytes } => {
                let Some(peer) = self.peers.get(&conn_id).filter(|peer| {
                    peer.closing.is_none() && matches!(peer.listener, Listener::Play(_))
                }) else {
                    return HostReply::Unavailable;
                };
                HostReply::Result(
                    peer.commands
                        .send(Command::BypassPacketEvents(Box::new(Command::Send(bytes))))
                        .map_err(|_| "player connection is closed".to_owned()),
                )
            }
            _ => HostReply::Unavailable,
        }
    }

    fn inventory_snapshot(&self, target: InventoryTarget) -> Option<Vec<Option<ItemStack>>> {
        match target {
            InventoryTarget::PlayerMain(conn_id) => {
                let player = self.player(conn_id)?;
                Some((0..36).map(|slot| player.inventory_slot(slot)).collect())
            }
            InventoryTarget::PlayerEnder(conn_id) => {
                let player = self.player(conn_id)?;
                Some(player.ender_items_snapshot())
            }
            InventoryTarget::Gui(gui_id) => {
                let gui = self.plugin_state.plugin_guis.get(&gui_id)?;
                Some(gui.slots.clone())
            }
            InventoryTarget::BlockEntity { level_index, pos } => {
                self.block_entity_inventory_snapshot(level_index, pos)
            }
        }
    }

    fn inventory_swap_slot(
        &mut self,
        target: InventoryTarget,
        slot: usize,
        item: Option<ItemStack>,
    ) -> Option<Option<ItemStack>> {
        let cleaned = item.filter(|s| !s.is_empty());
        match target {
            InventoryTarget::PlayerMain(conn_id) => {
                if slot >= 36 {
                    return None;
                }
                let peer = self.peers.get_mut(&conn_id)?;
                let Listener::Play(player) = &mut peer.listener else {
                    return None;
                };
                let prev = player.inventory_slot(slot);
                let packets =
                    player.set_inventory_slot_live(&peer.commands, &self.shared, slot, cleaned);
                self.broadcast_from(conn_id, &packets);
                self.sync_active_plugin_gui(conn_id);
                Some(prev)
            }
            InventoryTarget::PlayerEnder(conn_id) => {
                let peer = self.peers.get_mut(&conn_id)?;
                let Listener::Play(player) = &mut peer.listener else {
                    return None;
                };
                if slot >= player.ender_items_snapshot().len() {
                    return None;
                }
                let prev = player.ender_item_at(slot);
                player.set_ender_item_at(slot, cleaned);
                self.sync_active_plugin_gui(conn_id);
                Some(prev)
            }
            InventoryTarget::Gui(gui_id) => {
                let gui = self.plugin_state.plugin_guis.get_mut(&gui_id)?;
                let target_slot = gui.slots.get_mut(slot)?;
                let prev = target_slot.take().filter(|s| !s.is_empty());
                *target_slot = cleaned;
                self.sync_virtual_gui_viewers(gui_id);
                Some(prev)
            }
            InventoryTarget::BlockEntity { level_index, pos } => {
                self.block_entity_inventory_swap_slot(level_index, pos, slot, cleaned)
            }
        }
    }

    fn inventory_write_slot(
        &mut self,
        target: InventoryTarget,
        slot: usize,
        item: Option<ItemStack>,
    ) -> bool {
        self.inventory_swap_slot(target, slot, item).is_some()
    }

    fn inventory_clear_target(&mut self, target: InventoryTarget) -> bool {
        match target {
            InventoryTarget::PlayerMain(conn_id) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return false;
                };
                let packets = player.clear_main_inventory_live(&peer.commands, &self.shared);
                self.broadcast_from(conn_id, &packets);
                self.sync_active_plugin_gui(conn_id);
                true
            }
            InventoryTarget::PlayerEnder(conn_id) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return false;
                };
                player.clear_ender_items();
                self.sync_active_plugin_gui(conn_id);
                true
            }
            InventoryTarget::Gui(gui_id) => {
                let Some(gui) = self.plugin_state.plugin_guis.get_mut(&gui_id) else {
                    return false;
                };
                gui.slots.fill(None);
                self.sync_virtual_gui_viewers(gui_id);
                true
            }
            InventoryTarget::BlockEntity { level_index, pos } => {
                self.block_entity_inventory_clear(level_index, pos)
            }
        }
    }

    fn inventory_set_all_target(
        &mut self,
        target: InventoryTarget,
        items: Vec<Option<ItemStack>>,
    ) -> bool {
        match target {
            InventoryTarget::PlayerMain(conn_id) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return false;
                };
                for slot in 0..36 {
                    let next = items.get(slot).and_then(Clone::clone);
                    player.set_inventory_slot_raw(slot, next);
                }
                player.sync_all_inventory(&peer.commands, &self.shared);
                let packets = player.sync_equipment_live(&peer.commands);
                self.broadcast_from(conn_id, &packets);
                self.sync_active_plugin_gui(conn_id);
                true
            }
            InventoryTarget::PlayerEnder(conn_id) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return false;
                };
                let len = player.ender_items_snapshot().len();
                for slot in 0..len {
                    let next = items.get(slot).and_then(Clone::clone);
                    player.set_ender_item_at(slot, next);
                }
                self.sync_active_plugin_gui(conn_id);
                true
            }
            InventoryTarget::Gui(gui_id) => {
                let Some(gui) = self.plugin_state.plugin_guis.get_mut(&gui_id) else {
                    return false;
                };
                for (slot, dst) in gui.slots.iter_mut().enumerate() {
                    *dst = items
                        .get(slot)
                        .and_then(Clone::clone)
                        .filter(|s| !s.is_empty());
                }
                self.sync_virtual_gui_viewers(gui_id);
                true
            }
            InventoryTarget::BlockEntity { level_index, pos } => {
                self.block_entity_inventory_set_all(level_index, pos, items)
            }
        }
    }
}
