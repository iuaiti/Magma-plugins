use calcite_java::uuid::{uuid_from_string, uuid_to_string};
use calcite_nbt::Tag;
use calcite_protocol::plain_text;
use wasmtime::StoreContextMut;
use wasmtime::component::{Resource, ResourceType};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    advancement::AdvancementInfo,
    common::GameMode,
    datapack::DatapackManager,
    enchantments::{CustomEnchantment, EnchantmentManager},
    permission::PermissionLevel,
    player::{BanIpOptions, BanPlayerOptions, BedrockPlayer, JavaPlayer, Player, ServerLink},
    recipe::RecipeManager,
    server::{
        BanManager, BannedIpEntry, BannedPlayerEntry, CommandSender, Difficulty, Dimension, Host,
        HostBanManager, HostOpManager, HostServer, HostWhitelistManager, OpEntry, OpManager,
        Server, SysInfo, WhitelistEntry, WhitelistManager,
    },
    text::TextComponent,
    uuid::Uuid,
    world::World,
};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{HostAction, PlayerSnapshot, PluginState};
use crate::system_info;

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

fn unsupported(method: &str) -> wasmtime::Error {
    wasmtime::format_err!("unsupported in Magma-plugins (Phase 3): {method}")
}

impl PluginState {
    pub fn push_server(&mut self) -> Resource<Server> {
        Resource::new_own(self.servers.insert(()))
    }

    pub fn push_player(&mut self, player: PlayerSnapshot) -> Resource<Player> {
        Resource::new_own(self.players.insert(player))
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
        Ok(match self.snapshot.difficulty {
            0 => Difficulty::Peaceful,
            1 => Difficulty::Easy,
            2 => Difficulty::Normal,
            _ => Difficulty::Hard,
        })
    }

    fn get_player_count(&mut self, _self_: Resource<Server>) -> wasmtime::Result<u32> {
        Ok(u32::try_from(self.snapshot.players.len()).unwrap_or(u32::MAX))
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
        let players = self.snapshot.players.clone();
        Ok(players.into_iter().map(|p| self.push_player(p)).collect())
    }

