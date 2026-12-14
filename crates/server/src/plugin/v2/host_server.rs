#![forbid(unsafe_code)]
#![deny(clippy::all)]

use calcite_data::{VERSION_NAME, registry};
use wasmtime::component::{Accessor, HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::permission::{
    Permission as V1Permission, PermissionDefault as V1PermissionDefault,
    PermissionLevel as V1PermLevel,
};
use crate::plugin::bridge::{
    BanIpRequest, BanPlayerRequest, BannedIpRecord, BannedPlayerRecord, HostQuery, HostReply,
    ServerExtendedInfo, ServerLinkWire, ServerTickInfoWire,
};
use crate::plugin::host_server::{unexpected_reply, unsupported};
use crate::plugin::state::{HostAction, OpSnapshot, PlayerSnapshot, PluginState, WorldHandle};
use crate::plugin::v2::bindings::generated::pumpkin::plugin::{
    advancement::AdvancementInfo,
    common::GameMode,
    datapack::DatapackManager,
    enchantments::{CustomEnchantment, EnchantmentManager},
    permission::{Permission, PermissionChild, PermissionDefault, PermissionLevel},
    player::{
        BanIpOptions, BanPlayerOptions, KnownServerLink, Player, ServerLink, ServerLinkLabel,
    },
    recipe::RecipeManager,
    server::{
        self, BanManager, BannedIpEntry, BannedPlayerEntry, CommandSender, Difficulty, Dimension,
        HostBanManager, HostBanManagerWithStore, HostOpManager, HostOpManagerWithStore, HostServer,
        HostServerWithStore, HostWhitelistManager, HostWhitelistManagerWithStore, OpEntry,
        OpManager, Server, ServerTickInfo, SoundEntry, SysInfo, WhitelistEntry, WhitelistManager,
    },
    text::TextComponent,
    uuid::Uuid,
    world::World,
};
use crate::plugin::v2::host_core::take_v2_text;
use crate::system_info;

pub(crate) fn register_server_v2(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    server::add_to_linker::<_, HasSelf<PluginState>>(linker, |state| state)
}

pub fn push_v2_server(state: &mut PluginState) -> Resource<Server> {
    Resource::new_own(state.servers.insert(()))
}

pub fn push_v2_player(state: &mut PluginState, player: PlayerSnapshot) -> Resource<Player> {
    Resource::new_own(state.players.insert(player))
}

pub fn take_v2_player(
    state: &mut PluginState,
    player: Resource<Player>,
) -> wasmtime::Result<PlayerSnapshot> {
    state
        .players
        .remove(player.rep())
        .ok_or_else(|| wasmtime::format_err!("stale player handle"))
}

pub fn push_v2_players(
    state: &mut PluginState,
    players: Vec<PlayerSnapshot>,
) -> Vec<Resource<Player>> {
    players
        .into_iter()
        .map(|p| push_v2_player(state, p))
        .collect()
}

pub fn wit_uuid_from_u128_v2(id: u128) -> Uuid {
    Uuid {
        high: (id >> 64) as u64,
        low: id as u64,
    }
}

pub fn u128_from_wit_uuid_v2(id: Uuid) -> u128 {
    (u128::from(id.high) << 64) | u128::from(id.low)
}

pub fn permission_level_from_v2(level: u8) -> PermissionLevel {
    match level {
        0 => PermissionLevel::Zero,
        1 => PermissionLevel::One,
        2 => PermissionLevel::Two,
        3 => PermissionLevel::Three,
        _ => PermissionLevel::Four,
    }
}

pub fn permission_level_to_v2(level: PermissionLevel) -> u8 {
    match level {
        PermissionLevel::Zero => 0,
        PermissionLevel::One => 1,
        PermissionLevel::Two => 2,
        PermissionLevel::Three => 3,
        PermissionLevel::Four => 4,
    }
}

pub fn game_mode_from_v2(mode: u8) -> GameMode {
    match mode {
        1 => GameMode::Creative,
        2 => GameMode::Adventure,
        3 => GameMode::Spectator,
        _ => GameMode::Survival,
    }
}

pub fn game_mode_to_v2(mode: GameMode) -> u8 {
    match mode {
        GameMode::Survival => 0,
        GameMode::Creative => 1,
        GameMode::Adventure => 2,
        GameMode::Spectator => 3,
    }
}

fn difficulty_from_u8_v2(difficulty: u8) -> Difficulty {
    match difficulty {
        0 => Difficulty::Peaceful,
        1 => Difficulty::Easy,
        2 => Difficulty::Normal,
        _ => Difficulty::Hard,
    }
}

fn difficulty_to_u8_v2(difficulty: Difficulty) -> u8 {
    match difficulty {
        Difficulty::Peaceful => 0,
        Difficulty::Easy => 1,
        Difficulty::Normal => 2,
        Difficulty::Hard => 3,
    }
}

fn permission_to_v2(perm: &V1Permission) -> Permission {
    let default = match perm.default {
        V1PermissionDefault::Deny => PermissionDefault::Deny,
        V1PermissionDefault::Allow => PermissionDefault::Allow,
        V1PermissionDefault::Op(lvl) => PermissionDefault::Op(match lvl {
            V1PermLevel::Zero => PermissionLevel::Zero,
            V1PermLevel::One => PermissionLevel::One,
            V1PermLevel::Two => PermissionLevel::Two,
            V1PermLevel::Three => PermissionLevel::Three,
            V1PermLevel::Four => PermissionLevel::Four,
        }),
    };
    let children = perm
        .children
        .iter()
        .map(|c| PermissionChild {
            node: c.node.clone(),
            value: c.value,
        })
        .collect();
    Permission {
        node: perm.node.clone(),
        description: perm.description.clone(),
        default,
        children,
    }
}

pub(crate) fn server_links_from_v2(
    state: &mut PluginState,
    links: Vec<ServerLink>,
) -> wasmtime::Result<Vec<ServerLinkWire>> {
    let mut out = Vec::with_capacity(links.len());
    for link in links {
        match link.label {
            ServerLinkLabel::Known(known) => {
                let id = match known {
                    KnownServerLink::BugReport => 0,
                    KnownServerLink::CommunityGuidelines => 1,
                    KnownServerLink::Support => 2,
                    KnownServerLink::Status => 3,
                    KnownServerLink::Feedback => 4,
                    KnownServerLink::Community => 5,
                    KnownServerLink::Website => 6,
                    KnownServerLink::Forums => 7,
                    KnownServerLink::News => 8,
                    KnownServerLink::Announcements => 9,
                };
                out.push(ServerLinkWire {
                    known_id: Some(id),
                    custom_label: None,
                    url: link.url,
                });
            }
            ServerLinkLabel::Custom(tc) => {
                let tag = take_v2_text(state, tc)?.to_nbt();
                out.push(ServerLinkWire {
                    known_id: None,
                    custom_label: Some(tag),
                    url: link.url,
                });
            }
        }
    }
    Ok(out)
}

pub(crate) fn require_live_unit_v2(
    state: &PluginState,
    method: &str,
    query: HostQuery,
) -> wasmtime::Result<()> {
    match state.require_live(method, query)? {
        HostReply::Unit => Ok(()),
        other => Err(unexpected_reply(method, other)),
    }
}

pub(crate) fn ban_player_by_options_v2(
    state: &mut PluginState,
    method: &str,
    name: String,
    uuid: u128,
    options: BanPlayerOptions,
) -> wasmtime::Result<()> {
    let reason = options
        .reason
        .map(|tc| take_v2_text(state, tc).map(|t| t.to_nbt()))
        .transpose()?;
    let request = BanPlayerRequest {
        name,
        uuid,
        reason,
        source: options.source,
        expires_at_utc: options.expires_at_utc,
        duration_seconds: options.duration_seconds,
        kick_if_online: options.kick_if_online,
        log_to_console: options.log_to_console,
    };
    require_live_unit_v2(state, method, HostQuery::BanPlayer(Box::new(request)))
}

pub(crate) fn ban_ip_by_options_v2(
    state: &mut PluginState,
    method: &str,
    ip: String,
    options: BanIpOptions,
) -> wasmtime::Result<()> {
    let reason = options
        .reason
        .map(|tc| take_v2_text(state, tc).map(|t| t.to_nbt()))
        .transpose()?;
    let request = BanIpRequest {
        ip,
        reason,
        source: options.source,
        expires_at_utc: options.expires_at_utc,
        duration_seconds: options.duration_seconds,
        kick_matching_players: options.kick_matching_players,
        log_to_console: options.log_to_console,
    };
    require_live_unit_v2(state, method, HostQuery::BanIp(Box::new(request)))
}

fn op_entry_from_snapshot_v2(op: OpSnapshot) -> OpEntry {
    OpEntry {
        uuid: wit_uuid_from_u128_v2(op.uuid),
        name: op.name,
        level: permission_level_from_v2(op.level),
        bypasses_player_limit: op.bypasses_player_limit,
    }
}

fn banned_player_from_record_v2(entry: BannedPlayerRecord) -> BannedPlayerEntry {
    BannedPlayerEntry {
        uuid: wit_uuid_from_u128_v2(entry.uuid),
        name: entry.name,
        created: entry.created,
        source: entry.source,
        expires: entry.expires,
        reason: entry.reason,
    }
}

fn banned_ip_from_record_v2(entry: BannedIpRecord) -> BannedIpEntry {
    BannedIpEntry {
        ip: entry.ip,
        created: entry.created,
        source: entry.source,
        expires: entry.expires,
        reason: entry.reason,
    }
}

fn extended_info_live_or_snapshot(
    state: &PluginState,
    method: &str,
) -> wasmtime::Result<ServerExtendedInfo> {
    match state.query_live(HostQuery::ServerGetExtendedInfo) {
        Some(HostReply::ServerExtendedInfo(info)) => Ok(*info),
        Some(other) => Err(unexpected_reply(method, other)),
        None => Ok(ServerExtendedInfo {
            difficulty_locked: false,
            spawn_protection_radius: 0,
            port: if state.snapshot.port == 0 {
                25565
            } else {
                state.snapshot.port
            },
            java_ip: state.snapshot.java_ip.clone(),
            pvp_enabled: true,
            whitelist_enforced: false,
            op_permission_level: 4,
            idle_timeout: 0,
            default_gamemode: state.snapshot.default_gamemode,
        }),
    }
}

impl server::Host for PluginState {}

impl HostServer for PluginState {
    fn get_sys_info(&mut self, _self_: Resource<Server>) -> wasmtime::Result<SysInfo> {
        #[cfg(feature = "gui")]
        let total_memory = Some(system_info::total_kilobytes().saturating_mul(1024));
        #[cfg(not(feature = "gui"))]
        let total_memory = None;
        let build = system_info::build();

        Ok(SysInfo {
            cpu_count: u32::try_from(system_info::cores()).ok(),
            total_memory,
            used_memory: Some(system_info::resident_kilobytes().saturating_mul(1024)),
            os_name: Some(system_info::distribution()),
            os_version: Some(system_info::kernel()),
            pumpkin_version: format!("magma-plugin-{build} (pumpkin-wit-0.2.0)"),
        })
    }

    fn get_difficulty(&mut self, _self_: Resource<Server>) -> wasmtime::Result<Difficulty> {
        match self.query_live(HostQuery::GetServerSummary) {
            Some(HostReply::ServerSummary(summary)) => {
                Ok(difficulty_from_u8_v2(summary.difficulty))
            }
            Some(other) => Err(unexpected_reply("server.get-difficulty", other)),
            None => Ok(difficulty_from_u8_v2(self.snapshot.difficulty)),
        }
    }

    fn is_difficulty_locked(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        Ok(extended_info_live_or_snapshot(self, "server.is-difficulty-locked")?.difficulty_locked)
    }

    fn get_player_count(&mut self, _self_: Resource<Server>) -> wasmtime::Result<u32> {
        match self.query_live(HostQuery::GetServerSummary) {
            Some(HostReply::ServerSummary(summary)) => Ok(summary.player_count),
            Some(other) => Err(unexpected_reply("server.get-player-count", other)),
            None => Ok(u32::try_from(self.snapshot.players.len()).unwrap_or(u32::MAX)),
        }
    }

    fn get_mspt(&mut self, _self_: Resource<Server>) -> wasmtime::Result<f64> {
        Ok(self.snapshot.mspt)
    }

    fn get_tps(&mut self, _self_: Resource<Server>) -> wasmtime::Result<f64> {
        Ok(self.snapshot.tps)
    }

    fn get_all_players(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Vec<Resource<Player>>> {
        match self.query_live(HostQuery::GetAllPlayers) {
            Some(HostReply::Players(players)) => Ok(push_v2_players(self, players)),
            Some(other) => Err(unexpected_reply("server.get-all-players", other)),
            None => {
                let players = self.snapshot.players.clone();
                Ok(push_v2_players(self, players))
            }
        }
    }

    fn get_player_by_name(
        &mut self,
        _self_: Resource<Server>,
        name: String,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        match self.query_live(HostQuery::GetPlayerByName(name.clone())) {
            Some(HostReply::Player(found)) => Ok(found.map(|p| push_v2_player(self, p))),
            Some(other) => Err(unexpected_reply("server.get-player-by-name", other)),
            None => {
                let found = self
                    .snapshot
                    .players
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                    .cloned();
                Ok(found.map(|p| push_v2_player(self, p)))
            }
        }
    }

    fn get_player_by_uuid(
        &mut self,
        _self_: Resource<Server>,
        id: Uuid,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        let target = u128_from_wit_uuid_v2(id);
        match self.query_live(HostQuery::GetPlayerByUuid(target)) {
            Some(HostReply::Player(found)) => Ok(found.map(|p| push_v2_player(self, p))),
            Some(other) => Err(unexpected_reply("server.get-player-by-uuid", other)),
            None => {
                let found = self
                    .snapshot
                    .players
                    .iter()
                    .find(|p| p.uuid == target)
                    .cloned();
                Ok(found.map(|p| push_v2_player(self, p)))
            }
        }
    }

    fn get_all_worlds(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Vec<Resource<World>>> {
        match self.require_live("server.get-all-worlds", HostQuery::GetAllWorlds)? {
            HostReply::Worlds(worlds) => Ok(worlds
                .into_iter()
                .map(|w| {
                    Resource::new_own(self.worlds.insert(WorldHandle {
                        level_index: w.level_index,
                        name: w.name,
                    }))
                })
                .collect()),
            other => Err(unexpected_reply("server.get-all-worlds", other)),
        }
    }

    fn get_world_by_name(
        &mut self,
        _self_: Resource<Server>,
        name: String,
    ) -> wasmtime::Result<Option<Resource<World>>> {
        match self.require_live("server.get-world-by-name", HostQuery::GetWorldByName(name))? {
            HostReply::World(world) => Ok(world.map(|w| {
                Resource::new_own(self.worlds.insert(WorldHandle {
                    level_index: w.level_index,
                    name: w.name,
                }))
            })),
            other => Err(unexpected_reply("server.get-world-by-name", other)),
        }
    }

    fn has_world(&mut self, _self_: Resource<Server>, name: String) -> wasmtime::Result<bool> {
        match self.require_live("server.has-world", HostQuery::HasWorld(name))? {
            HostReply::Bool(exists) => Ok(exists),
            other => Err(unexpected_reply("server.has-world", other)),
        }
    }

    fn get_players_in_world(
        &mut self,
        _self_: Resource<Server>,
        world_ref: Resource<World>,
    ) -> wasmtime::Result<Vec<Resource<Player>>> {
        let world = self
            .worlds
            .remove(world_ref.rep())
            .ok_or_else(|| wasmtime::format_err!("stale world handle"))?;
        match self.require_live(
            "server.get-players-in-world",
            HostQuery::GetPlayersInWorld(world.level_index),
        )? {
            HostReply::Players(players) => Ok(push_v2_players(self, players)),
            other => Err(unexpected_reply("server.get-players-in-world", other)),
        }
    }

    fn get_player_count_in_world(
        &mut self,
        _self_: Resource<Server>,
        world_ref: Resource<World>,
    ) -> wasmtime::Result<u32> {
        let world = self
            .worlds
            .remove(world_ref.rep())
            .ok_or_else(|| wasmtime::format_err!("stale world handle"))?;
        match self.require_live(
            "server.get-player-count-in-world",
            HostQuery::GetPlayerCountInWorld(world.level_index),
        )? {
            HostReply::U32(count) => Ok(count),
            other => Err(unexpected_reply("server.get-player-count-in-world", other)),
        }
    }

    fn delete_message_by_signature(
        &mut self,
        _self_: Resource<Server>,
        _signature: Vec<u8>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("server.delete-message-by-signature"))
    }

    fn delete_message_by_id(
        &mut self,
        _self_: Resource<Server>,
        _signature_id: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("server.delete-message-by-id"))
    }

    fn broadcast_tab_list_header_footer(
        &mut self,
        _self_: Resource<Server>,
        header: Resource<TextComponent>,
        footer: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let header = take_v2_text(self, header)?.to_nbt();
        let footer = take_v2_text(self, footer)?.to_nbt();
        require_live_unit_v2(
            self,
            "server.broadcast-tab-list-header-footer",
            HostQuery::BroadcastTabList { header, footer },
        )
    }

    fn get_max_players(&mut self, _self_: Resource<Server>) -> wasmtime::Result<u32> {
        Ok(self.snapshot.max_players)
    }

    fn is_hardcore(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        Ok(self.snapshot.hardcore)
    }

    fn is_online_mode(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        Ok(self.snapshot.online_mode)
    }

    fn get_motd(&mut self, _self_: Resource<Server>) -> wasmtime::Result<String> {
        Ok(self.snapshot.motd.clone())
    }

    fn has_whitelist(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        match self.query_live(HostQuery::GetServerSummary) {
            Some(HostReply::ServerSummary(summary)) => Ok(summary.whitelist),
            Some(other) => Err(unexpected_reply("server.has-whitelist", other)),
            None => Ok(self.snapshot.whitelist),
        }
    }

    fn get_allow_nether(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        Ok(self.snapshot.allow_nether)
    }

    fn get_allow_end(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        Ok(self.snapshot.allow_end)
    }

    fn get_view_distance(&mut self, _self_: Resource<Server>) -> wasmtime::Result<u8> {
        Ok(self.snapshot.view_distance)
    }

    fn get_simulation_distance(&mut self, _self_: Resource<Server>) -> wasmtime::Result<u8> {
        Ok(self.snapshot.simulation_distance)
    }

    fn get_default_gamemode(&mut self, _self_: Resource<Server>) -> wasmtime::Result<GameMode> {
        let info = extended_info_live_or_snapshot(self, "server.get-default-gamemode")?;
        Ok(game_mode_from_v2(info.default_gamemode))
    }

    fn get_spawn_protection_radius(&mut self, _self_: Resource<Server>) -> wasmtime::Result<u32> {
        Ok(
            extended_info_live_or_snapshot(self, "server.get-spawn-protection-radius")?
                .spawn_protection_radius,
        )
    }

    fn get_port(&mut self, _self_: Resource<Server>) -> wasmtime::Result<u16> {
        Ok(extended_info_live_or_snapshot(self, "server.get-port")?.port)
    }

    fn get_minecraft_version(&mut self, _self_: Resource<Server>) -> wasmtime::Result<String> {
        Ok(VERSION_NAME.to_owned())
    }

    fn get_recipe_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<RecipeManager>> {
        Err(unsupported("server.get-recipe-manager"))
    }

    fn get_op_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<OpManager>> {
        Ok(Resource::new_own(self.op_managers.insert(())))
    }

    fn get_ban_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<BanManager>> {
        Ok(Resource::new_own(self.ban_managers.insert(())))
    }

    fn get_whitelist_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<WhitelistManager>> {
        Ok(Resource::new_own(self.whitelist_managers.insert(())))
    }

    fn get_advancement(
        &mut self,
        _self_: Resource<Server>,
        _id: String,
    ) -> wasmtime::Result<Option<AdvancementInfo>> {
        Err(unsupported("server.get-advancement"))
    }

    fn get_all_advancement_ids(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Vec<String>> {
        Err(unsupported("server.get-all-advancement-ids"))
    }

    fn get_enchantment_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<EnchantmentManager>> {
        Err(unsupported("server.get-enchantment-manager"))
    }

    fn get_datapack_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<DatapackManager>> {
        Err(unsupported("server.get-datapack-manager"))
    }

    fn set_server_links(
        &mut self,
        _self_: Resource<Server>,
        links: Vec<ServerLink>,
    ) -> wasmtime::Result<()> {
        let converted = server_links_from_v2(self, links)?;
        require_live_unit_v2(
            self,
            "server.set-server-links",
            HostQuery::ServerSetServerLinks(converted),
        )
    }

    fn get_all_permissions(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Vec<Permission>> {
        Ok(self.permissions.values().map(permission_to_v2).collect())
    }

    fn get_java_ip(&mut self, _self_: Resource<Server>) -> wasmtime::Result<String> {
        Ok(extended_info_live_or_snapshot(self, "server.get-java-ip")?.java_ip)
    }

    fn get_bedrock_ip(&mut self, _self_: Resource<Server>) -> wasmtime::Result<Option<String>> {
        Ok(None)
    }

    fn is_pvp_enabled(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        Ok(extended_info_live_or_snapshot(self, "server.is-pvp-enabled")?.pvp_enabled)
    }

    fn is_whitelist_enforced(&mut self, _self_: Resource<Server>) -> wasmtime::Result<bool> {
        Ok(
            extended_info_live_or_snapshot(self, "server.is-whitelist-enforced")?
                .whitelist_enforced,
        )
    }

    fn get_op_permission_level(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<PermissionLevel> {
        let lvl = extended_info_live_or_snapshot(self, "server.get-op-permission-level")?
            .op_permission_level;
        Ok(permission_level_from_v2(lvl))
    }

    fn get_idle_timeout(&mut self, _self_: Resource<Server>) -> wasmtime::Result<i32> {
        Ok(extended_info_live_or_snapshot(self, "server.get-idle-timeout")?.idle_timeout)
    }

    fn set_idle_timeout(&mut self, _self_: Resource<Server>, minutes: i32) -> wasmtime::Result<()> {
        require_live_unit_v2(
            self,
            "server.set-idle-timeout",
            HostQuery::ServerSetIdleTimeout(minutes),
        )
    }

    fn set_default_gamemode(
        &mut self,
        _self_: Resource<Server>,
        mode: GameMode,
    ) -> wasmtime::Result<()> {
        require_live_unit_v2(
            self,
            "server.set-default-gamemode",
            HostQuery::ServerSetDefaultGameMode(game_mode_to_v2(mode)),
        )
    }

    fn get_tick_info(&mut self, _self_: Resource<Server>) -> wasmtime::Result<ServerTickInfo> {
        match self.require_live("server.get-tick-info", HostQuery::ServerGetTickInfo)? {
            HostReply::ServerTickInfo(info) => {
                let ServerTickInfoWire {
                    tick_rate,
                    is_frozen,
                    is_sprinting,
                    is_stepping,
                    average_tick_time,
                    tick_count,
                    tick_times_nanos,
                } = *info;
                Ok(ServerTickInfo {
                    tick_rate,
                    is_frozen,
                    is_sprinting,
                    is_stepping,
                    average_tick_time,
                    tick_count,
                    tick_times_nanos,
                })
            }
            other => Err(unexpected_reply("server.get-tick-info", other)),
        }
    }

    fn set_tick_rate(&mut self, _self_: Resource<Server>, tick_rate: f32) -> wasmtime::Result<()> {
        if !tick_rate.is_finite() || tick_rate <= 0.0 {
            return Err(wasmtime::format_err!("invalid tick rate {tick_rate}"));
        }
        require_live_unit_v2(
            self,
            "server.set-tick-rate",
            HostQuery::ServerSetTickRate(tick_rate),
        )
    }

    fn set_tick_frozen(&mut self, _self_: Resource<Server>, frozen: bool) -> wasmtime::Result<()> {
        require_live_unit_v2(
            self,
            "server.set-tick-frozen",
            HostQuery::ServerSetTickFrozen(frozen),
        )
    }

    fn list_sounds(&mut self, _self_: Resource<Server>) -> wasmtime::Result<Vec<SoundEntry>> {
        let Some(reg) = registry("minecraft:sound_event") else {
            return Ok(Vec::new());
        };
        Ok(reg
            .entries
            .iter()
            .enumerate()
            .map(|(id, &name)| SoundEntry {
                id: u32::try_from(id).unwrap_or(0),
                name: name.to_owned(),
            })
            .collect())
    }

    fn drop(&mut self, rep: Resource<Server>) -> wasmtime::Result<()> {
        self.servers.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostServerWithStore<T> for HasSelf<PluginState> {
    async fn set_difficulty(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        difficulty: Difficulty,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            require_live_unit_v2(
                state,
                "server.set-difficulty",
                HostQuery::ServerSetDifficulty(difficulty_to_u8_v2(difficulty)),
            )
        })
    }

    async fn set_difficulty_locked(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        locked: bool,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            require_live_unit_v2(
                state,
                "server.set-difficulty-locked",
                HostQuery::ServerSetDifficultyLocked(locked),
            )
        })
    }

    async fn execute_command(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        command: String,
        sender: CommandSender,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let sender_player = match sender {
                CommandSender::Console => None,
                CommandSender::Player(handle) => Some(take_v2_player(state, handle)?.conn_id),
            };
            state.actions.push(HostAction::ExecuteCommand {
                command,
                sender_player,
            });
            Ok(())
        })
    }

    async fn create_world(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        _name: String,
        _dimension: Dimension,
    ) -> wasmtime::Result<Resource<World>> {
        Err(unsupported("server.create-world"))
    }

    async fn create_world_with_seed(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        _name: String,
        _dimension: Dimension,
        _seed: Option<i64>,
    ) -> wasmtime::Result<Resource<World>> {
        Err(unsupported("server.create-world-with-seed"))
    }

    async fn unload_world(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        _name: String,
    ) -> wasmtime::Result<Result<(), String>> {
        Err(unsupported("server.unload-world"))
    }

    async fn save_all(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Result<(), String>> {
        accessor.with(|mut access| {
            let state = access.get();
            match state.require_live("server.save-all", HostQuery::SaveAll)? {
                HostReply::Result(res) => Ok(res),
                other => Err(unexpected_reply("server.save-all", other)),
            }
        })
    }

    async fn broadcast_message(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        message: Resource<TextComponent>,
        sender: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let msg_text = take_v2_text(state, message)?;
            let sender_text = take_v2_text(state, sender)?;
            let combined = match sender_text.plain_text().as_str() {
                "" => msg_text.to_nbt(),
                prefix => {
                    let mut tag_list = vec![
                        calcite_nbt::Tag::String(format!("<{prefix}> ")),
                        msg_text.to_nbt(),
                    ];
                    calcite_nbt::Tag::List(std::mem::take(&mut tag_list))
                }
            };
            match state.query_live(HostQuery::BroadcastSystemMessage(combined.clone())) {
                Some(HostReply::Unit) => Ok(()),
                Some(other) => Err(unexpected_reply("server.broadcast-message", other)),
                None => {
                    state.actions.push(HostAction::Broadcast(combined));
                    Ok(())
                }
            }
        })
    }

    async fn get_enchantment(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        _id: String,
    ) -> wasmtime::Result<Option<CustomEnchantment>> {
        Err(unsupported("server.get-enchantment"))
    }

    async fn get_all_enchantment_ids(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Vec<String>> {
        Err(unsupported("server.get-all-enchantment-ids"))
    }

    async fn shutdown(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Server>,
        save: bool,
    ) -> wasmtime::Result<Result<(), String>> {
        accessor.with(|mut access| {
            let state = access.get();
            if !state
                .requested_permissions
                .iter()
                .any(|p| p == "server.shutdown")
            {
                return Ok(Err("missing permission: server.shutdown".to_owned()));
            }
            match state.require_live("server.shutdown", HostQuery::ServerShutdown { save })? {
                HostReply::Result(res) => Ok(res),
                other => Err(unexpected_reply("server.shutdown", other)),
            }
        })
    }
}

