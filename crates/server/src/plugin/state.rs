use std::collections::HashMap;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use calcite_items::ItemStack;
use calcite_nbt::{Compound, Tag};
use wasmtime::component::{Resource, ResourceTable};
use wasmtime_wasi::sockets::SocketAddrUse;
use wasmtime_wasi::{FsPerms, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::{
    RequestOptions, WasiBody, WasiHttpCtx, WasiHttpCtxView, WasiHttpHooks, WasiHttpView,
};

use crate::game::commands::arguments::Parser;
use crate::messages::ConnectionId;
use crate::plugin::IpcRouter;
use crate::plugin::bindings::generated::pumpkin::plugin::{
    boss_bar::BossBar,
    event::{EventPriority, EventType},
    gui::Gui,
    inventory::{Inventory, PlayerInventory},
    item_stack::ItemStack as WitItemStack,
    permission::Permission,
    player::{JavaPlayer, Player},
    scoreboard::{BedrockScoreboard, Scoreboard},
    server::{BanManager, WhitelistManager},
    world::{Entity, LivingEntity, Mob, World, WorldBorder},
};
use crate::plugin::bridge::{HostBridge, HostQuery, HostReply};
use crate::plugin::dynamic_event::PluginEvent;
use crate::plugin::host_text::PluginText;

#[derive(Debug)]
pub struct Slab<T> {
    entries: Vec<Option<T>>,
    free: Vec<u32>,
}

impl<T> Default for Slab<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            free: Vec::new(),
        }
    }
}

impl<T> Slab<T> {
    pub fn insert(&mut self, value: T) -> u32 {
        if let Some(index) = self.free.pop() {
            self.entries[index as usize] = Some(value);
            return index;
        }
        let index = u32::try_from(self.entries.len()).expect("slab capacity overflow");
        self.entries.push(Some(value));
        index
    }

    pub fn get(&self, index: u32) -> Option<&T> {
        self.entries.get(index as usize).and_then(Option::as_ref)
    }

    pub fn get_mut(&mut self, index: u32) -> Option<&mut T> {
        self.entries
            .get_mut(index as usize)
            .and_then(Option::as_mut)
    }

    pub fn remove(&mut self, index: u32) -> Option<T> {
        let slot = self.entries.get_mut(index as usize)?;
        let value = slot.take()?;
        self.free.push(index);
        Some(value)
    }
}

#[derive(Debug, Clone)]
pub struct PlayerSnapshot {
    pub conn_id: ConnectionId,
    pub uuid: u128,
    pub name: String,
    pub op_level: u8,
    pub display_name: Tag,
}

