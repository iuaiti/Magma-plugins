#![forbid(unsafe_code)]
#![deny(clippy::all)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver as StdReceiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use calcite_nbt::Tag;
use tokio::runtime::{Handle, Runtime, RuntimeFlavor};
use tokio::sync::{mpsc as tokio_mpsc, oneshot};
use tokio::task::JoinHandle;
use wasmtime::component::{Component, Instance, InstancePre, Resource, TypedFunc};
use wasmtime::{Engine, Store};

use crate::plugin::bindings::generated::exports::pumpkin::plugin::metadata::PluginMetadata as V1PluginMetadata;
use crate::plugin::bindings::generated::pumpkin::plugin::permission::PermissionDefault as V1PermissionDefault;
use crate::plugin::bridge::{CachedPermissionDefault, HostBridge};
use crate::plugin::dynamic_event::PluginEvent;
use crate::plugin::host_server::permission_level_to_u8;
use crate::plugin::state::{
    HostAction, PluginCommandArgValue, PluginState, SenderSnapshot, ServerSnapshot,
};
use crate::plugin::v2::bindings::generated::exports::pumpkin::plugin::metadata::PluginMetadata as V2PluginMetadata;
use crate::plugin::v2::bindings::generated::pumpkin::plugin::command::{
    CommandError as V2CommandError, CommandSender as V2CommandSender,
    CommandSuggestions as V2CommandSuggestions, ConsumedArgs as V2ConsumedArgs,
    SuggestionRequest as V2SuggestionRequest,
};
use crate::plugin::v2::bindings::generated::pumpkin::plugin::context::Context as V2Context;
use crate::plugin::v2::bindings::generated::pumpkin::plugin::event::Event as V2Event;
use crate::plugin::v2::bindings::generated::pumpkin::plugin::server::Server as V2Server;
use crate::plugin::v2::host_command::{push_v2_consumed_args, push_v2_sender};
use crate::plugin::v2::host_core::{push_v2_context, take_v2_text};
use crate::plugin::v2::host_server::push_v2_server;
use crate::plugin::{IpcRouter, PluginCommandError, PluginSuggestionResult, SuggestionRequest};

const _: fn() = || {
    fn assert_send_static<T: Send + 'static>() {}
    assert_send_static::<PluginState>();
};

const SHUTDOWN_UNLOAD_TIMEOUT: Duration = Duration::from_millis(250);
const SHUTDOWN_JOIN_GRACE: Duration = Duration::from_millis(350);

fn metadata_from_v2(meta: V2PluginMetadata) -> V1PluginMetadata {
    V1PluginMetadata {
        name: meta.name,
        version: meta.version,
        authors: meta.authors,
        description: meta.description,
        dependencies: meta.dependencies,
        permissions: meta.permissions,
    }
}

type InitPayload = wasmtime::Result<(V1PluginMetadata, Vec<HostAction>)>;
type HandleEventFunc = TypedFunc<(u32, Resource<V2Server>, Resource<V2Event>), ()>;
type HandleCommandFunc = TypedFunc<
    (
        u32,
        Resource<V2CommandSender>,
        Resource<V2Server>,
        Resource<V2ConsumedArgs>,
    ),
    (Result<i32, V2CommandError>,),
>;
type HandleSuggestFunc = TypedFunc<
    (
        u32,
        Resource<V2CommandSender>,
        Resource<V2Server>,
        V2SuggestionRequest,
    ),
    (V2CommandSuggestions,),
>;
type HandleIpcFunc = TypedFunc<(String, Vec<u8>), (Result<Vec<u8>, String>,)>;

fn send_init_once(slot: &StdMutex<Option<SyncSender<InitPayload>>>, res: InitPayload) {
    if let Ok(mut guard) = slot.lock()
        && let Some(tx) = guard.take()
    {
        let _ = tx.send(res);
    }
}

fn cache_permissions_snapshot(state: &PluginState) -> HashMap<String, CachedPermissionDefault> {
    state
        .permissions
        .iter()
        .map(|(node, perm)| {
            let default = match perm.default {
                V1PermissionDefault::Allow => CachedPermissionDefault::Allow,
                V1PermissionDefault::Deny => CachedPermissionDefault::Deny,
                V1PermissionDefault::Op(level) => {
                    CachedPermissionDefault::Op(permission_level_to_u8(level))
                }
            };
            (node.clone(), default)
        })
        .collect()
}

fn sync_permissions(
    state: &PluginState,
    shared_perms: &StdMutex<HashMap<String, CachedPermissionDefault>>,
) {
    if let Ok(mut guard) = shared_perms.lock() {
        *guard = cache_permissions_snapshot(state);
    }
}