    fn get_player_by_name(
        &mut self,
        _self_: Resource<Server>,
        name: String,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        let found = self
            .snapshot
            .players
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&name))
            .cloned();
        Ok(found.map(|p| self.push_player(p)))
    }

    fn get_player_by_uuid(
        &mut self,
        _self_: Resource<Server>,
        id: Uuid,
    ) -> wasmtime::Result<Option<Resource<Player>>> {
        let target = u128_from_wit(id);
        let found = self
            .snapshot
            .players
            .iter()
            .find(|p| p.uuid == target)
            .cloned();
        Ok(found.map(|p| self.push_player(p)))
    }

    fn get_all_worlds(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Vec<Resource<World>>> {
        Err(unsupported("server.get-all-worlds"))
    }

    fn get_world_by_name(
        &mut self,
        _self_: Resource<Server>,
        _name: String,
    ) -> wasmtime::Result<Option<Resource<World>>> {
        Err(unsupported("server.get-world-by-name"))
    }

    fn has_world(&mut self, _self_: Resource<Server>, _name: String) -> wasmtime::Result<bool> {
        Err(unsupported("server.has-world"))
    }

    fn execute_command(
        &mut self,
        _self_: Resource<Server>,
        command: String,
        sender: CommandSender,
    ) -> wasmtime::Result<()> {
        let sender_player = match sender {
            CommandSender::Console => None,
            CommandSender::Player(handle) => {
                let player = self
                    .players
                    .remove(handle.rep())
                    .ok_or_else(|| wasmtime::format_err!("stale player handle"))?;
                Some(player.conn_id)
            }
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
        Err(unsupported("server.save-all"))
    }

    fn get_players_in_world(
        &mut self,
        _self_: Resource<Server>,
        _world_ref: Resource<World>,
    ) -> wasmtime::Result<Vec<Resource<Player>>> {
        Err(unsupported("server.get-players-in-world"))
    }

    fn get_player_count_in_world(
        &mut self,
        _self_: Resource<Server>,
        _world_ref: Resource<World>,
    ) -> wasmtime::Result<u32> {
        Err(unsupported("server.get-player-count-in-world"))
    }

    fn broadcast(&mut self, _self_: Resource<Server>, message: String) -> wasmtime::Result<()> {
        self.actions
            .push(HostAction::Broadcast(Tag::String(message)));
        Ok(())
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
        self.texts.remove(header.rep());
        self.texts.remove(footer.rep());
        Err(unsupported("server.broadcast-tab-list-header-footer"))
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
        Ok(self.snapshot.whitelist)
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
        Err(unsupported("server.get-ban-manager"))
    }

    fn get_whitelist_manager(
        &mut self,
        _self_: Resource<Server>,
    ) -> wasmtime::Result<Resource<WhitelistManager>> {
        Err(unsupported("server.get-whitelist-manager"))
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
        _links: Vec<ServerLink>,
    ) -> wasmtime::Result<()> {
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
        Ok(self.snapshot.ops.iter().any(|op| op.uuid == target))
    }

    fn get_op(
        &mut self,
        _self_: Resource<OpManager>,
        id: Uuid,
    ) -> wasmtime::Result<Option<OpEntry>> {
        let target = u128_from_wit(id);
        Ok(self
            .snapshot
            .ops
            .iter()
            .find(|op| op.uuid == target)
            .map(|op| OpEntry {
                uuid: wit_from_u128(op.uuid),
                name: op.name.clone(),
                level: permission_level_from_u8(op.level),
                bypasses_player_limit: op.bypasses_player_limit,
            }))
    }

    fn get_permission_level(
        &mut self,
        _self_: Resource<OpManager>,
        id: Uuid,
    ) -> wasmtime::Result<PermissionLevel> {
        let target = u128_from_wit(id);
        let level = self
            .snapshot
            .ops
            .iter()
            .find(|op| op.uuid == target)
            .map_or(0, |op| op.level);
        Ok(permission_level_from_u8(level))
    }

    fn op_player(
        &mut self,
        _self_: Resource<OpManager>,
        _name: String,
        _id: Uuid,
        _level: PermissionLevel,
        _bypasses_player_limit: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("op-manager.op-player"))
    }

    fn deop_player(&mut self, _self_: Resource<OpManager>, _id: Uuid) -> wasmtime::Result<bool> {
        Err(unsupported("op-manager.deop-player"))
    }

    fn list_ops(&mut self, _self_: Resource<OpManager>) -> wasmtime::Result<Vec<OpEntry>> {
        Ok(self
            .snapshot
            .ops
            .iter()
            .map(|op| OpEntry {
                uuid: wit_from_u128(op.uuid),
                name: op.name.clone(),
                level: permission_level_from_u8(op.level),
                bypasses_player_limit: op.bypasses_player_limit,
            })
            .collect())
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
        _id: Uuid,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("ban-manager.is-player-banned"))
    }

    fn get_player_ban(
        &mut self,
        _self_: Resource<BanManager>,
        _id: Uuid,
    ) -> wasmtime::Result<Option<BannedPlayerEntry>> {
        Err(unsupported("ban-manager.get-player-ban"))
    }

    fn ban_player(
        &mut self,
        _self_: Resource<BanManager>,
        _name: String,
        _id: Uuid,
        _options: BanPlayerOptions,
    ) -> wasmtime::Result<()> {
        Err(unsupported("ban-manager.ban-player"))
    }

    fn unban_player(&mut self, _self_: Resource<BanManager>, _id: Uuid) -> wasmtime::Result<bool> {
        Err(unsupported("ban-manager.unban-player"))
    }

    fn list_player_bans(
        &mut self,
        _self_: Resource<BanManager>,
    ) -> wasmtime::Result<Vec<BannedPlayerEntry>> {
        Err(unsupported("ban-manager.list-player-bans"))
    }

    fn is_ip_banned(
        &mut self,
        _self_: Resource<BanManager>,
        _ip: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("ban-manager.is-ip-banned"))
    }

    fn get_ip_ban(
        &mut self,
        _self_: Resource<BanManager>,
        _ip: String,
    ) -> wasmtime::Result<Option<BannedIpEntry>> {
        Err(unsupported("ban-manager.get-ip-ban"))
    }

    fn ban_ip(
        &mut self,
        _self_: Resource<BanManager>,
        _ip: String,
        _options: BanIpOptions,
    ) -> wasmtime::Result<()> {
        Err(unsupported("ban-manager.ban-ip"))
    }

    fn unban_ip(&mut self, _self_: Resource<BanManager>, _ip: String) -> wasmtime::Result<bool> {
        Err(unsupported("ban-manager.unban-ip"))
    }

    fn list_ip_bans(
        &mut self,
        _self_: Resource<BanManager>,
    ) -> wasmtime::Result<Vec<BannedIpEntry>> {
        Err(unsupported("ban-manager.list-ip-bans"))
    }

    fn drop(&mut self, _rep: Resource<BanManager>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl HostWhitelistManager for PluginState {
    fn is_enabled(&mut self, _self_: Resource<WhitelistManager>) -> wasmtime::Result<bool> {
        Err(unsupported("whitelist-manager.is-enabled"))
    }

    fn set_enabled(
        &mut self,
        _self_: Resource<WhitelistManager>,
        _enabled: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("whitelist-manager.set-enabled"))
    }

    fn is_whitelisted(
        &mut self,
        _self_: Resource<WhitelistManager>,
        _id: Uuid,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("whitelist-manager.is-whitelisted"))
    }

    fn add_player(
        &mut self,
        _self_: Resource<WhitelistManager>,
        _name: String,
        _id: Uuid,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("whitelist-manager.add-player"))
    }

    fn remove_player(
        &mut self,
        _self_: Resource<WhitelistManager>,
        _id: Uuid,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("whitelist-manager.remove-player"))
    }

    fn list_entries(
        &mut self,
        _self_: Resource<WhitelistManager>,
    ) -> wasmtime::Result<Vec<WhitelistEntry>> {
        Err(unsupported("whitelist-manager.list-entries"))
    }

    fn drop(&mut self, _rep: Resource<WhitelistManager>) -> wasmtime::Result<()> {
        Ok(())
    }
}