impl HostOpManager for PluginState {
    fn is_op(&mut self, _self_: Resource<OpManager>, id: Uuid) -> wasmtime::Result<bool> {
        let target = u128_from_wit_uuid_v2(id);
        match self.query_live(HostQuery::IsOp(target)) {
            Some(HostReply::Bool(is_op)) => Ok(is_op),
            Some(other) => Err(unexpected_reply("op-manager.is-op", other)),
            None => Ok(self.snapshot.ops.iter().any(|op| op.uuid == target)),
        }
    }

    fn get_op(
        &mut self,
        _self_: Resource<OpManager>,
        id: Uuid,
    ) -> wasmtime::Result<Option<OpEntry>> {
        let target = u128_from_wit_uuid_v2(id);
        match self.query_live(HostQuery::GetOp(target)) {
            Some(HostReply::Op(entry)) => Ok(entry.map(op_entry_from_snapshot_v2)),
            Some(other) => Err(unexpected_reply("op-manager.get-op", other)),
            None => Ok(self
                .snapshot
                .ops
                .iter()
                .find(|op| op.uuid == target)
                .cloned()
                .map(op_entry_from_snapshot_v2)),
        }
    }

    fn get_permission_level(
        &mut self,
        _self_: Resource<OpManager>,
        id: Uuid,
    ) -> wasmtime::Result<PermissionLevel> {
        let target = u128_from_wit_uuid_v2(id);
        match self.query_live(HostQuery::GetPermissionLevel(target)) {
            Some(HostReply::U8(level)) => Ok(permission_level_from_v2(level)),
            Some(other) => Err(unexpected_reply("op-manager.get-permission-level", other)),
            None => {
                let level = self
                    .snapshot
                    .ops
                    .iter()
                    .find(|op| op.uuid == target)
                    .map_or(0, |op| op.level);
                Ok(permission_level_from_v2(level))
            }
        }
    }

