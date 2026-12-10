use std::collections::HashMap;

use calcite_nbt::Tag;
use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    advancement::AdvancementInfo,
    common::GameMode,
    datapack::DatapackManager,
    enchantments::{CustomEnchantment, EnchantmentManager},
    permission::{Permission, PermissionDefault, PermissionLevel},
    player::{BanIpOptions, BanPlayerOptions, Player, ServerLink, ServerLinkLabel},
    recipe::RecipeManager,
    server::{
        BanManager, BannedIpEntry, BannedPlayerEntry, CommandSender, Difficulty, Dimension, Host,
        HostBanManager, HostOpManager, HostServer, HostWhitelistManager, OpEntry, OpManager,
        Server, SysInfo, WhitelistEntry, WhitelistManager, add_to_linker,
    },
    text::TextComponent,
    uuid::Uuid,
    world::World,
};
use crate::plugin::bridge::{
    BanIpRequest, BanPlayerRequest, BannedIpRecord, BannedPlayerRecord, HostQuery, HostReply,
};
use crate::plugin::state::{HostAction, OpSnapshot, PlayerSnapshot, PluginState, WorldHandle};
use crate::system_info;

pub(crate) fn register_server(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    add_to_linker::<_, HasSelf<_>>(linker, |state| state)
}

pub fn wit_from_u128(id: u128) -> Uuid {
    Uuid {
        high: (id >> 64) as u64,
        low: id as u64,
    }
}

pub fn u128_from_wit(id: Uuid) -> u128 {
    (u128::from(id.high) << 64) | u128::from(id.low)
}

pub fn permission_level_from_u8(level: u8) -> PermissionLevel {
    match level {
        0 => PermissionLevel::Zero,
        1 => PermissionLevel::One,
        2 => PermissionLevel::Two,
        3 => PermissionLevel::Three,
        _ => PermissionLevel::Four,
    }
}

pub fn permission_level_to_u8(level: PermissionLevel) -> u8 {
    match level {
        PermissionLevel::Zero => 0,
        PermissionLevel::One => 1,
        PermissionLevel::Two => 2,
        PermissionLevel::Three => 3,
        PermissionLevel::Four => 4,
    }
}

pub fn game_mode_from_u8(mode: u8) -> GameMode {
    match mode {
        1 => GameMode::Creative,
        2 => GameMode::Adventure,
        3 => GameMode::Spectator,
        _ => GameMode::Survival,
    }
}

pub(crate) fn game_mode_to_u8(mode: GameMode) -> u8 {
    match mode {
        GameMode::Survival => 0,
        GameMode::Creative => 1,
        GameMode::Adventure => 2,
        GameMode::Spectator => 3,
    }
}

fn difficulty_from_u8(difficulty: u8) -> Difficulty {
    match difficulty {
        0 => Difficulty::Peaceful,
        1 => Difficulty::Easy,
        2 => Difficulty::Normal,
        _ => Difficulty::Hard,
    }
}

pub(crate) fn unsupported(method: &str) -> wasmtime::Error {
    wasmtime::format_err!("unsupported in Magma-plugins: {method}")
}

pub(crate) fn unexpected_reply(method: &str, reply: HostReply) -> wasmtime::Error {
    wasmtime::format_err!("unexpected host bridge reply for {method}: {reply:?}")
}

pub(crate) fn require_live_unit(
    state: &PluginState,
    method: &str,
    query: HostQuery,
) -> wasmtime::Result<()> {
    match state.require_live(method, query)? {
        HostReply::Unit => Ok(()),
        other => Err(unexpected_reply(method, other)),
    }
}

pub(crate) fn eval_permission(
    permissions: &HashMap<String, Permission>,
    node: &str,
    op_level: u8,
) -> bool {
    if node.is_empty() {
        return true;
    }
    match permissions.get(node) {
        Some(perm) => match perm.default {
            PermissionDefault::Allow => true,
            PermissionDefault::Deny => op_level > 0,
            PermissionDefault::Op(required) => op_level >= permission_level_to_u8(required),
        },
        None => op_level > 0,
    }
}

pub(crate) fn drain_server_links(state: &mut PluginState, links: Vec<ServerLink>) {
    for link in links {
        if let ServerLinkLabel::Custom(tc) = link.label {
            let _ = state.take_text(tc);
        }
    }
}

pub(crate) fn ban_player_by_options(
    state: &mut PluginState,
    method: &str,
    name: String,
    uuid: u128,
    options: BanPlayerOptions,
) -> wasmtime::Result<()> {
    let reason = options
        .reason
        .map(|tc| state.take_text(tc).map(|text| text.to_nbt()))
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
    require_live_unit(state, method, HostQuery::BanPlayer(Box::new(request)))
}