/// Registers the read-only subset of `pumpkin:plugin/player@0.1.0` (`player`
/// identity, display name, permission level, and `send-system-message`) while
/// leaving all mutation methods undefined so `define_unknown_imports_as_traps`
/// traps them.
pub fn register_readonly_player(
    linker: &mut wasmtime::component::Linker<PluginState>,
) -> wasmtime::Result<()> {
    let mut inst = linker.instance("pumpkin:plugin/player@0.1.0")?;
    inst.resource(
        "player",
        ResourceType::host::<Player>(),
        |mut store: StoreContextMut<'_, PluginState>, rep: u32| {
            store.data_mut().players.remove(rep);
            Ok(())
        },
    )?;
    inst.resource("java-player", ResourceType::host::<JavaPlayer>(), |_, _| {
        Ok(())
    })?;
    inst.resource(
        "bedrock-player",
        ResourceType::host::<BedrockPlayer>(),
        |_, _| Ok(()),
    )?;
    inst.func_wrap(
        "[method]player.get-id",
        |store: StoreContextMut<'_, PluginState>, (player,): (Resource<Player>,)| {
            let snap = store
                .data()
                .players
                .get(player.rep())
                .ok_or_else(|| wasmtime::format_err!("stale player handle"))?;
            Ok((wit_from_u128(snap.uuid),))
        },
    )?;
    inst.func_wrap(
        "[method]player.get-name",
        |store: StoreContextMut<'_, PluginState>, (player,): (Resource<Player>,)| {
            let snap = store
                .data()
                .players
                .get(player.rep())
                .ok_or_else(|| wasmtime::format_err!("stale player handle"))?;
            Ok((snap.name.clone(),))
        },
    )?;
    inst.func_wrap(
        "[method]player.get-permission-level",
        |store: StoreContextMut<'_, PluginState>, (player,): (Resource<Player>,)| {
            let snap = store
                .data()
                .players
                .get(player.rep())
                .ok_or_else(|| wasmtime::format_err!("stale player handle"))?;
            Ok((permission_level_from_u8(snap.op_level),))
        },
    )?;
    inst.func_wrap(
        "[method]player.get-display-name",
        |mut store: StoreContextMut<'_, PluginState>, (player,): (Resource<Player>,)| {
            let snap = store
                .data()
                .players
                .get(player.rep())
                .cloned()
                .ok_or_else(|| wasmtime::format_err!("stale player handle"))?;
            let text = PluginText::plain(plain_text(&snap.display_name));
            Ok((store.data_mut().push_text(text),))
        },
    )?;
    inst.func_wrap(
        "[method]player.send-system-message",
        |mut store: StoreContextMut<'_, PluginState>,
         (player, text, overlay): (Resource<Player>, Resource<TextComponent>, bool)| {
            let conn_id = store
                .data()
                .players
                .get(player.rep())
                .ok_or_else(|| wasmtime::format_err!("stale player handle"))?
                .conn_id;
            let message = store.data_mut().take_text(text)?.to_nbt();
            store.data_mut().actions.push(HostAction::SendToPlayer {
                conn_id,
                message,
                overlay,
            });
            Ok(())
        },
    )?;
    Ok(())
}

#[allow(dead_code)]
pub fn parse_uuid_str(text: &str) -> Option<u128> {
    uuid_from_string(text)
}

#[allow(dead_code)]
pub fn format_uuid(uuid: u128) -> String {
    uuid_to_string(uuid)
}