    fn list_ops(&mut self, _self_: Resource<OpManager>) -> wasmtime::Result<Vec<OpEntry>> {
        match self.query_live(HostQuery::ListOps) {
            Some(HostReply::Ops(ops)) => {
                Ok(ops.into_iter().map(op_entry_from_snapshot_v2).collect())
            }
            Some(other) => Err(unexpected_reply("op-manager.list-ops", other)),
            None => Ok(self
                .snapshot
                .ops
                .iter()
                .cloned()
                .map(op_entry_from_snapshot_v2)
                .collect()),
        }
    }

    fn drop(&mut self, rep: Resource<OpManager>) -> wasmtime::Result<()> {
        self.op_managers.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostOpManagerWithStore<T> for HasSelf<PluginState> {
    async fn op_player(
        accessor: &Accessor<T, Self>,
        _self_: Resource<OpManager>,
        name: String,
        id: Uuid,
        level: PermissionLevel,
        bypasses_player_limit: bool,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            require_live_unit_v2(
                state,
                "op-manager.op-player",
                HostQuery::OpPlayer {
                    name,
                    uuid: u128_from_wit_uuid_v2(id),
                    level: permission_level_to_v2(level),
                    bypasses_player_limit,
                },
            )
        })
    }

    async fn deop_player(
        accessor: &Accessor<T, Self>,
        _self_: Resource<OpManager>,
        id: Uuid,
    ) -> wasmtime::Result<bool> {
        accessor.with(|mut access| {
            let state = access.get();
            match state.require_live(
                "op-manager.deop-player",
                HostQuery::DeopPlayer(u128_from_wit_uuid_v2(id)),
            )? {
                HostReply::Bool(removed) => Ok(removed),
                other => Err(unexpected_reply("op-manager.deop-player", other)),
            }
        })
    }
}