pub(crate) fn ban_ip_by_options(
    state: &mut PluginState,
    method: &str,
    ip: String,
    options: BanIpOptions,
) -> wasmtime::Result<()> {
    let reason = options
        .reason
        .map(|tc| state.take_text(tc).map(|text| text.to_nbt()))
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
    require_live_unit(state, method, HostQuery::BanIp(Box::new(request)))
}

fn op_entry_from_snapshot(op: OpSnapshot) -> OpEntry {
    OpEntry {
        uuid: wit_from_u128(op.uuid),
        name: op.name,
        level: permission_level_from_u8(op.level),
        bypasses_player_limit: op.bypasses_player_limit,
    }
}

fn banned_player_from_record(entry: BannedPlayerRecord) -> BannedPlayerEntry {
    BannedPlayerEntry {
        uuid: wit_from_u128(entry.uuid),
        name: entry.name,
        created: entry.created,
        source: entry.source,
        expires: entry.expires,
        reason: entry.reason,
    }
}

fn banned_ip_from_record(entry: BannedIpRecord) -> BannedIpEntry {
    BannedIpEntry {
        ip: entry.ip,
        created: entry.created,
        source: entry.source,
        expires: entry.expires,
        reason: entry.reason,
    }
}

impl PluginState {
    pub fn push_server(&mut self) -> Resource<Server> {
        Resource::new_own(self.servers.insert(()))
    }

    pub fn push_player(&mut self, player: PlayerSnapshot) -> Resource<Player> {
        Resource::new_own(self.players.insert(player))
    }

    pub fn take_player(&mut self, player: Resource<Player>) -> wasmtime::Result<PlayerSnapshot> {
        self.players
            .remove(player.rep())
            .ok_or_else(|| wasmtime::format_err!("stale player handle"))
    }

    fn push_players(&mut self, players: Vec<PlayerSnapshot>) -> Vec<Resource<Player>> {
        players.into_iter().map(|p| self.push_player(p)).collect()
    }
}

impl Host for PluginState {}

impl HostServer for PluginState {
    fn get_sys_info(&mut self, _self_: Resource<Server>) -> wasmtime::Result<SysInfo> {
        #[cfg(feature = "gui")]
        let total_memory = Some(system_info::total_kilobytes().saturating_mul(1024));
        #[cfg(not(feature = "gui"))]
        let total_memory = None;

        Ok(SysInfo {
            cpu_count: u32::try_from(system_info::cores()).ok(),
            total_memory,
            used_memory: Some(system_info::resident_kilobytes().saturating_mul(1024)),
            os_name: Some(system_info::distribution()),
            os_version: Some(system_info::kernel()),
            pumpkin_version: format!("calcite-{} (pumpkin-wit-0.1.0)", system_info::build()),
        })
    }

