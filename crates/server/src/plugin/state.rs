use std::collections::HashMap;
use std::fs;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use calcite_nbt::Tag;
use wasmtime::component::ResourceTable;
use wasmtime_wasi::sockets::SocketAddrUse;
use wasmtime_wasi::{FsPerms, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::{
    RequestOptions, WasiBody, WasiHttpCtx, WasiHttpCtxView, WasiHttpHooks, WasiHttpView,
};

use crate::game::commands::arguments::Parser;
use crate::messages::ConnectionId;
use crate::plugin::IpcRouter;
use crate::plugin::bindings::generated::pumpkin::plugin::{
    command::ArgumentType,
    event::{EventPriority, EventType},
    permission::Permission,
};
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
    #[allow(dead_code)]
    pub tick_count: u64,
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
    #[allow(dead_code)]
    pub success_count: Option<i32>,
}

#[derive(Debug, Clone)]
pub enum PluginCommandNodeKind {
    Literal(String),
    Argument {
        name: String,
        parser: Parser,
        #[allow(dead_code)]
        arg_type: ArgumentType,
    },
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
    #[allow(dead_code)]
    pub description: String,
    pub children: Vec<PluginCommandNodeSpec>,
    pub execute_handler_id: Option<u32>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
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
        #[allow(dead_code)]
        priority: EventPriority,
        #[allow(dead_code)]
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
    permissions: &[String],
) -> wasmtime::Result<WasiCtx> {
    let mut wasi = WasiCtxBuilder::new();
    wasi.inherit_stdout();
    wasi.inherit_stderr();
    if let Some(dir) = host_data_dir {
        fs::create_dir_all(dir)?;
        wasi.preopened_dir(dir, GUEST_DATA_FOLDER, FsPerms::ReadWrite)?;
    }

    let has = |p: &str| permissions.iter().any(|perm| perm == p);
    let outbound = has("network.outbound");
    let loopback_only = has("network.loopback") && !outbound;
    let allow_dns = has("network.dns") || outbound;
    wasi.allow_ip_name_lookup(allow_dns);

    let tcp_all = outbound || has("network.tcp");
    let tcp_connect = tcp_all || has("network.tcp.connect");
    let tcp_bind = tcp_all || has("network.tcp.bind");
    let allow_tcp = tcp_connect || tcp_bind;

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
    pub contexts: Slab<()>,
    pub servers: Slab<()>,
    pub op_managers: Slab<()>,
    pub texts: Slab<PluginText>,
    pub commands: Slab<PluginCommandSpec>,
    pub command_nodes: Slab<PluginCommandNodeSpec>,
    pub senders: Slab<SenderSnapshot>,
    pub consumed_args: Slab<HashMap<String, PluginCommandArgValue>>,
    pub players: Slab<PlayerSnapshot>,
}

impl PluginState {
    pub fn new(
        plugin_name: String,
        host_data_dir: Option<&Path>,
        snapshot: ServerSnapshot,
        capture_logs: bool,
        ipc_router: IpcRouter,
    ) -> wasmtime::Result<Self> {
        Ok(Self {
            plugin_name,
            wasi_ctx: build_wasi_ctx(host_data_dir, &[])?,
            wasi_http_ctx: WasiHttpCtx::new(),
            wasi_http_hooks: PluginHttpHooks::default(),
            resource_table: ResourceTable::new(),
            snapshot,
            actions: Vec::new(),
            captured_logs: capture_logs.then(Vec::new),
            next_task_id: 1,
            permissions: HashMap::new(),
            ipc_router,
            contexts: Slab::default(),
            servers: Slab::default(),
            op_managers: Slab::default(),
            texts: Slab::default(),
            commands: Slab::default(),
            command_nodes: Slab::default(),
            senders: Slab::default(),
            consumed_args: Slab::default(),
            players: Slab::default(),
        })
    }

    pub fn apply_wasi_permissions(
        &mut self,
        host_data_dir: Option<&Path>,
        permissions: &[String],
    ) -> wasmtime::Result<()> {
        self.wasi_ctx = build_wasi_ctx(host_data_dir, permissions)?;
        let has = |p: &str| permissions.iter().any(|perm| perm == p);
        self.wasi_http_hooks.allow_outbound = has("http.outbound") || has("network.outbound");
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