impl HostBanManager for PluginState {
    fn is_player_banned(
        &mut self,
        _self_: Resource<BanManager>,
        id: Uuid,
    ) -> wasmtime::Result<bool> {
        match self.require_live(
            "ban-manager.is-player-banned",
            HostQuery::IsPlayerBanned(u128_from_wit_uuid_v2(id)),
        )? {
            HostReply::Bool(banned) => Ok(banned),
            other => Err(unexpected_reply("ban-manager.is-player-banned", other)),
        }
    }

    fn get_player_ban(
        &mut self,
        _self_: Resource<BanManager>,
        id: Uuid,
    ) -> wasmtime::Result<Option<BannedPlayerEntry>> {
        match self.require_live(
            "ban-manager.get-player-ban",
            HostQuery::GetPlayerBan(u128_from_wit_uuid_v2(id)),
        )? {
            HostReply::PlayerBan(entry) => Ok(entry.map(|r| banned_player_from_record_v2(*r))),
            other => Err(unexpected_reply("ban-manager.get-player-ban", other)),
        }
    }

    fn unban_player(&mut self, _self_: Resource<BanManager>, id: Uuid) -> wasmtime::Result<bool> {
        match self.require_live(
            "ban-manager.unban-player",
            HostQuery::UnbanPlayer(u128_from_wit_uuid_v2(id)),
        )? {
            HostReply::Bool(removed) => Ok(removed),
            other => Err(unexpected_reply("ban-manager.unban-player", other)),
        }
    }