fn recv_blocking<T>(rx: StdReceiver<T>) -> Option<T> {
    if Handle::try_current().is_ok_and(|h| matches!(h.runtime_flavor(), RuntimeFlavor::MultiThread))
    {
        tokio::task::block_in_place(|| rx.recv().ok())
    } else {
        rx.recv().ok()
    }
}

fn recv_timeout_blocking<T>(rx: &StdReceiver<T>, timeout: Duration) -> Result<T, RecvTimeoutError> {
    if Handle::try_current().is_ok_and(|h| matches!(h.runtime_flavor(), RuntimeFlavor::MultiThread))
    {
        tokio::task::block_in_place(|| rx.recv_timeout(timeout))
    } else {
        rx.recv_timeout(timeout)
    }
}

#[derive(Debug)]
pub struct V2EventOutcome {
    pub event: Option<PluginEvent>,
    pub actions: Vec<HostAction>,
    pub trapped: Option<String>,
}

#[derive(Debug)]
pub struct V2TaskOutcome {
    pub actions: Vec<HostAction>,
    pub trapped: Option<String>,
}

#[derive(Debug)]
pub struct V2CommandOutcome {
    pub result: Result<Result<i32, PluginCommandError>, String>,
    pub actions: Vec<HostAction>,
}

#[derive(Debug)]
pub struct V2SuggestionOutcome {
    pub result: Result<PluginSuggestionResult, String>,
    pub actions: Vec<HostAction>,
}

#[derive(Debug)]
pub struct V2IpcOutcome {
    pub result: Result<Vec<u8>, String>,
    pub actions: Vec<HostAction>,
    pub trapped: bool,
}

#[derive(Debug)]
pub struct V2ShutdownOutcome {
    pub ok_message: Option<String>,
    pub actions: Vec<HostAction>,
    #[cfg(test)]
    pub captured_logs: Vec<(String, String)>,
}

struct BusyGuard<'a> {
    flag: &'a AtomicBool,
}

impl<'a> BusyGuard<'a> {
    fn enter(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::Release);
        Self { flag }
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
    }
}

struct PluginExportsV2 {
    init_plugin: TypedFunc<(), ()>,
    get_metadata: TypedFunc<(), (V2PluginMetadata,)>,
    on_load: TypedFunc<(Resource<V2Context>,), (Result<(), String>,)>,
    on_unload: TypedFunc<(Resource<V2Context>,), (Result<(), String>,)>,
    handle_event: Option<HandleEventFunc>,
    handle_command: Option<HandleCommandFunc>,
    handle_command_suggestion: Option<HandleSuggestFunc>,
    handle_task: Option<TypedFunc<(u32, Resource<V2Server>), ()>>,
    handle_ipc_message: Option<HandleIpcFunc>,
}

impl PluginExportsV2 {
    fn from_instance(
        engine: &Engine,
        component: &Component,
        instance: &Instance,
        store: &mut Store<PluginState>,
    ) -> wasmtime::Result<Self> {
        let metadata_iface_name = component
            .component_type()
            .exports(engine)
            .find_map(|(name, _)| {
                (name == "pumpkin:plugin/metadata"
                    || name.starts_with("pumpkin:plugin/metadata@0.2."))
                .then(|| name.to_owned())
            })
            .ok_or_else(|| wasmtime::format_err!("missing export `pumpkin:plugin/metadata@0.2`"))?;
        let metadata_iface = instance
            .get_export_index(&mut *store, None, &metadata_iface_name)
            .ok_or_else(|| wasmtime::format_err!("missing export `{metadata_iface_name}`"))?;
        let get_metadata_idx = instance
            .get_export_index(&mut *store, Some(&metadata_iface), "get-metadata")
            .ok_or_else(|| {
                wasmtime::format_err!("missing export `get-metadata` in `{metadata_iface_name}`")
            })?;

        Ok(Self {
            init_plugin: instance.get_typed_func(&mut *store, "init-plugin")?,
            get_metadata: instance.get_typed_func(&mut *store, get_metadata_idx)?,
            on_load: instance.get_typed_func(&mut *store, "on-load")?,
            on_unload: instance.get_typed_func(&mut *store, "on-unload")?,
            handle_event: instance.get_typed_func(&mut *store, "handle-event").ok(),
            handle_command: instance.get_typed_func(&mut *store, "handle-command").ok(),
            handle_command_suggestion: instance
                .get_typed_func(&mut *store, "handle-command-suggestion")
                .ok(),
            handle_task: instance.get_typed_func(&mut *store, "handle-task").ok(),
            handle_ipc_message: instance
                .get_typed_func(&mut *store, "handle-ipc-message")
                .ok(),
        })
    }
}