#[derive(Debug, Clone)]
pub struct OpSnapshot {
    pub uuid: u128,
    pub name: String,
    pub level: u8,
    pub bypasses_player_limit: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ServerSnapshot {
    pub players: Vec<PlayerSnapshot>,
    pub ops: Vec<OpSnapshot>,
    pub mspt: f64,
    pub tps: f64,
    pub difficulty: u8,
    pub max_players: u32,
    pub hardcore: bool,
    pub online_mode: bool,
    pub motd: String,
    pub whitelist: bool,
    pub view_distance: u8,
    pub simulation_distance: u8,
    pub default_gamemode: u8,
    pub allow_nether: bool,
    pub allow_end: bool,
    pub port: u16,
    pub java_ip: String,
}

#[derive(Debug, Clone)]
pub struct V2EventSlot {
    pub event: PluginEvent,
    pub mutable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SenderOrigin {
    Console,
    Rcon,
    Player(ConnectionId),
    CommandBlock,
    Other,
}

#[derive(Debug, Clone)]
pub struct SenderSnapshot {
    pub origin: SenderOrigin,
    pub name: String,
    pub player: Option<PlayerSnapshot>,
    pub permission_level: u8,
    pub position: Option<(f64, f64, f64)>,
    pub should_receive_feedback: bool,
    pub should_broadcast_console_to_ops: bool,
    pub should_track_output: bool,
}

#[derive(Debug, Clone)]
pub enum PluginCommandNodeKind {
    Literal(String),
    Argument { name: String, parser: Parser },
}

#[derive(Debug, Clone)]
pub struct PluginCommandNodeSpec {
    pub kind: PluginCommandNodeKind,
    pub children: Vec<PluginCommandNodeSpec>,
    pub execute_handler_id: Option<u32>,
    pub suggest_handler_id: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct PluginCommandSpec {
    pub names: Vec<String>,
    pub children: Vec<PluginCommandNodeSpec>,
    pub execute_handler_id: Option<u32>,
}

#[derive(Debug, Clone)]
pub enum PluginCommandArgValue {
    String(String),
    Message(String),
    Bool(bool),
    Int32(i32),
    Int64(i64),
    Float32(f32),
    Float64(f64),
    Players(Vec<PlayerSnapshot>),
    BlockPos { x: i32, y: i32, z: i32 },
    Pos3d(f64, f64, f64),
    Pos2d(f64, f64),
    GameMode(u8),
    Identifier(String),
    Text(Box<PluginText>),
}

#[derive(Debug, Clone)]
pub struct WorldHandle {
    pub level_index: usize,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct ChunkHandle {
    pub level_index: usize,
    pub x: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoreboardTarget {
    World(usize),
    Player(ConnectionId),
}

#[derive(Debug, Clone)]
pub struct BossBarHandle {
    pub id: u128,
}

#[derive(Debug, Clone)]
pub enum EntityHandle {
    Player(PlayerSnapshot),
    World {
        level_index: usize,
        entity_id: i32,
        uuid: u128,
        entity_type: String,
        is_living: bool,
        is_mob: bool,
    },
}

impl EntityHandle {
    pub fn uuid(&self) -> u128 {
        match self {
            Self::Player(player) => player.uuid,
            Self::World { uuid, .. } => *uuid,
        }
    }

    pub fn entity_type(&self) -> &str {
        match self {
            Self::Player(_) => "minecraft:player",
            Self::World { entity_type, .. } => entity_type.as_str(),
        }
    }

    pub fn is_living(&self) -> bool {
        match self {
            Self::Player(_) => true,
            Self::World { is_living, .. } => *is_living,
        }
    }

    pub fn is_mob(&self) -> bool {
        match self {
            Self::Player(_) => false,
            Self::World { is_mob, .. } => *is_mob,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BlockEntityHandle {
    pub level_index: usize,
    pub pos: [i32; 3],
    pub kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryTarget {
    PlayerMain(ConnectionId),
    PlayerEnder(ConnectionId),
    Gui(u64),
    BlockEntity { level_index: usize, pos: [i32; 3] },
}

#[derive(Debug, Clone)]
pub enum StoredNbtTag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(Vec<u32>),
    Compound(Vec<(String, u32)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

#[derive(Debug, Clone)]
pub struct StoredNbtTree {
    pub root: u32,
    pub tags: Vec<StoredNbtTag>,
}

const MAX_NBT_DEPTH: usize = 512;

fn decode_stored_tag(tags: &[StoredNbtTag], idx: u32, depth: usize) -> wasmtime::Result<Tag> {
    if depth >= MAX_NBT_DEPTH {
        return Err(wasmtime::format_err!(
            "nbt-tree exceeds maximum nesting depth"
        ));
    }
    let tag = tags
        .get(idx as usize)
        .ok_or_else(|| wasmtime::format_err!("invalid nbt-tree node index {idx}"))?;
    Ok(match tag {
        StoredNbtTag::Byte(v) => Tag::Byte(*v),
        StoredNbtTag::Short(v) => Tag::Short(*v),
        StoredNbtTag::Int(v) => Tag::Int(*v),
        StoredNbtTag::Long(v) => Tag::Long(*v),
        StoredNbtTag::Float(v) => Tag::Float(*v),
        StoredNbtTag::Double(v) => Tag::Double(*v),
        StoredNbtTag::ByteArray(v) => Tag::ByteArray(v.clone()),
        StoredNbtTag::String(v) => Tag::String(v.clone()),
        StoredNbtTag::List(indices) => {
            let mut items = Vec::with_capacity(indices.len());
            for &child in indices {
                items.push(decode_stored_tag(tags, child, depth + 1)?);
            }
            Tag::List(items)
        }
        StoredNbtTag::Compound(entries) => {
            let mut map = Compound::new();
            for (k, child) in entries {
                map.insert(k.clone(), decode_stored_tag(tags, *child, depth + 1)?);
            }
            Tag::Compound(map)
        }
        StoredNbtTag::IntArray(v) => Tag::IntArray(v.clone()),
        StoredNbtTag::LongArray(v) => Tag::LongArray(v.clone()),
    })
}

pub(crate) fn tag_from_stored_nbt(tree: &StoredNbtTree) -> wasmtime::Result<Tag> {
    decode_stored_tag(&tree.tags, tree.root, 0)
}

fn push_nbt_node(tags: &mut Vec<StoredNbtTag>, tag: &Tag) -> u32 {
    let node = match tag {
        Tag::Byte(v) => StoredNbtTag::Byte(*v),
        Tag::Short(v) => StoredNbtTag::Short(*v),
        Tag::Int(v) => StoredNbtTag::Int(*v),
        Tag::Long(v) => StoredNbtTag::Long(*v),
        Tag::Float(v) => StoredNbtTag::Float(*v),
        Tag::Double(v) => StoredNbtTag::Double(*v),
        Tag::ByteArray(v) => StoredNbtTag::ByteArray(v.clone()),
        Tag::String(v) => StoredNbtTag::String(v.clone()),
        Tag::List(items) => {
            let children = items
                .iter()
                .map(|child| push_nbt_node(tags, child))
                .collect();
            StoredNbtTag::List(children)
        }
        Tag::Compound(compound) => {
            let entries = compound
                .iter_java_order()
                .map(|(k, child)| (k.to_owned(), push_nbt_node(tags, child)))
                .collect();
            StoredNbtTag::Compound(entries)
        }
        Tag::IntArray(v) => StoredNbtTag::IntArray(v.clone()),
        Tag::LongArray(v) => StoredNbtTag::LongArray(v.clone()),
    };
    let idx = u32::try_from(tags.len()).expect("nbt tree node overflow");
    tags.push(node);
    idx
}

pub(crate) fn stored_nbt_from_tag(tag: &Tag) -> StoredNbtTree {
    let mut tags = Vec::new();
    let root = push_nbt_node(&mut tags, tag);
    StoredNbtTree { root, tags }
}

#[derive(Debug, Clone)]
pub enum HostAction {
    Broadcast(Tag),
    SendToSender {
        origin: SenderOrigin,
        message: Tag,
        is_error: bool,
    },
    SendToPlayer {
        conn_id: ConnectionId,
        message: Tag,
        overlay: bool,
    },
    ExecuteCommand {
        command: String,
        sender_player: Option<ConnectionId>,
    },
    RegisterEvent {
        handler_id: u32,
        event_type: EventType,
        priority: EventPriority,
        blocking: bool,
    },
    RegisterCommand {
        spec: PluginCommandSpec,
        permission: String,
    },
    ScheduleTask {
        task_id: u32,
        handler_id: u32,
        delay_ticks: u64,
        period_ticks: Option<u64>,
    },
    CancelTask(u32),
}

pub const COMPAT_DIR_NAME: &str = ".compat";
pub const GUEST_DATA_FOLDER: &str = "data";

#[derive(Default)]
pub struct PluginHttpHooks {
    pub allow_outbound: bool,
}

impl WasiHttpHooks for PluginHttpHooks {
    fn send_request(
        &mut self,
        request: http::Request<WasiBody>,
        options: Option<RequestOptions>,
        fut: Box<dyn Future<Output = Result<(), wasmtime_wasi_http::Error>> + Send>,
    ) -> Box<
        dyn Future<
                Output = Result<
                    (
                        http::Response<WasiBody>,
                        Box<dyn Future<Output = Result<(), wasmtime_wasi_http::Error>> + Send>,
                    ),
                    wasmtime_wasi_http::Error,
                >,
            > + Send,
    > {
        if !self.allow_outbound {
            return Box::new(async { Err(wasmtime_wasi_http::Error::HttpRequestDenied) });
        }
        wasmtime_wasi_http::default_hooks().send_request(request, options, fut)
    }
}

fn build_wasi_ctx(
    host_data_dir: Option<&Path>,
    compat_dir: Option<&Path>,
    permissions: &[String],
) -> wasmtime::Result<WasiCtx> {
    let mut wasi = WasiCtxBuilder::new();
    wasi.inherit_stdout();
    wasi.inherit_stderr();
    if let Some(dir) = host_data_dir {
        fs::create_dir_all(dir)?;
        wasi.preopened_dir(dir, GUEST_DATA_FOLDER, FsPerms::ReadWrite)?;
    }
    if let Some(compat) = compat_dir
        && compat.is_dir()
    {
        wasi.preopened_dir(compat, ".", FsPerms::ReadOnly)?;
    }

    let has = |p: &str| permissions.iter().any(|perm| perm == p);
    let outbound = has("network.outbound");
    let loopback_only = has("network.loopback") && !outbound;

    let tcp_all = outbound || has("network.tcp");
    let tcp_connect = tcp_all || has("network.tcp.connect");
    let tcp_bind = tcp_all || has("network.tcp.bind");
    let allow_tcp = tcp_connect || tcp_bind;

    let allow_dns = has("network.dns") || outbound || tcp_connect;
    wasi.allow_ip_name_lookup(allow_dns);

    let udp_all = outbound || has("network.udp");
    let udp_recv = udp_all || has("network.udp.connect");
    let udp_send = udp_recv || has("network.udp.outgoingdatagram");
    let udp_bind = udp_all || has("network.udp.bind");
    let allow_udp = udp_send || udp_recv || udp_bind;

    wasi.allow_tcp(allow_tcp);
    wasi.allow_udp(allow_udp);

    if allow_tcp || allow_udp {
        wasi.socket_addr_check(
            move |addr, reason| -> Pin<Box<dyn Future<Output = bool> + Send + Sync>> {
                let loopback_ok = !loopback_only || addr.ip().is_loopback();
                let op_ok = match reason {
                    SocketAddrUse::TcpConnect => tcp_connect,
                    SocketAddrUse::TcpBind
                    | SocketAddrUse::TcpListen
                    | SocketAddrUse::TcpAccept => tcp_bind,
                    SocketAddrUse::UdpBind => udp_bind,
                    SocketAddrUse::UdpSend => udp_send,
                    SocketAddrUse::UdpReceive => udp_recv,
                };
                Box::pin(async move { loopback_ok && op_ok })
            },
        );
    }

    if has("sys.env") {
        wasi.inherit_env();
    } else {
        for (k, v) in std::env::vars() {
            if has(&format!("sys.env.{k}")) {
                wasi.env(k, v);
            }
        }
    }

    Ok(wasi.build())
}

pub struct PluginState {
    pub plugin_name: String,
    pub compat_dir: Option<PathBuf>,
    pub wasi_ctx: WasiCtx,
    pub wasi_http_ctx: WasiHttpCtx,
    pub wasi_http_hooks: PluginHttpHooks,
    pub resource_table: ResourceTable,
    pub snapshot: ServerSnapshot,
    pub actions: Vec<HostAction>,
    pub captured_logs: Option<Vec<(String, String)>>,
    pub next_task_id: u32,
    pub permissions: HashMap<String, Permission>,
    pub ipc_router: IpcRouter,
    pub bridge: Option<HostBridge>,
    pub contexts: Slab<()>,
    pub servers: Slab<()>,
    pub op_managers: Slab<()>,
    pub ban_managers: Slab<()>,
    pub whitelist_managers: Slab<()>,
    pub texts: Slab<PluginText>,
    pub commands: Slab<PluginCommandSpec>,
    pub command_nodes: Slab<PluginCommandNodeSpec>,
    pub senders: Slab<SenderSnapshot>,
    pub consumed_args: Slab<HashMap<String, PluginCommandArgValue>>,
    pub players: Slab<PlayerSnapshot>,
    pub java_players: Slab<PlayerSnapshot>,
    pub entities: Slab<EntityHandle>,
    pub living_entities: Slab<EntityHandle>,
    pub mobs: Slab<EntityHandle>,
    pub block_entities: Slab<BlockEntityHandle>,
    pub display_entities: Slab<EntityHandle>,
    pub worlds: Slab<WorldHandle>,
    pub world_borders: Slab<usize>,
    pub chunks: Slab<ChunkHandle>,
    pub scoreboards: Slab<ScoreboardTarget>,
    pub bedrock_scoreboards: Slab<()>,
    pub boss_bars: Slab<BossBarHandle>,
    pub item_stacks: Slab<ItemStack>,
    pub inventories: Slab<InventoryTarget>,
    pub player_inventories: Slab<ConnectionId>,
    pub guis: Slab<u64>,
    pub v2_events: Slab<V2EventSlot>,
    pub registered_java_versions: Vec<String>,
    pub registered_bedrock_versions: Vec<u32>,
    pub requested_permissions: Vec<String>,
}

impl PluginState {
    #[cfg(test)]
    pub fn new(
        plugin_name: String,
        host_data_dir: Option<&Path>,
        snapshot: ServerSnapshot,
        capture_logs: bool,
        ipc_router: IpcRouter,
        bridge: Option<HostBridge>,
    ) -> wasmtime::Result<Self> {
        Self::new_with_compat(
            plugin_name,
            host_data_dir,
            None,
            snapshot,
            capture_logs,
            ipc_router,
            bridge,
        )
    }

    pub fn new_with_compat(
        plugin_name: String,
        host_data_dir: Option<&Path>,
        compat_dir: Option<&Path>,
        snapshot: ServerSnapshot,
        capture_logs: bool,
        ipc_router: IpcRouter,
        bridge: Option<HostBridge>,
    ) -> wasmtime::Result<Self> {
        Ok(Self {
            plugin_name,
            compat_dir: compat_dir.map(Path::to_path_buf),
            wasi_ctx: build_wasi_ctx(host_data_dir, compat_dir, &[])?,
            wasi_http_ctx: WasiHttpCtx::new(),
            wasi_http_hooks: PluginHttpHooks::default(),
            resource_table: ResourceTable::new(),
            snapshot,
            actions: Vec::new(),
            captured_logs: capture_logs.then(Vec::new),
            next_task_id: 1,
            permissions: HashMap::new(),
            ipc_router,
            bridge,
            contexts: Slab::default(),
            servers: Slab::default(),
            op_managers: Slab::default(),
            ban_managers: Slab::default(),
            whitelist_managers: Slab::default(),
            texts: Slab::default(),
            commands: Slab::default(),
            command_nodes: Slab::default(),
            senders: Slab::default(),
            consumed_args: Slab::default(),
            players: Slab::default(),
            java_players: Slab::default(),
            entities: Slab::default(),
            living_entities: Slab::default(),
            mobs: Slab::default(),
            block_entities: Slab::default(),
            display_entities: Slab::default(),
            worlds: Slab::default(),
            world_borders: Slab::default(),
            chunks: Slab::default(),
            scoreboards: Slab::default(),
            bedrock_scoreboards: Slab::default(),
            boss_bars: Slab::default(),
            item_stacks: Slab::default(),
            inventories: Slab::default(),
            player_inventories: Slab::default(),
            guis: Slab::default(),
            v2_events: Slab::default(),
            registered_java_versions: Vec::new(),
            registered_bedrock_versions: Vec::new(),
            requested_permissions: Vec::new(),
        })
    }

    pub fn apply_wasi_permissions(
        &mut self,
        host_data_dir: Option<&Path>,
        permissions: &[String],
    ) -> wasmtime::Result<()> {
        self.wasi_ctx = build_wasi_ctx(host_data_dir, self.compat_dir.as_deref(), permissions)?;
        let has = |p: &str| permissions.iter().any(|perm| perm == p);
        self.wasi_http_hooks.allow_outbound = has("http.outbound") || has("network.outbound");
        self.requested_permissions = permissions.to_vec();
        Ok(())
    }

    pub fn alloc_task_id(&mut self) -> u32 {
        let id = self.next_task_id;
        self.next_task_id = self.next_task_id.wrapping_add(1).max(1);
        id
    }

    pub fn record_log(&mut self, level: &str, message: &str) {
        if let Some(logs) = &mut self.captured_logs {
            logs.push((level.to_owned(), message.to_owned()));
        }
    }

    pub fn query_live(&self, query: HostQuery) -> Option<HostReply> {
        let bridge = self.bridge.as_ref()?;
        match bridge.query(query) {
            HostReply::Unavailable => None,
            reply => Some(reply),
        }
    }

    pub fn require_live(&self, method: &str, query: HostQuery) -> wasmtime::Result<HostReply> {
        self.query_live(query)
            .ok_or_else(|| wasmtime::format_err!("live host bridge unavailable for {method}"))
    }

    pub fn push_ban_manager(&mut self) -> Resource<BanManager> {
        Resource::new_own(self.ban_managers.insert(()))
    }

    pub fn push_whitelist_manager(&mut self) -> Resource<WhitelistManager> {
        Resource::new_own(self.whitelist_managers.insert(()))
    }

    pub fn push_world(&mut self, world: WorldHandle) -> Resource<World> {
        Resource::new_own(self.worlds.insert(world))
    }

    pub fn world_ref(&self, world: &Resource<World>) -> wasmtime::Result<&WorldHandle> {
        self.worlds
            .get(world.rep())
            .ok_or_else(|| wasmtime::format_err!("stale world handle"))
    }

    pub fn take_world(&mut self, world: Resource<World>) -> wasmtime::Result<WorldHandle> {
        self.worlds
            .remove(world.rep())
            .ok_or_else(|| wasmtime::format_err!("stale world handle"))
    }

    pub fn push_world_border(&mut self, level_index: usize) -> Resource<WorldBorder> {
        Resource::new_own(self.world_borders.insert(level_index))
    }

    pub fn push_chunk(
        &mut self,
        chunk: ChunkHandle,
    ) -> Resource<crate::plugin::bindings::generated::pumpkin::plugin::world::Chunk> {
        Resource::new_own(self.chunks.insert(chunk))
    }

    pub fn chunk_ref(
        &self,
        chunk: &Resource<crate::plugin::bindings::generated::pumpkin::plugin::world::Chunk>,
    ) -> wasmtime::Result<&ChunkHandle> {
        self.chunks
            .get(chunk.rep())
            .ok_or_else(|| wasmtime::format_err!("stale chunk handle"))
    }

    pub fn get_player(&self, player: &Resource<Player>) -> wasmtime::Result<&PlayerSnapshot> {
        self.players
            .get(player.rep())
            .ok_or_else(|| wasmtime::format_err!("stale player handle"))
    }

    pub fn push_java_player(&mut self, player: PlayerSnapshot) -> Resource<JavaPlayer> {
        Resource::new_own(self.java_players.insert(player))
    }

    pub fn get_java_player(
        &self,
        player: &Resource<JavaPlayer>,
    ) -> wasmtime::Result<&PlayerSnapshot> {
        self.java_players
            .get(player.rep())
            .ok_or_else(|| wasmtime::format_err!("stale java-player handle"))
    }

    pub fn push_entity(&mut self, handle: EntityHandle) -> Resource<Entity> {
        Resource::new_own(self.entities.insert(handle))
    }

    pub fn push_player_entity(&mut self, player: PlayerSnapshot) -> Resource<Entity> {
        self.push_entity(EntityHandle::Player(player))
    }

    pub fn get_entity(&self, entity: &Resource<Entity>) -> wasmtime::Result<&EntityHandle> {
        self.entities
            .get(entity.rep())
            .ok_or_else(|| wasmtime::format_err!("stale entity handle"))
    }

    pub fn push_living_entity(&mut self, handle: EntityHandle) -> Resource<LivingEntity> {
        Resource::new_own(self.living_entities.insert(handle))
    }

    pub fn get_living_entity(
        &self,
        living: &Resource<LivingEntity>,
    ) -> wasmtime::Result<&EntityHandle> {
        self.living_entities
            .get(living.rep())
            .ok_or_else(|| wasmtime::format_err!("stale living-entity handle"))
    }

    pub fn push_mob(&mut self, handle: EntityHandle) -> Resource<Mob> {
        Resource::new_own(self.mobs.insert(handle))
    }

    pub fn get_mob(&self, mob: &Resource<Mob>) -> wasmtime::Result<&EntityHandle> {
        self.mobs
            .get(mob.rep())
            .ok_or_else(|| wasmtime::format_err!("stale mob handle"))
    }

    pub fn insert_block_entity_handle(&mut self, handle: BlockEntityHandle) -> u32 {
        self.block_entities.insert(handle)
    }

    pub fn get_block_entity_handle(&self, rep: u32) -> wasmtime::Result<&BlockEntityHandle> {
        self.block_entities
            .get(rep)
            .ok_or_else(|| wasmtime::format_err!("stale block-entity handle"))
    }

    pub fn remove_block_entity_handle(&mut self, rep: u32) {
        self.block_entities.remove(rep);
    }

    pub fn insert_display_handle(&mut self, handle: EntityHandle) -> u32 {
        self.display_entities.insert(handle)
    }

    pub fn get_display_handle(&self, rep: u32) -> wasmtime::Result<&EntityHandle> {
        self.display_entities
            .get(rep)
            .ok_or_else(|| wasmtime::format_err!("stale display-entity handle"))
    }

    pub fn remove_display_handle(&mut self, rep: u32) {
        self.display_entities.remove(rep);
    }

    pub fn push_scoreboard(&mut self, target: ScoreboardTarget) -> Resource<Scoreboard> {
        Resource::new_own(self.scoreboards.insert(target))
    }

    pub fn get_scoreboard(
        &self,
        scoreboard: &Resource<Scoreboard>,
    ) -> wasmtime::Result<ScoreboardTarget> {
        self.scoreboards
            .get(scoreboard.rep())
            .copied()
            .ok_or_else(|| wasmtime::format_err!("stale scoreboard handle"))
    }

    pub fn push_boss_bar(&mut self, id: u128) -> Resource<BossBar> {
        Resource::new_own(self.boss_bars.insert(BossBarHandle { id }))
    }

    pub fn get_boss_bar_id(&self, bar: &Resource<BossBar>) -> wasmtime::Result<u128> {
        self.boss_bars
            .get(bar.rep())
            .map(|handle| handle.id)
            .ok_or_else(|| wasmtime::format_err!("stale boss-bar handle"))
    }

    pub fn remove_bedrock_scoreboard(&mut self, board: Resource<BedrockScoreboard>) -> Option<()> {
        self.bedrock_scoreboards.remove(board.rep())
    }

    pub fn push_item_stack(&mut self, stack: ItemStack) -> Resource<WitItemStack> {
        Resource::new_own(self.item_stacks.insert(stack))
    }

    pub fn get_item_stack(&self, stack: &Resource<WitItemStack>) -> wasmtime::Result<&ItemStack> {
        self.item_stacks
            .get(stack.rep())
            .ok_or_else(|| wasmtime::format_err!("stale item-stack handle"))
    }

    pub fn get_item_stack_mut(
        &mut self,
        stack: &Resource<WitItemStack>,
    ) -> wasmtime::Result<&mut ItemStack> {
        self.item_stacks
            .get_mut(stack.rep())
            .ok_or_else(|| wasmtime::format_err!("stale item-stack handle"))
    }

    pub fn take_item_stack(
        &mut self,
        stack: Resource<WitItemStack>,
    ) -> wasmtime::Result<ItemStack> {
        self.item_stacks
            .remove(stack.rep())
            .ok_or_else(|| wasmtime::format_err!("stale item-stack handle"))
    }

    pub fn push_inventory(&mut self, target: InventoryTarget) -> Resource<Inventory> {
        Resource::new_own(self.inventories.insert(target))
    }

    pub fn get_inventory_target(
        &self,
        inv: &Resource<Inventory>,
    ) -> wasmtime::Result<InventoryTarget> {
        self.inventories
            .get(inv.rep())
            .copied()
            .ok_or_else(|| wasmtime::format_err!("stale inventory handle"))
    }

    pub fn push_player_inventory(&mut self, conn_id: ConnectionId) -> Resource<PlayerInventory> {
        Resource::new_own(self.player_inventories.insert(conn_id))
    }

    pub fn get_player_inventory_conn(
        &self,
        inv: &Resource<PlayerInventory>,
    ) -> wasmtime::Result<ConnectionId> {
        self.player_inventories
            .get(inv.rep())
            .copied()
            .ok_or_else(|| wasmtime::format_err!("stale player-inventory handle"))
    }

    pub fn push_gui(&mut self, gui_id: u64) -> Resource<Gui> {
        Resource::new_own(self.guis.insert(gui_id))
    }

    pub fn get_gui_id(&self, gui: &Resource<Gui>) -> wasmtime::Result<u64> {
        self.guis
            .get(gui.rep())
            .copied()
            .ok_or_else(|| wasmtime::format_err!("stale gui handle"))
    }

    pub fn push_v2_event(&mut self, event: PluginEvent, mutable: bool) -> u32 {
        self.v2_events.insert(V2EventSlot { event, mutable })
    }

    pub fn get_v2_event(&self, rep: u32) -> wasmtime::Result<&V2EventSlot> {
        self.v2_events
            .get(rep)
            .ok_or_else(|| wasmtime::format_err!("stale v0.2 event handle"))
    }

    pub fn get_v2_event_mut(&mut self, rep: u32) -> wasmtime::Result<&mut V2EventSlot> {
        self.v2_events
            .get_mut(rep)
            .ok_or_else(|| wasmtime::format_err!("stale v0.2 event handle"))
    }

    pub fn take_v2_event(&mut self, rep: u32) -> wasmtime::Result<PluginEvent> {
        self.v2_events
            .remove(rep)
            .map(|slot| slot.event)
            .ok_or_else(|| wasmtime::format_err!("stale v0.2 event handle"))
    }
}

impl WasiView for PluginState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi_ctx,
            table: &mut self.resource_table,
        }
    }
}

impl WasiHttpView for PluginState {
    fn http(&mut self) -> WasiHttpCtxView<'_> {
        WasiHttpCtxView {
            ctx: &mut self.wasi_http_ctx,
            table: &mut self.resource_table,
            hooks: &mut self.wasi_http_hooks,
        }
    }
}