    fn list_player_bans(
        &mut self,
        _self_: Resource<BanManager>,
    ) -> wasmtime::Result<Vec<BannedPlayerEntry>> {
        match self.require_live("ban-manager.list-player-bans", HostQuery::ListPlayerBans)? {
            HostReply::PlayerBans(entries) => Ok(entries
                .into_iter()
                .map(banned_player_from_record_v2)
                .collect()),
            other => Err(unexpected_reply("ban-manager.list-player-bans", other)),
        }
    }

    fn is_ip_banned(&mut self, _self_: Resource<BanManager>, ip: String) -> wasmtime::Result<bool> {
        match self.require_live("ban-manager.is-ip-banned", HostQuery::IsIpBanned(ip))? {
            HostReply::Bool(banned) => Ok(banned),
            other => Err(unexpected_reply("ban-manager.is-ip-banned", other)),
        }
    }

    fn get_ip_ban(
        &mut self,
        _self_: Resource<BanManager>,
        ip: String,
    ) -> wasmtime::Result<Option<BannedIpEntry>> {
        match self.require_live("ban-manager.get-ip-ban", HostQuery::GetIpBan(ip))? {
            HostReply::IpBan(entry) => Ok(entry.map(|r| banned_ip_from_record_v2(*r))),
            other => Err(unexpected_reply("ban-manager.get-ip-ban", other)),
        }
    }