enum IpcReply {
    Sync(SyncSender<V2IpcOutcome>),
    Async(oneshot::Sender<V2IpcOutcome>),
}

impl IpcReply {
    fn send(self, outcome: V2IpcOutcome) {
        match self {
            Self::Sync(tx) => {
                let _ = tx.send(outcome);
            }
            Self::Async(tx) => {
                let _ = tx.send(outcome);
            }
        }
    }
}

enum V2Command {
    SetBridge {
        bridge: Option<HostBridge>,
        reply: SyncSender<()>,
    },
    GetCapturedLogs {
        reply: SyncSender<Vec<(String, String)>>,
    },
    DispatchEvent {
        handler_id: u32,
        event: PluginEvent,
        blocking: bool,
        snapshot: ServerSnapshot,
        reply: SyncSender<V2EventOutcome>,
    },
    RunTask {
        handler_id: u32,
        snapshot: ServerSnapshot,
        reply: SyncSender<V2TaskOutcome>,
    },
    ExecuteCommand {
        command_id: u32,
        sender: SenderSnapshot,
        args: HashMap<String, PluginCommandArgValue>,
        snapshot: ServerSnapshot,
        reply: SyncSender<V2CommandOutcome>,
    },
    SuggestCommand {
        handler_id: u32,
        sender: SenderSnapshot,
        request: SuggestionRequest,
        snapshot: ServerSnapshot,
        reply: SyncSender<V2SuggestionOutcome>,
    },
    SendIpc {
        sender: String,
        message: Vec<u8>,
        snapshot: ServerSnapshot,
        reply: IpcReply,
    },
    Shutdown {
        snapshot: ServerSnapshot,
        reply: SyncSender<V2ShutdownOutcome>,
    },
}

struct V2HandleInner {
    plugin_name: String,
    cmd_tx: tokio_mpsc::UnboundedSender<V2Command>,
    busy: Arc<AtomicBool>,
    trapped: Arc<AtomicBool>,
    last_trap_error: Arc<StdMutex<Option<String>>>,
    permissions: Arc<StdMutex<HashMap<String, CachedPermissionDefault>>>,
    join_handle: StdMutex<Option<JoinHandle<()>>>,
}

impl Drop for V2HandleInner {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.join_handle.lock()
            && let Some(jh) = guard.take()
        {
            jh.abort();
        }
    }
}

#[derive(Clone)]
pub struct V2PluginHandle {
    inner: Arc<V2HandleInner>,
}

impl V2PluginHandle {
    pub fn is_busy(&self) -> bool {
        self.inner.busy.load(Ordering::Acquire)
    }

    pub fn is_trapped(&self) -> bool {
        self.inner.trapped.load(Ordering::Acquire) || self.inner.cmd_tx.is_closed()
    }

    pub fn last_trap_error(&self) -> Option<String> {
        self.inner
            .last_trap_error
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    pub fn cached_permissions(&self) -> HashMap<String, CachedPermissionDefault> {
        self.inner
            .permissions
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn trap_message(&self, context: &str) -> String {
        if let Some(err) = self.last_trap_error() {
            format!("[plugin:{}] {context}: {err}", self.inner.plugin_name)
        } else {
            format!(
                "[plugin:{}] {context}: plugin actor stopped unexpectedly",
                self.inner.plugin_name
            )
        }
    }

    pub fn abort_task(&self) {
        if let Ok(mut guard) = self.inner.join_handle.lock()
            && let Some(jh) = guard.take()
        {
            jh.abort();
        }
    }

    pub fn set_bridge_blocking(&self, bridge: Option<HostBridge>) {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::SetBridge { bridge, reply: tx })
            .is_ok()
        {
            let _ = recv_blocking(rx);
        }
    }

    pub fn captured_logs_blocking(&self) -> Vec<(String, String)> {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::GetCapturedLogs { reply: tx })
            .is_err()
        {
            return Vec::new();
        }
        recv_blocking(rx).unwrap_or_default()
    }