    fn get_difficulty(&mut self, _self_: Resource<Server>) -> wasmtime::Result<Difficulty> {
        match self.query_live(HostQuery::GetServerSummary) {
            Some(HostReply::ServerSummary(summary)) => Ok(difficulty_from_u8(summary.difficulty)),
            Some(other) => Err(unexpected_reply("server.get-difficulty", other)),
            None => Ok(difficulty_from_u8(self.snapshot.difficulty)),
        }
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
            Some(HostReply::Players(players)) => Ok(self.push_players(players)),
            Some(other) => Err(unexpected_reply("server.get-all-players", other)),
            None => {
                let players = self.snapshot.players.clone();
                Ok(self.push_players(players))
            }
        }
    }

    fn get_player_by_name(
        &mut self,
        _self_: Resource<Server>,
        name: String,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        match self.query_live(HostQuery::GetPlayerByName(name.clone())) {
            Some(HostReply::Player(found)) => Ok(found.map(|p| self.push_player(p))),
            Some(other) => Err(unexpected_reply("server.get-player-by-name", other)),
            None => {
                let found = self
                    .snapshot
                    .players
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                    .cloned();
                Ok(found.map(|p| self.push_player(p)))
            }
        }
    }

    fn get_player_by_uuid(
        &mut self,
        _self_: Resource<Server>,
        id: Uuid,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        let target = u128_from_wit(id);
        match self.query_live(HostQuery::GetPlayerByUuid(target)) {
            Some(HostReply::Player(found)) => Ok(found.map(|p| self.push_player(p))),
            Some(other) => Err(unexpected_reply("server.get-player-by-uuid", other)),
            None => {
                let found = self
                    .snapshot
                    .players
                    .iter()
                    .find(|p| p.uuid == target)
                    .cloned();
                Ok(found.map(|p| self.push_player(p)))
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
                    self.push_world(WorldHandle {
                        level_index: w.level_index,
                        name: w.name,
                    })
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
                self.push_world(WorldHandle {
                    level_index: w.level_index,
                    name: w.name,
                })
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

    fn execute_command(
        &mut self,
        _self_: Resource<Server>,
        command: String,
        sender: CommandSender,
    ) -> wasmtime::Result<()> {
        let sender_player = match sender {
            CommandSender::Console => None,
            CommandSender::Player(handle) => Some(self.take_player(handle)?.conn_id),
        };
        self.actions.push(HostAction::ExecuteCommand {
            command,
            sender_player,
        });
        Ok(())
    }

    fn create_world(
        &mut self,
        _self_: Resource<Server>,
        _name: String,
        _dimension: Dimension,
    ) -> wasmtime::Result<Resource<World>> {
        Err(unsupported("server.create-world"))
    }

    fn unload_world(
        &mut self,
        _self_: Resource<Server>,
        _name: String,
    ) -> wasmtime::Result<Result<(), String>> {
        Err(unsupported("server.unload-world"))
    }

    fn save_all(&mut self, _self_: Resource<Server>) -> wasmtime::Result<Result<(), String>> {
        match self.require_live("server.save-all", HostQuery::SaveAll)? {
            HostReply::Result(res) => Ok(res),
            other => Err(unexpected_reply("server.save-all", other)),
        }
    }

    fn get_players_in_world(
        &mut self,
        _self_: Resource<Server>,
        world_ref: Resource<World>,
    ) -> wasmtime::Result<Vec<Resource<Player>>> {
        let world = self.take_world(world_ref)?;
        match self.require_live(
            "server.get-players-in-world",
            HostQuery::GetPlayersInWorld(world.level_index),
        )? {
            HostReply::Players(players) => Ok(self.push_players(players)),
            other => Err(unexpected_reply("server.get-players-in-world", other)),
        }
    }

    fn get_player_count_in_world(
        &mut self,
        _self_: Resource<Server>,
        world_ref: Resource<World>,
    ) -> wasmtime::Result<u32> {
        let world = self.take_world(world_ref)?;
        match self.require_live(
            "server.get-player-count-in-world",
            HostQuery::GetPlayerCountInWorld(world.level_index),
        )? {
            HostReply::U32(count) => Ok(count),
            other => Err(unexpected_reply("server.get-player-count-in-world", other)),
        }
    }

    fn broadcast(&mut self, _self_: Resource<Server>, message: String) -> wasmtime::Result<()> {
        let tag = Tag::String(message);
        match self.query_live(HostQuery::BroadcastSystemMessage(tag.clone())) {
            Some(HostReply::Unit) => Ok(()),
            Some(other) => Err(unexpected_reply("server.broadcast", other)),
            None => {
                self.actions.push(HostAction::Broadcast(tag));
                Ok(())
            }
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
        let header = self.take_text(header)?.to_nbt();
        let footer = self.take_text(footer)?.to_nbt();
        require_live_unit(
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
        Ok(game_mode_from_u8(self.snapshot.default_gamemode))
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
        Ok(self.push_ban_manager())
    }

    fn get_whitelist_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<WhitelistManager>> {
        Ok(self.push_whitelist_manager())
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

    fn get_enchantment(
        &mut self,
        _self_: Resource<Server>,
        _id: String,
    ) -> wasmtime::Result<Option<CustomEnchantment>> {
        Err(unsupported("server.get-enchantment"))
    }

    fn get_all_enchantment_ids(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Vec<String>> {
        Err(unsupported("server.get-all-enchantment-ids"))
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
        drain_server_links(self, links);
        Err(unsupported("server.set-server-links"))
    }

    fn drop(&mut self, rep: Resource<Server>) -> wasmtime::Result<()> {
        self.servers.remove(rep.rep());
        Ok(())
    }
}

impl HostOpManager for PluginState {
    fn is_op(&mut self, _self_: Resource<OpManager>, id: Uuid) -> wasmtime::Result<bool> {
        let target = u128_from_wit(id);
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
        let target = u128_from_wit(id);
        match self.query_live(HostQuery::GetOp(target)) {
            Some(HostReply::Op(entry)) => Ok(entry.map(op_entry_from_snapshot)),
            Some(other) => Err(unexpected_reply("op-manager.get-op", other)),
            None => Ok(self
                .snapshot
                .ops
                .iter()
                .find(|op| op.uuid == target)
                .cloned()
                .map(op_entry_from_snapshot)),
        }
    }

    fn get_permission_level(
        &mut self,
        _self_: Resource<OpManager>,
        id: Uuid,
    ) -> wasmtime::Result<PermissionLevel> {
        let target = u128_from_wit(id);
        match self.query_live(HostQuery::GetPermissionLevel(target)) {
            Some(HostReply::U8(level)) => Ok(permission_level_from_u8(level)),
            Some(other) => Err(unexpected_reply("op-manager.get-permission-level", other)),
            None => {
                let level = self
                    .snapshot
                    .ops
                    .iter()
                    .find(|op| op.uuid == target)
                    .map_or(0, |op| op.level);
                Ok(permission_level_from_u8(level))
            }
        }
    }

    fn op_player(
        &mut self,
        _self_: Resource<OpManager>,
        name: String,
        id: Uuid,
        level: PermissionLevel,
        bypasses_player_limit: bool,
    ) -> wasmtime::Result<()> {
        require_live_unit(
            self,
            "op-manager.op-player",
            HostQuery::OpPlayer {
                name,
                uuid: u128_from_wit(id),
                level: permission_level_to_u8(level),
                bypasses_player_limit,
            },
        )
    }

    fn deop_player(&mut self, _self_: Resource<OpManager>, id: Uuid) -> wasmtime::Result<bool> {
        match self.require_live(
            "op-manager.deop-player",
            HostQuery::DeopPlayer(u128_from_wit(id)),
        )? {
            HostReply::Bool(removed) => Ok(removed),
            other => Err(unexpected_reply("op-manager.deop-player", other)),
        }
    }

    fn list_ops(&mut self, _self_: Resource<OpManager>) -> wasmtime::Result<Vec<OpEntry>> {
        match self.query_live(HostQuery::ListOps) {
            Some(HostReply::Ops(ops)) => Ok(ops.into_iter().map(op_entry_from_snapshot).collect()),
            Some(other) => Err(unexpected_reply("op-manager.list-ops", other)),
            None => Ok(self
                .snapshot
                .ops
                .iter()
                .cloned()
                .map(op_entry_from_snapshot)
                .collect()),
        }
    }

    fn drop(&mut self, rep: Resource<OpManager>) -> wasmtime::Result<()> {
        self.op_managers.remove(rep.rep());
        Ok(())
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
            HostQuery::IsPlayerBanned(u128_from_wit(id)),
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
            HostQuery::GetPlayerBan(u128_from_wit(id)),
        )? {
            HostReply::PlayerBan(entry) => Ok(entry.map(|r| banned_player_from_record(*r))),
            other => Err(unexpected_reply("ban-manager.get-player-ban", other)),
        }
    }

    fn ban_player(
        &mut self,
        _self_: Resource<BanManager>,
        name: String,
        id: Uuid,
        options: BanPlayerOptions,
    ) -> wasmtime::Result<()> {
        ban_player_by_options(
            self,
            "ban-manager.ban-player",
            name,
            u128_from_wit(id),
            options,
        )
    }

    fn unban_player(&mut self, _self_: Resource<BanManager>, id: Uuid) -> wasmtime::Result<bool> {
        match self.require_live(
            "ban-manager.unban-player",
            HostQuery::UnbanPlayer(u128_from_wit(id)),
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
            HostReply::PlayerBans(entries) => {
                Ok(entries.into_iter().map(banned_player_from_record).collect())
            }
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
            HostReply::IpBan(entry) => Ok(entry.map(|r| banned_ip_from_record(*r))),
            other => Err(unexpected_reply("ban-manager.get-ip-ban", other)),
        }
    }

    fn ban_ip(
        &mut self,
        _self_: Resource<BanManager>,
        ip: String,
        options: BanIpOptions,
    ) -> wasmtime::Result<()> {
        ban_ip_by_options(self, "ban-manager.ban-ip", ip, options)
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
                Ok(entries.into_iter().map(banned_ip_from_record).collect())
            }
            other => Err(unexpected_reply("ban-manager.list-ip-bans", other)),
        }
    }

    fn drop(&mut self, rep: Resource<BanManager>) -> wasmtime::Result<()> {
        self.ban_managers.remove(rep.rep());
        Ok(())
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

    fn set_enabled(
        &mut self,
        _self_: Resource<WhitelistManager>,
        enabled: bool,
    ) -> wasmtime::Result<()> {
        require_live_unit(
            self,
            "whitelist-manager.set-enabled",
            HostQuery::WhitelistSetEnabled(enabled),
        )
    }

    fn is_whitelisted(
        &mut self,
        _self_: Resource<WhitelistManager>,
        id: Uuid,
    ) -> wasmtime::Result<bool> {
        match self.require_live(
            "whitelist-manager.is-whitelisted",
            HostQuery::IsWhitelisted(u128_from_wit(id)),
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
                uuid: u128_from_wit(id),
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
            HostQuery::WhitelistRemove(u128_from_wit(id)),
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
                    uuid: wit_from_u128(e.uuid),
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