    fn unban_ip(&mut self, _self_: Resource<BanManager>, ip: String) -> wasmtime::Result<bool> {
        match self.require_live("ban-manager.unban-ip", HostQuery::UnbanIp(ip))? {
            HostReply::Bool(removed) => Ok(removed),
            other => Err(unexpected_reply("ban-manager.unban-ip", other)),
        }
    }

    fn list_ip_bans(
        &mut self,
        _self_: Resource<BanManager>,
    ) -> wasmtime::Result<Vec<BannedIpEntry>> {
        match self.require_live("ban-manager.list-ip-bans", HostQuery::ListIpBans)? {
            HostReply::IpBans(entries) => {
                Ok(entries.into_iter().map(banned_ip_from_record_v2).collect())
            }
            other => Err(unexpected_reply("ban-manager.list-ip-bans", other)),
        }
    }

    fn drop(&mut self, rep: Resource<BanManager>) -> wasmtime::Result<()> {
        self.ban_managers.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostBanManagerWithStore<T> for HasSelf<PluginState> {
    async fn ban_player(
        accessor: &Accessor<T, Self>,
        _self_: Resource<BanManager>,
        name: String,
        id: Uuid,
        options: BanPlayerOptions,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            ban_player_by_options_v2(
                state,
                "ban-manager.ban-player",
                name,
                u128_from_wit_uuid_v2(id),
                options,
            )
        })
    }