    pub fn dispatch_event_blocking(
        &self,
        handler_id: u32,
        event: PluginEvent,
        blocking: bool,
        snapshot: ServerSnapshot,
    ) -> V2EventOutcome {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::DispatchEvent {
                handler_id,
                event,
                blocking,
                snapshot,
                reply: tx,
            })
            .is_err()
        {
            return V2EventOutcome {
                event: None,
                actions: Vec::new(),
                trapped: Some(self.trap_message("event dispatch aborted")),
            };
        }
        recv_blocking(rx).unwrap_or_else(|| V2EventOutcome {
            event: None,
            actions: Vec::new(),
            trapped: Some(self.trap_message("event dispatch failed")),
        })
    }

    pub fn run_task_blocking(&self, handler_id: u32, snapshot: ServerSnapshot) -> V2TaskOutcome {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::RunTask {
                handler_id,
                snapshot,
                reply: tx,
            })
            .is_err()
        {
            return V2TaskOutcome {
                actions: Vec::new(),
                trapped: Some(self.trap_message("scheduled task aborted")),
            };
        }
        recv_blocking(rx).unwrap_or_else(|| V2TaskOutcome {
            actions: Vec::new(),
            trapped: Some(self.trap_message("scheduled task failed")),
        })
    }

    pub fn execute_command_blocking(
        &self,
        command_id: u32,
        sender: SenderSnapshot,
        args: HashMap<String, PluginCommandArgValue>,
        snapshot: ServerSnapshot,
    ) -> V2CommandOutcome {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::ExecuteCommand {
                command_id,
                sender,
                args,
                snapshot,
                reply: tx,
            })
            .is_err()
        {
            return V2CommandOutcome {
                result: Err(self.trap_message("command execution aborted")),
                actions: Vec::new(),
            };
        }
        recv_blocking(rx).unwrap_or_else(|| V2CommandOutcome {
            result: Err(self.trap_message("command execution failed")),
            actions: Vec::new(),
        })
    }

    pub fn suggest_command_blocking(
        &self,
        handler_id: u32,
        sender: SenderSnapshot,
        request: SuggestionRequest,
        snapshot: ServerSnapshot,
    ) -> V2SuggestionOutcome {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::SuggestCommand {
                handler_id,
                sender,
                request,
                snapshot,
                reply: tx,
            })
            .is_err()
        {
            return V2SuggestionOutcome {
                result: Err(self.trap_message("suggestion aborted")),
                actions: Vec::new(),
            };
        }
        recv_blocking(rx).unwrap_or_else(|| V2SuggestionOutcome {
            result: Err(self.trap_message("suggestion failed")),
            actions: Vec::new(),
        })
    }

    pub fn send_ipc_blocking(
        &self,
        sender: String,
        message: Vec<u8>,
        snapshot: ServerSnapshot,
    ) -> V2IpcOutcome {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::SendIpc {
                sender,
                message,
                snapshot,
                reply: IpcReply::Sync(tx),
            })
            .is_err()
        {
            return V2IpcOutcome {
                result: Err(self.trap_message("IPC call failed")),
                actions: Vec::new(),
                trapped: true,
            };
        }
        recv_blocking(rx).unwrap_or_else(|| V2IpcOutcome {
            result: Err(self.trap_message("IPC call trapped")),
            actions: Vec::new(),
            trapped: true,
        })
    }

    pub async fn send_ipc_async(
        &self,
        sender: String,
        message: Vec<u8>,
        snapshot: ServerSnapshot,
    ) -> V2IpcOutcome {
        let (tx, rx) = oneshot::channel();
        if self
            .inner
            .cmd_tx
            .send(V2Command::SendIpc {
                sender,
                message,
                snapshot,
                reply: IpcReply::Async(tx),
            })
            .is_err()
        {
            return V2IpcOutcome {
                result: Err(self.trap_message("IPC call failed")),
                actions: Vec::new(),
                trapped: true,
            };
        }
        rx.await.unwrap_or_else(|_| V2IpcOutcome {
            result: Err(self.trap_message("IPC call trapped")),
            actions: Vec::new(),
            trapped: true,
        })
    }

    pub fn shutdown_blocking(&self, snapshot: &ServerSnapshot) -> V2ShutdownOutcome {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .inner
            .cmd_tx
            .send(V2Command::Shutdown {
                snapshot: snapshot.clone(),
                reply: tx,
            })
            .is_err()
        {
            self.abort_task();
            return V2ShutdownOutcome {
                ok_message: None,
                actions: Vec::new(),
                #[cfg(test)]
                captured_logs: Vec::new(),
            };
        }
        let outcome = match recv_timeout_blocking(&rx, SHUTDOWN_JOIN_GRACE) {
            Ok(res) => res,
            Err(_) => V2ShutdownOutcome {
                ok_message: Some(format!(
                    "[plugin:{}] timed out during v0.2 shutdown; aborting background tasks",
                    self.inner.plugin_name
                )),
                actions: Vec::new(),
                #[cfg(test)]
                captured_logs: Vec::new(),
            },
        };
        self.abort_task();
        outcome
    }
}