    async fn ban_ip(
        accessor: &Accessor<T, Self>,
        _self_: Resource<BanManager>,
        ip: String,
        options: BanIpOptions,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            ban_ip_by_options_v2(state, "ban-manager.ban-ip", ip, options)
        })
    }
}

impl HostWhitelistManager for PluginState {
    fn is_enabled(&mut self, _self_: Resource<WhitelistManager>) -> wasmtime::Result<bool> {
        match self.query_live(HostQuery::WhitelistIsEnabled) {
            Some(HostReply::Bool(enabled)) => Ok(enabled),
            Some(other) => Err(unexpected_reply("whitelist-manager.is-enabled", other)),
            None => Ok(self.snapshot.whitelist),
        }
    }

    fn is_whitelisted(
        &mut self,
        _self_: Resource<WhitelistManager>,
        id: Uuid,
    ) -> wasmtime::Result<bool> {
        match self.require_live(
            "whitelist-manager.is-whitelisted",
            HostQuery::IsWhitelisted(u128_from_wit_uuid_v2(id)),
        )? {
            HostReply::Bool(listed) => Ok(listed),
            other => Err(unexpected_reply("whitelist-manager.is-whitelisted", other)),
        }
    }

    fn add_player(
        &mut self,
        _self_: Resource<WhitelistManager>,
        name: String,
        id: Uuid,
    ) -> wasmtime::Result<bool> {
        match self.require_live(
            "whitelist-manager.add-player",
            HostQuery::WhitelistAdd {
                name,
                uuid: u128_from_wit_uuid_v2(id),
            },
        )? {
            HostReply::Bool(added) => Ok(added),
            other => Err(unexpected_reply("whitelist-manager.add-player", other)),
        }
    }

    fn remove_player(
        &mut self,
        _self_: Resource<WhitelistManager>,
        id: Uuid,
    ) -> wasmtime::Result<bool> {
        match self.require_live(
            "whitelist-manager.remove-player",
            HostQuery::WhitelistRemove(u128_from_wit_uuid_v2(id)),
        )? {
            HostReply::Bool(removed) => Ok(removed),
            other => Err(unexpected_reply("whitelist-manager.remove-player", other)),
        }
    }

    fn list_entries(
        &mut self,
        _self_: Resource<WhitelistManager>,
    ) -> wasmtime::Result<Vec<WhitelistEntry>> {
        match self.require_live("whitelist-manager.list-entries", HostQuery::WhitelistList)? {
            HostReply::Whitelist(entries) => Ok(entries
                .into_iter()
                .map(|e| WhitelistEntry {
                    uuid: wit_uuid_from_u128_v2(e.uuid),
                    name: e.name,
                })
                .collect()),
            other => Err(unexpected_reply("whitelist-manager.list-entries", other)),
        }
    }

    fn drop(&mut self, rep: Resource<WhitelistManager>) -> wasmtime::Result<()> {
        self.whitelist_managers.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostWhitelistManagerWithStore<T> for HasSelf<PluginState> {
    async fn set_enabled(
        accessor: &Accessor<T, Self>,
        _self_: Resource<WhitelistManager>,
        enabled: bool,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            require_live_unit_v2(
                state,
                "whitelist-manager.set-enabled",
                HostQuery::WhitelistSetEnabled(enabled),
            )
        })
    }
}