pub struct V2ActorSpawnParams {
    pub instance_pre: InstancePre<PluginState>,
    pub engine: Engine,
    pub component: Component,
    pub label: String,
    pub host_data_dir: Option<PathBuf>,
    pub compat_dir: Option<PathBuf>,
    pub snapshot: ServerSnapshot,
    pub capture_logs: bool,
    pub prev_logs: Option<Vec<(String, String)>>,
    pub ipc_router: IpcRouter,
    pub bridge: Option<HostBridge>,
}

pub struct V2PluginActor;

impl V2PluginActor {
    pub fn spawn(
        runtime: &Runtime,
        params: V2ActorSpawnParams,
    ) -> wasmtime::Result<(V2PluginHandle, V1PluginMetadata, Vec<HostAction>)> {
        let V2ActorSpawnParams {
            instance_pre,
            engine,
            component,
            label,
            host_data_dir,
            compat_dir,
            snapshot,
            capture_logs,
            prev_logs,
            ipc_router,
            bridge,
        } = params;

        let mut state = PluginState::new_with_compat(
            label,
            host_data_dir.as_deref(),
            compat_dir.as_deref(),
            snapshot,
            capture_logs,
            ipc_router,
            bridge,
        )?;
        if let Some(logs) = prev_logs {
            state.captured_logs = Some(logs);
        }

        let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel::<V2Command>();
        let (init_tx, init_rx) =
            mpsc::sync_channel::<wasmtime::Result<(V1PluginMetadata, Vec<HostAction>)>>(1);
        let init_slot = Arc::new(StdMutex::new(Some(init_tx)));
        let busy = Arc::new(AtomicBool::new(false));
        let trapped = Arc::new(AtomicBool::new(false));
        let last_trap_error: Arc<StdMutex<Option<String>>> = Arc::new(StdMutex::new(None));
        let permissions: Arc<StdMutex<HashMap<String, CachedPermissionDefault>>> =
            Arc::new(StdMutex::new(HashMap::new()));

        let init_slot_actor = Arc::clone(&init_slot);
        let busy_actor = Arc::clone(&busy);
        let trapped_actor = Arc::clone(&trapped);
        let error_actor = Arc::clone(&last_trap_error);
        let perms_actor = Arc::clone(&permissions);

        let join_handle = runtime.spawn(async move {
            let mut store = Store::new(&engine, state);

            let instance = match instance_pre.instantiate_async(&mut store).await {
                Ok(inst) => inst,
                Err(err) => {
                    send_init_once(&init_slot_actor, Err(err));
                    trapped_actor.store(true, Ordering::Release);
                    return;
                }
            };

            let exports = match PluginExportsV2::from_instance(&engine, &component, &instance, &mut store) {
                Ok(ex) => ex,
                Err(err) => {
                    send_init_once(&init_slot_actor, Err(err));
                    trapped_actor.store(true, Ordering::Release);
                    return;
                }
            };

            let host_data_dir_clone = host_data_dir.clone();
            let init_slot_loop = Arc::clone(&init_slot_actor);
            let busy_loop = Arc::clone(&busy_actor);
            let perms_loop = Arc::clone(&perms_actor);

            let concurrent_res = store
                .run_concurrent(async move |accessor| -> wasmtime::Result<()> {
                    let init_payload = {
                        let _busy = BusyGuard::enter(&busy_loop);
                        exports.init_plugin.call_concurrent(accessor, ()).await?;
                        let (meta_v2,) = exports.get_metadata.call_concurrent(accessor, ()).await?;
                        let meta = metadata_from_v2(meta_v2);
                        let name = meta.name.clone();
                        let version = meta.version.clone();
                        let perms_vec = meta.permissions.clone();

                        let ctx = accessor.with(|mut access| -> wasmtime::Result<Resource<V2Context>> {
                            let state = access.get();
                            state.plugin_name.clone_from(&name);
                            state.apply_wasi_permissions(host_data_dir_clone.as_deref(), &perms_vec)?;
                            Ok(push_v2_context(state))
                        })?;

                        let (load_result,) = exports.on_load.call_concurrent(accessor, (ctx,)).await?;
                        if let Err(reason) = load_result {
                            wasmtime::bail!(
                                "plugin '{name}' v{version} on-load failed: {reason}"
                            );
                        }

                        let actions = accessor.with(|mut access| {
                            let state = access.get();
                            sync_permissions(state, &perms_loop);
                            std::mem::take(&mut state.actions)
                        });
                        (meta, actions)
                    };

                    send_init_once(&init_slot_loop, Ok(init_payload));

                    while let Some(cmd) = cmd_rx.recv().await {
                        match cmd {
                            V2Command::SetBridge { bridge, reply } => {
                                accessor.with(|mut access| {
                                    access.get().bridge = bridge;
                                });
                                let _ = reply.send(());
                            }
                            V2Command::GetCapturedLogs { reply } => {
                                let logs = accessor.with(|mut access| {
                                    access.get().captured_logs.clone().unwrap_or_default()
                                });
                                let _ = reply.send(logs);
                            }
                            V2Command::DispatchEvent {
                                handler_id,
                                event,
                                blocking,
                                snapshot,
                                reply,
                            } => {
                                let _busy = BusyGuard::enter(&busy_loop);
                                let Some(func) = exports.handle_event else {
                                    let _ = reply.send(V2EventOutcome {
                                        event: None,
                                        actions: Vec::new(),
                                        trapped: None,
                                    });
                                    continue;
                                };
                                let (rep, server) = accessor.with(|mut access| {
                                    let state = access.get();
                                    state.snapshot = snapshot;
                                    state.actions.clear();
                                    let rep = state.push_v2_event(event, blocking);
                                    let server = push_v2_server(state);
                                    (rep, server)
                                });
                                let call = func
                                    .call_concurrent(
                                        accessor,
                                        (handler_id, server, Resource::new_borrow(rep)),
                                    )
                                    .await;
                                let (mutated, actions) = accessor.with(|mut access| {
                                    let state = access.get();
                                    sync_permissions(state, &perms_loop);
                                    let actions = std::mem::take(&mut state.actions);
                                    let taken = state.take_v2_event(rep).ok();
                                    (taken, actions)
                                });
                                let outcome = match call {
                                    Ok(()) => V2EventOutcome {
                                        event: if blocking { mutated } else { None },
                                        actions,
                                        trapped: None,
                                    },
                                    Err(ref trap) => V2EventOutcome {
                                        event: None,
                                        actions,
                                        trapped: Some(format!("{trap:#}")),
                                    },
                                };
                                let _ = reply.send(outcome);
                                if call.is_err() {
                                    return Err(wasmtime::format_err!("v0.2 event handler trapped"));
                                }
                            }
                            V2Command::RunTask {
                                handler_id,
                                snapshot,
                                reply,
                            } => {
                                let _busy = BusyGuard::enter(&busy_loop);
                                let Some(func) = exports.handle_task else {
                                    let _ = reply.send(V2TaskOutcome {
                                        actions: Vec::new(),
                                        trapped: None,
                                    });
                                    continue;
                                };
                                let server = accessor.with(|mut access| {
                                    let state = access.get();
                                    state.snapshot = snapshot;
                                    state.actions.clear();
                                    push_v2_server(state)
                                });
                                let call = func
                                    .call_concurrent(accessor, (handler_id, server))
                                    .await;
                                let actions = accessor.with(|mut access| {
                                    let state = access.get();
                                    sync_permissions(state, &perms_loop);
                                    std::mem::take(&mut state.actions)
                                });
                                let trapped_err = call.as_ref().err().map(|e| format!("{e:#}"));
                                let _ = reply.send(V2TaskOutcome {
                                    actions,
                                    trapped: trapped_err,
                                });
                                if call.is_err() {
                                    return Err(wasmtime::format_err!("v0.2 task trapped"));
                                }
                            }
                            V2Command::ExecuteCommand {
                                command_id,
                                sender,
                                args,
                                snapshot,
                                reply,
                            } => {
                                let _busy = BusyGuard::enter(&busy_loop);
                                let Some(func) = exports.handle_command else {
                                    let _ = reply.send(V2CommandOutcome {
                                        result: Err("plugin does not export handle-command".to_owned()),
                                        actions: Vec::new(),
                                    });
                                    continue;
                                };
                                let (sender_h, server_h, args_h, plugin_name) =
                                    accessor.with(|mut access| {
                                        let state = access.get();
                                        state.snapshot = snapshot;
                                        state.actions.clear();
                                        let s = push_v2_sender(state, sender);
                                        let srv = push_v2_server(state);
                                        let a = push_v2_consumed_args(state, args);
                                        (s, srv, a, state.plugin_name.clone())
                                    });
                                let call = func
                                    .call_concurrent(accessor, (command_id, sender_h, server_h, args_h))
                                    .await;
                                let mut trapped_cmd = false;
                                let (result, actions) = accessor.with(|mut access| {
                                    let state = access.get();
                                    sync_permissions(state, &perms_loop);
                                    let actions = std::mem::take(&mut state.actions);
                                    let res = match call {
                                        Ok((Ok(code),)) => Ok(Ok(code)),
                                        Ok((Err(V2CommandError::InvalidConsumption(msg)),)) => {
                                            Ok(Err(PluginCommandError::InvalidConsumption(msg)))
                                        }
                                        Ok((Err(V2CommandError::InvalidRequirement),)) => {
                                            Ok(Err(PluginCommandError::InvalidRequirement))
                                        }
                                        Ok((Err(V2CommandError::PermissionDenied),)) => {
                                            Ok(Err(PluginCommandError::PermissionDenied))
                                        }
                                        Ok((Err(V2CommandError::CommandFailed(tc)),)) => {
                                            let tag = take_v2_text(state, tc)
                                                .map(|t| t.to_nbt())
                                                .unwrap_or_else(|_| {
                                                    Tag::String("command failed".to_owned())
                                                });
                                            Ok(Err(PluginCommandError::CommandFailed(tag)))
                                        }
                                        Err(trap) => {
                                            trapped_cmd = true;
                                            let msg = format!(
                                                "[plugin:{plugin_name}] command {command_id} trapped: {trap:#}"
                                            );
                                            crate::log::error(&msg);
                                            Err(msg)
                                        }
                                    };
                                    (res, actions)
                                });
                                let _ = reply.send(V2CommandOutcome { result, actions });
                                if trapped_cmd {
                                    return Err(wasmtime::format_err!("v0.2 command trapped"));
                                }
                            }
                            V2Command::SuggestCommand {
                                handler_id,
                                sender,
                                request,
                                snapshot,
                                reply,
                            } => {
                                let _busy = BusyGuard::enter(&busy_loop);
                                let Some(func) = exports.handle_command_suggestion else {
                                    let _ = reply.send(V2SuggestionOutcome {
                                        result: Err("plugin does not export handle-command-suggestion".to_owned()),
                                        actions: Vec::new(),
                                    });
                                    continue;
                                };
                                let (sender_h, server_h, plugin_name) =
                                    accessor.with(|mut access| {
                                        let state = access.get();
                                        state.snapshot = snapshot;
                                        state.actions.clear();
                                        let s = push_v2_sender(state, sender);
                                        let srv = push_v2_server(state);
                                        (s, srv, state.plugin_name.clone())
                                    });
                                let req_v2 = V2SuggestionRequest {
                                    input: request.input,
                                    cursor: request.cursor,
                                    start: request.start,
                                    remaining: request.remaining,
                                };
                                let call = func
                                    .call_concurrent(accessor, (handler_id, sender_h, server_h, req_v2))
                                    .await;
                                let mut trapped_suggest = false;
                                let (result, actions) = accessor.with(|mut access| {
                                    let state = access.get();
                                    sync_permissions(state, &perms_loop);
                                    let actions = std::mem::take(&mut state.actions);
                                    let res = match call {
                                        Ok((suggestions,)) => {
                                            let mut values =
                                                Vec::with_capacity(suggestions.values.len());
                                            for item in suggestions.values {
                                                let tooltip = item
                                                    .tooltip
                                                    .and_then(|tc| take_v2_text(state, tc).ok())
                                                    .map(|t| t.to_nbt());
                                                values.push((item.value, tooltip));
                                            }
                                            Ok(PluginSuggestionResult {
                                                start: suggestions.start,
                                                values,
                                            })
                                        }
                                        Err(trap) => {
                                            trapped_suggest = true;
                                            let msg = format!(
                                                "[plugin:{plugin_name}] suggestion handler {handler_id} trapped: {trap:#}"
                                            );
                                            crate::log::error(&msg);
                                            Err(msg)
                                        }
                                    };
                                    (res, actions)
                                });
                                let _ = reply.send(V2SuggestionOutcome { result, actions });
                                if trapped_suggest {
                                    return Err(wasmtime::format_err!("v0.2 suggestion trapped"));
                                }
                            }
                            V2Command::SendIpc {
                                sender,
                                message,
                                snapshot,
                                reply,
                            } => {
                                let _busy = BusyGuard::enter(&busy_loop);
                                let Some(func) = exports.handle_ipc_message else {
                                    let plugin_name =
                                        accessor.with(|mut a| a.get().plugin_name.clone());
                                    reply.send(V2IpcOutcome {
                                        result: Err(format!(
                                            "plugin '{plugin_name}' does not export handle-ipc-message"
                                        )),
                                        actions: Vec::new(),
                                        trapped: false,
                                    });
                                    continue;
                                };
                                let plugin_name = accessor.with(|mut access| {
                                    let state = access.get();
                                    state.snapshot = snapshot;
                                    state.actions.clear();
                                    state.plugin_name.clone()
                                });
                                let call = func.call_concurrent(accessor, (sender, message)).await;
                                let actions = accessor.with(|mut access| {
                                    let state = access.get();
                                    sync_permissions(state, &perms_loop);
                                    std::mem::take(&mut state.actions)
                                });
                                let (outcome, trapped_ipc) = match call {
                                    Ok((res,)) => (
                                        V2IpcOutcome {
                                            result: res,
                                            actions,
                                            trapped: false,
                                        },
                                        false,
                                    ),
                                    Err(trap) => (
                                        V2IpcOutcome {
                                            result: Err(format!(
                                                "IPC handler on plugin '{plugin_name}' trapped: {trap:#}"
                                            )),
                                            actions,
                                            trapped: true,
                                        },
                                        true,
                                    ),
                                };
                                reply.send(outcome);
                                if trapped_ipc {
                                    return Err(wasmtime::format_err!("v0.2 IPC handler trapped"));
                                }
                            }
                            V2Command::Shutdown { snapshot, reply } => {
                                let _busy = BusyGuard::enter(&busy_loop);
                                let (ctx, name) = accessor.with(|mut access| {
                                    let state = access.get();
                                    state.snapshot = snapshot;
                                    state.actions.clear();
                                    (push_v2_context(state), state.plugin_name.clone())
                                });
                                let unload_call = tokio::time::timeout(
                                    SHUTDOWN_UNLOAD_TIMEOUT,
                                    exports.on_unload.call_concurrent(accessor, (ctx,)),
                                )
                                .await;
                                let ok_message = match unload_call {
                                    Ok(Ok((Ok(()),))) => None,
                                    Ok(Ok((Err(reason),))) => {
                                        Some(format!("[plugin:{name}] on-unload failed: {reason}"))
                                    }
                                    Ok(Err(trap)) => {
                                        Some(format!("[plugin:{name}] on-unload trapped: {trap:#}"))
                                    }
                                    Err(_) => Some(format!(
                                        "[plugin:{name}] on-unload timed out after {}ms",
                                        SHUTDOWN_UNLOAD_TIMEOUT.as_millis()
                                    )),
                                };
                                let (actions, captured_logs) = accessor.with(|mut access| {
                                    let state = access.get();
                                    let logs = state.captured_logs.clone().unwrap_or_default();
                                    (std::mem::take(&mut state.actions), logs)
                                });
                                let _ = captured_logs;
                                let _ = reply.send(V2ShutdownOutcome {
                                    ok_message,
                                    actions,
                                    #[cfg(test)]
                                    captured_logs,
                                });
                                break;
                            }
                        }
                    }

                    Ok(())
                })
                .await;

            match concurrent_res {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    let msg = format!("{err:#}");
                    if let Ok(mut g) = error_actor.lock() {
                        *g = Some(msg.clone());
                    }
                    trapped_actor.store(true, Ordering::Release);
                    let was_init = init_slot_actor
                        .lock()
                        .ok()
                        .is_some_and(|g| g.is_some());
                    send_init_once(&init_slot_actor, Err(err));
                    if !was_init {
                        crate::log::error(&format!("[plugin] v0.2 actor exited with error: {msg}"));
                    }
                }
                Err(err) => {
                    let msg = format!("{err:#}");
                    if let Ok(mut g) = error_actor.lock() {
                        *g = Some(msg.clone());
                    }
                    trapped_actor.store(true, Ordering::Release);
                    let was_init = init_slot_actor
                        .lock()
                        .ok()
                        .is_some_and(|g| g.is_some());
                    send_init_once(&init_slot_actor, Err(err));
                    if !was_init {
                        crate::log::error(&format!(
                            "[plugin] v0.2 concurrent runtime failed: {msg}"
                        ));
                    }
                }
            }
        });

        match recv_blocking(init_rx) {
            Some(Ok((meta, actions))) => {
                let handle = V2PluginHandle {
                    inner: Arc::new(V2HandleInner {
                        plugin_name: meta.name.clone(),
                        cmd_tx,
                        busy,
                        trapped,
                        last_trap_error,
                        permissions,
                        join_handle: StdMutex::new(Some(join_handle)),
                    }),
                };
                Ok((handle, meta, actions))
            }
            Some(Err(err)) => {
                join_handle.abort();
                Err(err)
            }
            None => {
                join_handle.abort();
                Err(wasmtime::format_err!(
                    "v0.2 plugin actor aborted before completing on-load"
                ))
            }
        }
    }
}
