#![forbid(unsafe_code)]

pub(crate) mod bindings;
pub mod bridge;
pub mod dynamic_event;
#[deny(clippy::all)]
mod host_block_entity;
mod host_boss_bar;
pub mod host_command;
mod host_context;
#[deny(clippy::all)]
mod host_display;
#[deny(clippy::all)]
mod host_entity;
pub(crate) mod host_gui;
mod host_inventory;
mod host_ipc;
pub(crate) mod host_item_stack;
mod host_logging;
pub(crate) mod host_media;
pub mod host_player;
mod host_scheduler;
mod host_scoreboard;
pub mod host_server;
pub mod host_text;
pub(crate) mod host_uuid;
pub mod host_world;
pub(crate) mod java_packets;
pub mod pumpkin_config;
pub mod state;
#[cfg(test)]
mod tests;
pub mod v2;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use calcite_nbt::Tag;
use wasmtime::component::{Component, Instance, InstancePre, Linker, Resource, TypedFunc};
use wasmtime::{Config, Engine, Store};

use bindings::generated::exports::pumpkin::plugin::metadata::PluginMetadata;
use bindings::generated::pumpkin::plugin::command::{
    CommandError as WitCommandError, CommandSender, CommandSuggestions, ConsumedArgs,
};
use bindings::generated::pumpkin::plugin::context::Context;
use bindings::generated::pumpkin::plugin::event::{Event, EventPriority, EventType};
use bindings::generated::pumpkin::plugin::permission::PermissionDefault;
use bindings::generated::pumpkin::plugin::server::Server;
use bridge::{CachedPermissionDefault, ClientCache};
use dynamic_event::{HandleEventExport, is_supported_event_type, priority_rank};
use host_scheduler::SchedulerTable;
use state::{HostAction, PluginCommandArgValue, PluginState, SenderSnapshot, ServerSnapshot};
use v2::actor::{V2ActorSpawnParams, V2PluginActor, V2PluginHandle};
use v2::bindings::{PluginAbi, detect_plugin_abi};

pub use bindings::generated::pumpkin::plugin::command::SuggestionRequest;
pub use bridge::{CommandExecutionRequest, CommandSuggestionRequest, HostBridge};
pub use dynamic_event::PluginEvent;
pub use host_command::{
    encode_command_tree_with_plugins, extract_consumed_args, register_spec_in_commands,
};

pub(crate) type SharedPlugin = Arc<Mutex<LoadedPlugin>>;
pub(crate) type IpcRouter = Arc<Mutex<HashMap<String, SharedPlugin>>>;

pub(crate) type LifecycleFunc = TypedFunc<(Resource<Context>,), (Result<(), String>,)>;
pub(crate) type HandleCommandFunc = TypedFunc<
    (
        u32,
        Resource<CommandSender>,
        Resource<Server>,
        Resource<ConsumedArgs>,
    ),
    (Result<i32, WitCommandError>,),
>;
pub(crate) type HandleSuggestionFunc = TypedFunc<
    (
        u32,
        Resource<CommandSender>,
        Resource<Server>,
        SuggestionRequest,
    ),
    (CommandSuggestions,),
>;
pub(crate) type HandleTaskFunc = TypedFunc<(u32, Resource<Server>), ()>;
pub(crate) type HandleIpcFunc = TypedFunc<(String, Vec<u8>), (Result<Vec<u8>, String>,)>;

pub(crate) struct PluginExports {
    init_plugin: TypedFunc<(), ()>,
    get_metadata: TypedFunc<(), (PluginMetadata,)>,
    on_load: LifecycleFunc,
    on_unload: LifecycleFunc,
    handle_event: HandleEventExport,
    handle_command: HandleCommandFunc,
    handle_command_suggestion: HandleSuggestionFunc,
    handle_task: HandleTaskFunc,
    pub(crate) handle_ipc_message: Option<HandleIpcFunc>,
}

impl PluginExports {
    fn from_instance(
        engine: &Engine,
        component: &Component,
        instance: &Instance,
        store: &mut Store<PluginState>,
        label: &str,
    ) -> wasmtime::Result<Self> {
        let metadata_iface_name = component
            .component_type()
            .exports(engine)
            .find_map(|(name, _)| {
                (name == "pumpkin:plugin/metadata"
                    || name.starts_with("pumpkin:plugin/metadata@0.1."))
                .then(|| name.to_owned())
            })
            .ok_or_else(|| wasmtime::format_err!("missing export `pumpkin:plugin/metadata`"))?;
        let metadata_iface = instance
            .get_export_index(&mut *store, None, &metadata_iface_name)
            .ok_or_else(|| wasmtime::format_err!("missing export `{metadata_iface_name}`"))?;
        let get_metadata_idx = instance
            .get_export_index(&mut *store, Some(&metadata_iface), "get-metadata")
            .ok_or_else(|| {
                wasmtime::format_err!("missing export `get-metadata` in `{metadata_iface_name}`")
            })?;

        let init_plugin = instance.get_typed_func::<(), ()>(&mut *store, "init-plugin")?;
        let get_metadata =
            instance.get_typed_func::<(), (PluginMetadata,)>(&mut *store, &get_metadata_idx)?;
        let on_load: LifecycleFunc = instance.get_typed_func(&mut *store, "on-load")?;
        let on_unload: LifecycleFunc = instance.get_typed_func(&mut *store, "on-unload")?;
        let handle_event = match instance
            .get_typed_func::<(u32, Resource<Server>, Event), (Event,)>(&mut *store, "handle-event")
        {
            Ok(func) => HandleEventExport::Typed(func),
            Err(err) => {
                let Some(dynamic) = instance.get_func(&mut *store, "handle-event") else {
                    return Err(err);
                };
                crate::log::warn(&format!(
                    "[plugin:{label}] handle-event ABI differs from vendored v0.1 WIT ({err:#}); using dynamic event dispatch"
                ));
                HandleEventExport::Dynamic(dynamic)
            }
        };
        let handle_command: HandleCommandFunc =
            instance.get_typed_func(&mut *store, "handle-command")?;
        let handle_command_suggestion: HandleSuggestionFunc =
            instance.get_typed_func(&mut *store, "handle-command-suggestion")?;
        let handle_task: HandleTaskFunc = instance.get_typed_func(&mut *store, "handle-task")?;
        let handle_ipc_message: Option<HandleIpcFunc> = instance
            .get_typed_func(&mut *store, "handle-ipc-message")
            .ok();

        Ok(Self {
            init_plugin,
            get_metadata,
            on_load,
            on_unload,
            handle_event,
            handle_command,
            handle_command_suggestion,
            handle_task,
            handle_ipc_message,
        })
    }
}

struct PluginRecovery {
    abi: PluginAbi,
    component: Component,
    instance_pre: InstancePre<PluginState>,
    label: String,
    host_data_dir: Option<PathBuf>,
    compat_dir: Option<PathBuf>,
    capture_logs: bool,
}

pub(crate) struct PluginRuntimeV1 {
    pub(crate) store: Store<PluginState>,
    pub(crate) exports: PluginExports,
}

pub(crate) enum PluginRuntime {
    V1(Box<PluginRuntimeV1>),
    V2(V2PluginHandle),
}

pub(crate) struct LoadedPlugin {
    pub name: String,
    pub version: String,
    pub metadata: PluginMetadata,
    pub(crate) runtime: Option<PluginRuntime>,
    pub(crate) unloaded: bool,
    recovery: Option<PluginRecovery>,
    #[cfg(test)]
    final_captured_logs: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInfo {
    pub name: String,
    pub version: String,
    pub authors: Vec<String>,
    pub description: String,
}

#[derive(Debug)]
pub enum PluginCommandError {
    InvalidConsumption(Option<String>),
    InvalidRequirement,
    PermissionDenied,
    CommandFailed(Tag),
}

#[derive(Debug)]
pub struct PluginSuggestionResult {
    pub start: u32,
    pub values: Vec<(String, Option<Tag>)>,
}

#[derive(Clone, Copy)]
struct RegisteredEventHandler {
    plugin_id: usize,
    handler_id: u32,
    priority: EventPriority,
    blocking: bool,
    order: u64,
}

struct LoadPluginOptions<'a> {
    label: &'a str,
    host_data_dir: Option<&'a Path>,
    compat_dir: Option<&'a Path>,
    bytes: &'a [u8],
    snapshot: ServerSnapshot,
    current_tick: u64,
    capture_logs: bool,
    register_ipc: bool,
}

pub struct PluginHost {
    engine: Engine,
    v2_runtime: OnceLock<tokio::runtime::Runtime>,
    plugins: Vec<SharedPlugin>,
    ipc_router: IpcRouter,
    scheduler: SchedulerTable,
    bridge: Option<HostBridge>,
    event_handlers: HashMap<EventType, Vec<RegisteredEventHandler>>,
    next_handler_order: u64,
    pending_recovery_actions: Vec<(usize, Vec<HostAction>)>,
}

fn ensure_v2_runtime(
    slot: &OnceLock<tokio::runtime::Runtime>,
) -> wasmtime::Result<&tokio::runtime::Runtime> {
    if let Some(rt) = slot.get() {
        return Ok(rt);
    }
    let built = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("magma-plugin-v2")
        .build()
        .map_err(|err| wasmtime::format_err!("failed to create WASI P3 runtime: {err}"))?;
    let _ = slot.set(built);
    slot.get()
        .ok_or_else(|| wasmtime::format_err!("failed to access initialized WASI P3 runtime"))
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        if let Ok(mut router) = self.ipc_router.lock() {
            router.clear();
        }
        for entry in self.plugins.drain(..) {
            if let Ok(mut guard) = entry.lock() {
                guard.unloaded = true;
                guard.runtime = None;
            }
        }
    }
}

impl PluginHost {
    pub fn new() -> wasmtime::Result<Self> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut config = Config::new();
        config.wasm_component_model(true);
        config.wasm_component_model_async(true);
        config.concurrency_support(true);
        let engine = Engine::new(&config)?;
        Ok(Self {
            engine,
            v2_runtime: OnceLock::new(),
            plugins: Vec::new(),
            ipc_router: IpcRouter::default(),
            scheduler: SchedulerTable::default(),
            bridge: None,
            event_handlers: HashMap::new(),
            next_handler_order: 0,
            pending_recovery_actions: Vec::new(),
        })
    }

    pub fn set_bridge(&mut self, bridge: Option<HostBridge>) {
        self.bridge.clone_from(&bridge);
        let mut v2_handles = Vec::new();
        for entry in &self.plugins {
            if let Ok(mut guard) = entry.lock() {
                match guard.runtime.as_mut() {
                    Some(PluginRuntime::V1(rt)) => {
                        rt.store.data_mut().bridge.clone_from(&bridge);
                    }
                    Some(PluginRuntime::V2(handle)) => v2_handles.push(handle.clone()),
                    None => {}
                }
            }
        }
        for handle in v2_handles {
            handle.set_bridge_blocking(bridge.clone());
        }
    }

    pub fn client_cache(&self) -> ClientCache {
        let active_plugins = self.active_plugins();
        let plugin_count = self.plugins.len();
        let subscribed_events: HashSet<EventType> = self
            .event_handlers
            .iter()
            .filter_map(|(&ty, handlers)| (!handlers.is_empty()).then_some(ty))
            .collect();
        let permissions = self
            .plugins
            .iter()
            .map(|entry| {
                entry
                    .lock()
                    .ok()
                    .and_then(|guard| match guard.runtime.as_ref()? {
                        PluginRuntime::V1(rt) => Some(
                            rt.store
                                .data()
                                .permissions
                                .iter()
                                .map(|(node, perm)| {
                                    let default = match perm.default {
                                        PermissionDefault::Allow => CachedPermissionDefault::Allow,
                                        PermissionDefault::Deny => CachedPermissionDefault::Deny,
                                        PermissionDefault::Op(level) => {
                                            CachedPermissionDefault::Op(
                                                host_server::permission_level_to_u8(level),
                                            )
                                        }
                                    };
                                    (node.clone(), default)
                                })
                                .collect(),
                        ),
                        PluginRuntime::V2(handle) => Some(handle.cached_permissions()),
                    })
                    .unwrap_or_default()
            })
            .collect();
        ClientCache {
            active_plugins,
            plugin_count,
            subscribed_events,
            has_scheduled_tasks: self.scheduler.has_tasks(),
            permissions,
        }
    }

    pub fn active_plugins(&self) -> Vec<PluginInfo> {
        self.plugins
            .iter()
            .filter_map(|entry| {
                let guard = entry.lock().ok()?;
                if guard.unloaded {
                    return None;
                }
                Some(PluginInfo {
                    name: guard.name.clone(),
                    version: guard.version.clone(),
                    authors: guard.metadata.authors.clone(),
                    description: guard.metadata.description.clone(),
                })
            })
            .collect()
    }

    pub fn load_dir(
        &mut self,
        dir: &Path,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        if !dir.exists() {
            match fs::create_dir_all(dir) {
                Ok(()) => {
                    crate::log::info(&format!("Created plugins directory {}", dir.display()));
                }
                Err(err) => {
                    crate::log::warn(&format!(
                        "Could not create plugins directory {}: {err}",
                        dir.display()
                    ));
                    return Vec::new();
                }
            }
        } else if !dir.is_dir() {
            crate::log::warn(&format!(
                "Plugins path {} exists and is not a directory",
                dir.display()
            ));
            return Vec::new();
        }
        let Ok(entries) = fs::read_dir(dir) else {
            crate::log::warn(&format!(
                "Could not read plugins directory {}",
                dir.display()
            ));
            return Vec::new();
        };
        let mut paths: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "wasm"))
            .collect();
        paths.sort();

        let compat_candidate = dir.join(state::COMPAT_DIR_NAME);
        let compat_dir = compat_candidate
            .is_dir()
            .then_some(compat_candidate.as_path());
        let mut collected = Vec::new();
        for path in paths {
            let label = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "plugin".to_owned());
            let data_dir_name = if label == state::COMPAT_DIR_NAME {
                "_compat_plugin"
            } else {
                label.as_str()
            };
            let host_data_dir = dir.join(data_dir_name);
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(err) => {
                    crate::log::error(&format!("Failed to read plugin {}: {err}", path.display()));
                    continue;
                }
            };
            match self.load_bytes_with_options(LoadPluginOptions {
                label: &label,
                host_data_dir: Some(&host_data_dir),
                compat_dir,
                bytes: &bytes,
                snapshot: snapshot.clone(),
                current_tick,
                capture_logs: false,
                register_ipc: true,
            }) {
                Ok((plugin_id, actions)) => collected.push((plugin_id, actions)),
                Err(err) => {
                    crate::log::error(&format!(
                        "Failed to load plugin {}: {err:#}",
                        path.display()
                    ));
                }
            }
        }
        collected
    }

    #[cfg(test)]
    pub fn load_bytes(
        &mut self,
        label: &str,
        host_data_dir: Option<&Path>,
        bytes: &[u8],
        snapshot: ServerSnapshot,
        current_tick: u64,
        capture_logs: bool,
    ) -> wasmtime::Result<(usize, Vec<HostAction>)> {
        self.load_bytes_with_options(LoadPluginOptions {
            label,
            host_data_dir,
            compat_dir: None,
            bytes,
            snapshot,
            current_tick,
            capture_logs,
            register_ipc: true,
        })
    }

    #[cfg(test)]
    pub(crate) fn load_bytes_without_ipc(
        &mut self,
        label: &str,
        host_data_dir: Option<&Path>,
        bytes: &[u8],
        snapshot: ServerSnapshot,
        current_tick: u64,
        capture_logs: bool,
    ) -> wasmtime::Result<(usize, Vec<HostAction>)> {
        self.load_bytes_with_options(LoadPluginOptions {
            label,
            host_data_dir,
            compat_dir: None,
            bytes,
            snapshot,
            current_tick,
            capture_logs,
            register_ipc: false,
        })
    }

    fn load_bytes_with_options(
        &mut self,
        opts: LoadPluginOptions<'_>,
    ) -> wasmtime::Result<(usize, Vec<HostAction>)> {
        use wasmtime::component::HasSelf;

        let component = Component::new(&self.engine, opts.bytes)?;
        let abi = detect_plugin_abi(&self.engine, &component);
        let mut linker: Linker<PluginState> = Linker::new(&self.engine);

        match abi {
            PluginAbi::V1 => {
                bindings::generated::pumpkin::plugin::logging::add_to_linker::<_, HasSelf<_>>(
                    &mut linker,
                    |state| state,
                )?;
                bindings::generated::pumpkin::plugin::context::add_to_linker::<_, HasSelf<_>>(
                    &mut linker,
                    |state| state,
                )?;
                host_server::register_server(&mut linker)?;
                bindings::generated::pumpkin::plugin::text::add_to_linker::<_, HasSelf<_>>(
                    &mut linker,
                    |state| state,
                )?;
                bindings::generated::pumpkin::plugin::scheduler::add_to_linker::<_, HasSelf<_>>(
                    &mut linker,
                    |state| state,
                )?;
                bindings::generated::pumpkin::plugin::command::add_to_linker::<_, HasSelf<_>>(
                    &mut linker,
                    |state| state,
                )?;
                host_world::register_world(&mut linker)?;
                host_block_entity::register_block_entity(&mut linker)?;
                host_display::register_display(&mut linker)?;
                host_player::register_player(&mut linker)?;
                java_packets::dynamic::register_send_packet(&mut linker)?;
                host_scoreboard::register_scoreboard(&mut linker)?;
                host_boss_bar::register_boss_bar(&mut linker)?;
                host_item_stack::register_item_stack(&mut linker)?;
                host_inventory::register_inventory(&mut linker)?;
                host_gui::register_gui(&mut linker)?;
                bindings::generated::pumpkin::plugin::uuid::add_to_linker::<_, HasSelf<_>>(
                    &mut linker,
                    |state| state,
                )?;
                if opts.register_ipc {
                    bindings::generated::pumpkin::plugin::ipc::add_to_linker::<_, HasSelf<_>>(
                        &mut linker,
                        |state| state,
                    )?;
                }

                bindings::register_trapped_resource_types(&mut linker)?;
                wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
                wasmtime_wasi_http::p2::add_only_http_to_linker_sync(&mut linker)?;
                bindings::define_unknown_imports_as_traps_preserving_wasi(
                    &mut linker,
                    &self.engine,
                    &component,
                    !opts.register_ipc,
                )?;

                let mut store = Store::new(
                    &self.engine,
                    PluginState::new_with_compat(
                        opts.label.to_owned(),
                        opts.host_data_dir,
                        opts.compat_dir,
                        opts.snapshot,
                        opts.capture_logs,
                        Arc::clone(&self.ipc_router),
                        self.bridge.clone(),
                    )?,
                );
                let instance_pre = linker.instantiate_pre(&component)?;
                let raw_instance = instance_pre.instantiate(&mut store)?;
                let exports = PluginExports::from_instance(
                    &self.engine,
                    &component,
                    &raw_instance,
                    &mut store,
                    opts.label,
                )?;

                exports.init_plugin.call(&mut store, ())?;
                let (metadata,) = exports.get_metadata.call(&mut store, ())?;
                let plugin_name = metadata.name.clone();
                let plugin_version = metadata.version.clone();
                store.data_mut().plugin_name.clone_from(&plugin_name);
                store
                    .data_mut()
                    .apply_wasi_permissions(opts.host_data_dir, &metadata.permissions)?;

                let ctx = store.data_mut().push_context();
                let (load_result,) = exports.on_load.call(&mut store, (ctx,))?;
                if let Err(reason) = load_result {
                    return Err(wasmtime::format_err!(
                        "plugin '{plugin_name}' v{plugin_version} on-load failed: {reason}"
                    ));
                }

                crate::log::info(&format!("Loaded plugin {plugin_name} v{plugin_version}"));
                let raw_actions = std::mem::take(&mut store.data_mut().actions);
                let router_key = plugin_name.clone();
                let shared = Arc::new(Mutex::new(LoadedPlugin {
                    name: plugin_name,
                    version: plugin_version,
                    metadata,
                    runtime: Some(PluginRuntime::V1(Box::new(PluginRuntimeV1 {
                        store,
                        exports,
                    }))),
                    unloaded: false,
                    recovery: Some(PluginRecovery {
                        abi: PluginAbi::V1,
                        component,
                        instance_pre,
                        label: opts.label.to_owned(),
                        host_data_dir: opts.host_data_dir.map(Path::to_path_buf),
                        compat_dir: opts.compat_dir.map(Path::to_path_buf),
                        capture_logs: opts.capture_logs,
                    }),
                    #[cfg(test)]
                    final_captured_logs: Vec::new(),
                }));
                let plugin_id = self.plugins.len();
                self.plugins.push(Arc::clone(&shared));
                if let Ok(mut router) = self.ipc_router.lock() {
                    router.insert(router_key, shared);
                }
                let remaining =
                    self.consume_host_actions(plugin_id, raw_actions, opts.current_tick);
                Ok((plugin_id, remaining))
            }
            PluginAbi::V2 => {
                wasmtime_wasi::p3::add_to_linker(&mut linker)?;
                wasmtime_wasi_http::p3::add_to_linker(&mut linker)?;
                let pre_registered = v2::bindings::register_trapped_resource_types_v2(&mut linker)?;
                v2::host_core::register_core_v2(&mut linker, opts.register_ipc)?;
                v2::host_command::register_command_v2(&mut linker)?;
                v2::host_server::register_server_v2(&mut linker)?;
                v2::host_player::register_player_v2(&mut linker)?;
                v2::host_event::register_event_v2(&mut linker)?;
                v2::bindings::define_unknown_imports_as_traps_v2(
                    &mut linker,
                    &self.engine,
                    &component,
                    &pre_registered,
                    !opts.register_ipc,
                )?;

                let instance_pre = linker.instantiate_pre(&component)?;
                let runtime = ensure_v2_runtime(&self.v2_runtime)?;
                let (handle, metadata, raw_actions) = V2PluginActor::spawn(
                    runtime,
                    V2ActorSpawnParams {
                        instance_pre: instance_pre.clone(),
                        engine: self.engine.clone(),
                        component: component.clone(),
                        label: opts.label.to_owned(),
                        host_data_dir: opts.host_data_dir.map(Path::to_path_buf),
                        compat_dir: opts.compat_dir.map(Path::to_path_buf),
                        snapshot: opts.snapshot,
                        capture_logs: opts.capture_logs,
                        prev_logs: None,
                        ipc_router: Arc::clone(&self.ipc_router),
                        bridge: self.bridge.clone(),
                    },
                )?;
                let plugin_name = metadata.name.clone();
                let plugin_version = metadata.version.clone();
                crate::log::info(&format!(
                    "Loaded plugin {plugin_name} v{plugin_version} (WASI P3 / pumpkin:plugin@0.2)"
                ));
                let router_key = plugin_name.clone();
                let shared = Arc::new(Mutex::new(LoadedPlugin {
                    name: plugin_name,
                    version: plugin_version,
                    metadata,
                    runtime: Some(PluginRuntime::V2(handle)),
                    unloaded: false,
                    recovery: Some(PluginRecovery {
                        abi: PluginAbi::V2,
                        component,
                        instance_pre,
                        label: opts.label.to_owned(),
                        host_data_dir: opts.host_data_dir.map(Path::to_path_buf),
                        compat_dir: opts.compat_dir.map(Path::to_path_buf),
                        capture_logs: opts.capture_logs,
                    }),
                    #[cfg(test)]
                    final_captured_logs: Vec::new(),
                }));
                let plugin_id = self.plugins.len();
                self.plugins.push(Arc::clone(&shared));
                if let Ok(mut router) = self.ipc_router.lock() {
                    router.insert(router_key, shared);
                }
                let remaining =
                    self.consume_host_actions(plugin_id, raw_actions, opts.current_tick);
                Ok((plugin_id, remaining))
            }
        }
    }

    pub fn unload_all(
        &mut self,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        let mut all_actions = Vec::new();
        for plugin_id in 0..self.plugins.len() {
            let entry = Arc::clone(&self.plugins[plugin_id]);
            enum UnloadKind {
                V1(String, Vec<HostAction>),
                V2(String, String, V2PluginHandle),
            }
            let kind = (|| {
                let mut guard = entry.lock().ok()?;
                if guard.unloaded {
                    return None;
                }
                guard.unloaded = true;
                let name = guard.name.clone();
                let version = guard.version.clone();
                match guard.runtime.take()? {
                    PluginRuntime::V1(mut rt) => {
                        rt.store.data_mut().snapshot = snapshot.clone();
                        rt.store.data_mut().actions.clear();
                        let ctx = rt.store.data_mut().push_context();
                        match rt.exports.on_unload.call(&mut rt.store, (ctx,)) {
                            Ok((Ok(()),)) => {
                                crate::log::info(&format!("Unloaded plugin {name} v{version}"));
                            }
                            Ok((Err(reason),)) => {
                                crate::log::error(&format!(
                                    "[plugin:{name}] on-unload failed: {reason}"
                                ));
                            }
                            Err(trap) => {
                                crate::log::error(&format!(
                                    "[plugin:{name}] on-unload trapped: {trap:#}"
                                ));
                            }
                        }
                        let actions = std::mem::take(&mut rt.store.data_mut().actions);
                        #[cfg(test)]
                        {
                            guard.final_captured_logs =
                                rt.store.data().captured_logs.clone().unwrap_or_default();
                        }
                        Some(UnloadKind::V1(name, actions))
                    }
                    PluginRuntime::V2(handle) => Some(UnloadKind::V2(name, version, handle)),
                }
            })();

            let Some(kind) = kind else {
                continue;
            };
            let (name, raw_actions) = match kind {
                UnloadKind::V1(name, actions) => (name, actions),
                UnloadKind::V2(name, version, handle) => {
                    let outcome = handle.shutdown_blocking(snapshot);
                    if let Some(msg) = outcome.ok_message {
                        crate::log::error(&msg);
                    } else {
                        crate::log::info(&format!("Unloaded plugin {name} v{version}"));
                    }
                    #[cfg(test)]
                    if let Ok(mut guard) = entry.lock() {
                        guard.final_captured_logs = outcome.captured_logs;
                    }
                    (name, outcome.actions)
                }
            };
            self.remove_plugin_handlers(plugin_id);
            self.scheduler.remove_plugin(plugin_id);
            if let Ok(mut router) = self.ipc_router.lock() {
                router.remove(&name);
            }
            let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
            if !remaining.is_empty() {
                all_actions.push((plugin_id, remaining));
            }
        }
        all_actions
    }

    pub fn dispatch_event(
        &mut self,
        event: &mut PluginEvent,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        let event_type = event.event_type();
        let Some(handlers) = self.event_handlers.get(&event_type).cloned() else {
            return Vec::new();
        };
        if handlers.is_empty() {
            return Vec::new();
        }

        let mut all_actions = Vec::new();
        for handler in handlers {
            let Some(entry) = self.plugins.get(handler.plugin_id).cloned() else {
                continue;
            };
            enum DispatchStep {
                V1(Vec<HostAction>, bool),
                V2(String, V2PluginHandle),
            }
            let Some(step) = (|| {
                let mut guard = entry.lock().ok()?;
                if guard.unloaded {
                    return None;
                }
                let plugin_name = guard.name.clone();
                match guard.runtime.as_mut()? {
                    PluginRuntime::V1(rt) => {
                        rt.store.data_mut().snapshot = snapshot.clone();
                        let server = rt.store.data_mut().push_server();
                        let mut trapped = false;
                        if let Err(trap) = rt.exports.handle_event.call_event(
                            &mut rt.store,
                            handler.handler_id,
                            server,
                            event,
                            handler.blocking,
                            &plugin_name,
                        ) {
                            crate::log::error(&format!(
                                "[plugin:{plugin_name}] event handler {} ({event_type:?}) trapped (disabling plugin): {trap:#}",
                                handler.handler_id
                            ));
                            trapped = true;
                        }
                        Some(DispatchStep::V1(
                            std::mem::take(&mut rt.store.data_mut().actions),
                            trapped,
                        ))
                    }
                    PluginRuntime::V2(handle) => {
                        Some(DispatchStep::V2(plugin_name, handle.clone()))
                    }
                }
            })() else {
                continue;
            };

            let (raw_actions, trapped) = match step {
                DispatchStep::V1(actions, trapped) => (actions, trapped),
                DispatchStep::V2(plugin_name, handle) => {
                    let outcome = handle.dispatch_event_blocking(
                        handler.handler_id,
                        event.clone(),
                        handler.blocking,
                        snapshot.clone(),
                    );
                    if let Some(msg) = &outcome.trapped {
                        crate::log::error(&format!(
                            "[plugin:{plugin_name}] event handler {} ({event_type:?}) trapped (disabling plugin): {msg}",
                            handler.handler_id
                        ));
                        (outcome.actions, true)
                    } else {
                        if handler.blocking
                            && let Some(updated) = outcome.event
                        {
                            *event = updated;
                        }
                        (outcome.actions, false)
                    }
                }
            };

            let remaining = self.consume_host_actions(handler.plugin_id, raw_actions, current_tick);
            if trapped {
                self.disable_trapped_plugin(handler.plugin_id);
            }
            if !remaining.is_empty() {
                all_actions.push((handler.plugin_id, remaining));
            }
        }
        all_actions
    }

    #[cfg(test)]
    pub fn dispatch_tick_start(
        &mut self,
        tick: i32,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        let mut event = PluginEvent::ServerTickStart { tick };
        self.dispatch_event(&mut event, snapshot, current_tick)
    }

    #[cfg(test)]
    pub fn dispatch_tick_end(
        &mut self,
        tick: i32,
        duration_nanos: i64,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        let mut event = PluginEvent::ServerTickEnd {
            tick,
            duration_nanos,
        };
        self.dispatch_event(&mut event, snapshot, current_tick)
    }

    pub fn drain_due_tasks(&mut self, current_tick: u64) -> Vec<(usize, u32)> {
        self.scheduler.drain_due(current_tick)
    }

    pub fn run_task(
        &mut self,
        plugin_id: usize,
        task_id: u32,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<HostAction> {
        let Some(handler_id) = self.scheduler.take_handler_for(plugin_id, task_id) else {
            return Vec::new();
        };
        let Some(entry) = self.plugins.get(plugin_id).cloned() else {
            return Vec::new();
        };
        enum TaskStep {
            V1(Vec<HostAction>, bool),
            V2(String, V2PluginHandle),
        }
        let Some(step) = (|| {
            let mut guard = entry.lock().ok()?;
            if guard.unloaded {
                return None;
            }
            let plugin_name = guard.name.clone();
            match guard.runtime.as_mut()? {
                PluginRuntime::V1(rt) => {
                    rt.store.data_mut().snapshot = snapshot.clone();
                    let server = rt.store.data_mut().push_server();
                    let mut trapped = false;
                    if let Err(trap) = rt
                        .exports
                        .handle_task
                        .call(&mut rt.store, (handler_id, server))
                    {
                        crate::log::error(&format!(
                            "[plugin:{plugin_name}] task {task_id} (handler {handler_id}) trapped (disabling plugin): {trap:#}"
                        ));
                        trapped = true;
                    }
                    Some(TaskStep::V1(
                        std::mem::take(&mut rt.store.data_mut().actions),
                        trapped,
                    ))
                }
                PluginRuntime::V2(handle) => Some(TaskStep::V2(plugin_name, handle.clone())),
            }
        })() else {
            return Vec::new();
        };
        let (raw_actions, trapped) = match step {
            TaskStep::V1(actions, trapped) => (actions, trapped),
            TaskStep::V2(plugin_name, handle) => {
                let outcome = handle.run_task_blocking(handler_id, snapshot.clone());
                if let Some(msg) = &outcome.trapped {
                    crate::log::error(&format!(
                        "[plugin:{plugin_name}] task {task_id} (handler {handler_id}) trapped (disabling plugin): {msg}"
                    ));
                    (outcome.actions, true)
                } else {
                    (outcome.actions, false)
                }
            }
        };
        let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
        if trapped {
            self.disable_trapped_plugin(plugin_id);
        }
        remaining
    }

    #[cfg(test)]
    pub fn cancel_task(&mut self, plugin_id: usize, task_id: u32) {
        self.scheduler.cancel(plugin_id, task_id);
    }

    pub fn take_recovery_actions(&mut self) -> Vec<(usize, Vec<HostAction>)> {
        std::mem::take(&mut self.pending_recovery_actions)
    }

    pub fn execute_command(
        &mut self,
        req: CommandExecutionRequest,
    ) -> Result<(Result<i32, PluginCommandError>, Vec<HostAction>), String> {
        let CommandExecutionRequest {
            plugin_id,
            command_id,
            sender,
            args,
            snapshot,
            current_tick,
        } = req;
        let Some(entry) = self.plugins.get(plugin_id).cloned() else {
            return Err(format!("unknown plugin id {plugin_id}"));
        };
        let snapshot_for_recovery = snapshot.clone();
        enum ExecStep {
            V1(
                Result<Result<i32, PluginCommandError>, String>,
                Vec<HostAction>,
            ),
            V2 {
                handle: V2PluginHandle,
                sender: SenderSnapshot,
                args: HashMap<String, PluginCommandArgValue>,
            },
        }
        let step = {
            let mut guard = entry
                .lock()
                .map_err(|_| format!("plugin id {plugin_id} lock poisoned"))?;
            if guard.unloaded {
                return Err(format!("plugin '{}' is unloaded", guard.name));
            }
            let plugin_name = guard.name.clone();
            match guard
                .runtime
                .as_mut()
                .ok_or_else(|| format!("plugin '{plugin_name}' is unloaded"))?
            {
                PluginRuntime::V1(rt) => {
                    rt.store.data_mut().snapshot = snapshot;
                    let sender_handle = rt.store.data_mut().push_sender(sender);
                    let server_handle = rt.store.data_mut().push_server();
                    let args_handle = rt.store.data_mut().push_consumed_args(args);
                    let call = rt.exports.handle_command.call(
                        &mut rt.store,
                        (command_id, sender_handle, server_handle, args_handle),
                    );
                    let raw_actions = std::mem::take(&mut rt.store.data_mut().actions);
                    let outcome = match call {
                        Ok((Ok(code),)) => Ok(Ok(code)),
                        Ok((Err(WitCommandError::InvalidConsumption(msg)),)) => {
                            Ok(Err(PluginCommandError::InvalidConsumption(msg)))
                        }
                        Ok((Err(WitCommandError::InvalidRequirement),)) => {
                            Ok(Err(PluginCommandError::InvalidRequirement))
                        }
                        Ok((Err(WitCommandError::PermissionDenied),)) => {
                            Ok(Err(PluginCommandError::PermissionDenied))
                        }
                        Ok((Err(WitCommandError::CommandFailed(tc)),)) => {
                            let tag = rt
                                .store
                                .data_mut()
                                .take_text(tc)
                                .map(|text| text.to_nbt())
                                .unwrap_or_else(|_| Tag::String("command failed".to_owned()));
                            Ok(Err(PluginCommandError::CommandFailed(tag)))
                        }
                        Err(trap) => {
                            let msg = format!(
                                "[plugin:{plugin_name}] command {command_id} trapped: {trap:#}"
                            );
                            crate::log::error(&msg);
                            Err(msg)
                        }
                    };
                    ExecStep::V1(outcome, raw_actions)
                }
                PluginRuntime::V2(handle) => ExecStep::V2 {
                    handle: handle.clone(),
                    sender,
                    args,
                },
            }
        };
        let (outcome, raw_actions) = match step {
            ExecStep::V1(outcome, raw_actions) => (outcome, raw_actions),
            ExecStep::V2 {
                handle,
                sender,
                args,
            } => {
                let res = handle.execute_command_blocking(
                    command_id,
                    sender,
                    args,
                    snapshot_for_recovery.clone(),
                );
                (res.result, res.actions)
            }
        };
        let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
        if outcome.is_err()
            && let Some(recovered) =
                self.recover_trapped_plugin(plugin_id, &snapshot_for_recovery, current_tick)
            && !recovered.is_empty()
        {
            self.pending_recovery_actions.push((plugin_id, recovered));
        }
        outcome.map(|res| (res, remaining))
    }

    pub fn suggest_command(
        &mut self,
        req: CommandSuggestionRequest,
    ) -> Result<(PluginSuggestionResult, Vec<HostAction>), String> {
        let CommandSuggestionRequest {
            plugin_id,
            handler_id,
            sender,
            request,
            snapshot,
            current_tick,
        } = req;
        let Some(entry) = self.plugins.get(plugin_id).cloned() else {
            return Err(format!("unknown plugin id {plugin_id}"));
        };
        let snapshot_for_recovery = snapshot.clone();
        enum SuggestStep {
            V1(Result<PluginSuggestionResult, String>, Vec<HostAction>),
            V2 {
                handle: V2PluginHandle,
                sender: SenderSnapshot,
                request: SuggestionRequest,
            },
        }
        let step = {
            let mut guard = entry
                .lock()
                .map_err(|_| format!("plugin id {plugin_id} lock poisoned"))?;
            if guard.unloaded {
                return Err(format!("plugin '{}' is unloaded", guard.name));
            }
            let plugin_name = guard.name.clone();
            match guard
                .runtime
                .as_mut()
                .ok_or_else(|| format!("plugin '{plugin_name}' is unloaded"))?
            {
                PluginRuntime::V1(rt) => {
                    rt.store.data_mut().snapshot = snapshot;
                    let sender_handle = rt.store.data_mut().push_sender(sender);
                    let server_handle = rt.store.data_mut().push_server();
                    let call = rt.exports.handle_command_suggestion.call(
                        &mut rt.store,
                        (handler_id, sender_handle, server_handle, request),
                    );
                    let raw_actions = std::mem::take(&mut rt.store.data_mut().actions);
                    let result = match call {
                        Ok((suggestions,)) => {
                            let mut values = Vec::with_capacity(suggestions.values.len());
                            for item in suggestions.values {
                                let tooltip = item
                                    .tooltip
                                    .and_then(|handle| rt.store.data_mut().take_text(handle).ok())
                                    .map(|text| text.to_nbt());
                                values.push((item.value, tooltip));
                            }
                            Ok(PluginSuggestionResult {
                                start: suggestions.start,
                                values,
                            })
                        }
                        Err(trap) => {
                            let msg = format!(
                                "[plugin:{plugin_name}] suggestion handler {handler_id} trapped: {trap:#}"
                            );
                            crate::log::error(&msg);
                            Err(msg)
                        }
                    };
                    SuggestStep::V1(result, raw_actions)
                }
                PluginRuntime::V2(handle) => SuggestStep::V2 {
                    handle: handle.clone(),
                    sender,
                    request,
                },
            }
        };
        let (result, raw_actions) = match step {
            SuggestStep::V1(result, raw_actions) => (result, raw_actions),
            SuggestStep::V2 {
                handle,
                sender,
                request,
            } => {
                let res = handle.suggest_command_blocking(
                    handler_id,
                    sender,
                    request,
                    snapshot_for_recovery.clone(),
                );
                (res.result, res.actions)
            }
        };
        let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
        if result.is_err()
            && let Some(recovered) =
                self.recover_trapped_plugin(plugin_id, &snapshot_for_recovery, current_tick)
            && !recovered.is_empty()
        {
            self.pending_recovery_actions.push((plugin_id, recovered));
        }
        result.map(|res| (res, remaining))
    }

    fn recover_trapped_plugin(
        &mut self,
        plugin_id: usize,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Option<Vec<HostAction>> {
        self.remove_plugin_handlers(plugin_id);
        self.scheduler.remove_plugin(plugin_id);
        let entry = self.plugins.get(plugin_id).cloned()?;
        let outcome: wasmtime::Result<(String, Vec<HostAction>)> = (|| {
            let (
                old_runtime,
                abi,
                component,
                instance_pre,
                label,
                host_data_dir,
                compat_dir,
                capture_logs,
            ) = {
                let mut guard = entry
                    .lock()
                    .map_err(|_| wasmtime::format_err!("plugin id {plugin_id} lock poisoned"))?;
                guard.unloaded = true;
                let old_runtime = guard.runtime.take();
                let rec = guard
                    .recovery
                    .as_ref()
                    .ok_or_else(|| wasmtime::format_err!("missing plugin recovery descriptor"))?;
                (
                    old_runtime,
                    rec.abi,
                    rec.component.clone(),
                    rec.instance_pre.clone(),
                    rec.label.clone(),
                    rec.host_data_dir.clone(),
                    rec.compat_dir.clone(),
                    rec.capture_logs,
                )
            };

            let prev_logs = match old_runtime {
                Some(PluginRuntime::V1(mut rt)) => rt.store.data_mut().captured_logs.take(),
                Some(PluginRuntime::V2(handle)) => {
                    let logs = if !handle.is_trapped() {
                        Some(handle.captured_logs_blocking())
                    } else {
                        None
                    };
                    handle.abort_task();
                    logs
                }
                None => None,
            };

            match abi {
                PluginAbi::V1 => {
                    let mut store = Store::new(
                        &self.engine,
                        PluginState::new_with_compat(
                            label.clone(),
                            host_data_dir.as_deref(),
                            compat_dir.as_deref(),
                            snapshot.clone(),
                            capture_logs,
                            Arc::clone(&self.ipc_router),
                            self.bridge.clone(),
                        )?,
                    );
                    if let Some(logs) = prev_logs {
                        store.data_mut().captured_logs = Some(logs);
                    }
                    let raw_instance = instance_pre.instantiate(&mut store)?;
                    let exports = PluginExports::from_instance(
                        &self.engine,
                        &component,
                        &raw_instance,
                        &mut store,
                        &label,
                    )?;
                    exports.init_plugin.call(&mut store, ())?;
                    let (metadata,) = exports.get_metadata.call(&mut store, ())?;
                    let plugin_name = metadata.name.clone();
                    let plugin_version = metadata.version.clone();
                    store.data_mut().plugin_name.clone_from(&plugin_name);
                    store
                        .data_mut()
                        .apply_wasi_permissions(host_data_dir.as_deref(), &metadata.permissions)?;
                    let ctx = store.data_mut().push_context();
                    let (load_result,) = exports.on_load.call(&mut store, (ctx,))?;
                    if let Err(reason) = load_result {
                        wasmtime::bail!(
                            "plugin '{plugin_name}' v{plugin_version} on-load failed during recovery: {reason}"
                        );
                    }
                    let raw_actions = std::mem::take(&mut store.data_mut().actions);
                    let mut guard = entry.lock().map_err(|_| {
                        wasmtime::format_err!("plugin id {plugin_id} lock poisoned")
                    })?;
                    guard.name.clone_from(&plugin_name);
                    guard.version = plugin_version;
                    guard.metadata = metadata;
                    guard.runtime = Some(PluginRuntime::V1(Box::new(PluginRuntimeV1 {
                        store,
                        exports,
                    })));
                    guard.unloaded = false;
                    Ok((plugin_name, raw_actions))
                }
                PluginAbi::V2 => {
                    let runtime = ensure_v2_runtime(&self.v2_runtime)?;
                    let (handle, metadata, raw_actions) = V2PluginActor::spawn(
                        runtime,
                        V2ActorSpawnParams {
                            instance_pre,
                            engine: self.engine.clone(),
                            component,
                            label,
                            host_data_dir,
                            compat_dir,
                            snapshot: snapshot.clone(),
                            capture_logs,
                            prev_logs,
                            ipc_router: Arc::clone(&self.ipc_router),
                            bridge: self.bridge.clone(),
                        },
                    )?;
                    let plugin_name = metadata.name.clone();
                    let plugin_version = metadata.version.clone();
                    let mut guard = entry.lock().map_err(|_| {
                        wasmtime::format_err!("plugin id {plugin_id} lock poisoned")
                    })?;
                    guard.name.clone_from(&plugin_name);
                    guard.version = plugin_version;
                    guard.metadata = metadata;
                    guard.runtime = Some(PluginRuntime::V2(handle));
                    guard.unloaded = false;
                    Ok((plugin_name, raw_actions))
                }
            }
        })();

        match outcome {
            Ok((plugin_name, raw_actions)) => {
                crate::log::warn(&format!(
                    "[plugin:{plugin_name}] recovered plugin instance after command trap"
                ));
                if let Ok(mut router) = self.ipc_router.lock() {
                    router.insert(plugin_name, entry);
                }
                Some(self.consume_host_actions(plugin_id, raw_actions, current_tick))
            }
            Err(err) => {
                crate::log::error(&format!(
                    "[plugin_id:{plugin_id}] failed to recover after command trap (disabling plugin): {err:#}"
                ));
                self.disable_trapped_plugin(plugin_id);
                None
            }
        }
    }

    fn remove_plugin_handlers(&mut self, plugin_id: usize) {
        self.event_handlers.retain(|_, list| {
            list.retain(|entry| entry.plugin_id != plugin_id);
            !list.is_empty()
        });
    }

    fn disable_trapped_plugin(&mut self, plugin_id: usize) {
        let name = if let Some(entry) = self.plugins.get(plugin_id)
            && let Ok(mut guard) = entry.lock()
        {
            guard.unloaded = true;
            guard.runtime = None;
            Some(guard.name.clone())
        } else {
            None
        };
        if let Some(name) = name
            && let Ok(mut router) = self.ipc_router.lock()
        {
            router.remove(&name);
        }
        self.remove_plugin_handlers(plugin_id);
        self.scheduler.remove_plugin(plugin_id);
    }

    #[cfg(test)]
    pub(crate) fn disable_for_test(&mut self, plugin_id: usize) {
        self.disable_trapped_plugin(plugin_id);
    }

    fn consume_host_actions(
        &mut self,
        plugin_id: usize,
        raw_actions: Vec<HostAction>,
        current_tick: u64,
    ) -> Vec<HostAction> {
        let mut remaining = Vec::new();
        let mut ignored_events: HashMap<usize, Vec<EventType>> = HashMap::new();
        for action in raw_actions {
            match action {
                HostAction::RegisterEvent {
                    handler_id,
                    event_type,
                    priority,
                    blocking,
                } => {
                    if is_supported_event_type(event_type) {
                        let order = self.next_handler_order;
                        self.next_handler_order += 1;
                        let list = self.event_handlers.entry(event_type).or_default();
                        list.push(RegisteredEventHandler {
                            plugin_id,
                            handler_id,
                            priority,
                            blocking,
                            order,
                        });
                        list.sort_by_key(|h| (priority_rank(h.priority), h.order));
                    } else {
                        ignored_events
                            .entry(plugin_id)
                            .or_default()
                            .push(event_type);
                    }
                }
                HostAction::ScheduleTask {
                    task_id,
                    handler_id,
                    delay_ticks,
                    period_ticks,
                } => {
                    self.scheduler.schedule(
                        plugin_id,
                        task_id,
                        handler_id,
                        current_tick,
                        delay_ticks,
                        period_ticks,
                    );
                }
                HostAction::CancelTask(task_id) => {
                    self.scheduler.cancel(plugin_id, task_id);
                }
                other => remaining.push(other),
            }
        }
        for (ignored_plugin_id, event_types) in ignored_events {
            if let Some(entry) = self.plugins.get(ignored_plugin_id)
                && let Ok(guard) = entry.lock()
            {
                let preview = event_types
                    .iter()
                    .take(5)
                    .map(|ty| format!("{ty:?}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let suffix = if event_types.len() > 5 {
                    format!(", +{} more", event_types.len() - 5)
                } else {
                    String::new()
                };
                crate::log::warn(&format!(
                    "[plugin:{}] ignoring {} unsupported event type(s): [{preview}{suffix}]",
                    guard.name,
                    event_types.len(),
                ));
            }
        }
        remaining
    }

    #[cfg(test)]
    pub(crate) fn register_test_event_handler(
        &mut self,
        plugin_id: usize,
        handler_id: u32,
        event_type: EventType,
        priority: EventPriority,
        blocking: bool,
    ) {
        let order = self.next_handler_order;
        self.next_handler_order += 1;
        let list = self.event_handlers.entry(event_type).or_default();
        list.push(RegisteredEventHandler {
            plugin_id,
            handler_id,
            priority,
            blocking,
            order,
        });
        list.sort_by_key(|h| (priority_rank(h.priority), h.order));
    }

    #[cfg(test)]
    pub(crate) fn plugin_metadata(
        &self,
        plugin_id: usize,
    ) -> Option<(String, String, PluginMetadata)> {
        let entry = self.plugins.get(plugin_id)?;
        let guard = entry.lock().ok()?;
        Some((
            guard.name.clone(),
            guard.version.clone(),
            guard.metadata.clone(),
        ))
    }

    #[cfg(test)]
    pub(crate) fn captured_logs(&self, plugin_id: usize) -> Vec<(String, String)> {
        enum LogsTarget {
            V1(Vec<(String, String)>),
            V2(V2PluginHandle),
        }
        let target = self
            .plugins
            .get(plugin_id)
            .and_then(|entry| entry.lock().ok())
            .map(|guard| match &guard.runtime {
                Some(PluginRuntime::V1(rt)) => {
                    LogsTarget::V1(rt.store.data().captured_logs.clone().unwrap_or_default())
                }
                Some(PluginRuntime::V2(handle)) => LogsTarget::V2(handle.clone()),
                None => LogsTarget::V1(guard.final_captured_logs.clone()),
            });
        match target {
            Some(LogsTarget::V1(logs)) => logs,
            Some(LogsTarget::V2(handle)) => handle.captured_logs_blocking(),
            None => Vec::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn is_task_scheduled(&self, plugin_id: usize, task_id: u32) -> bool {
        self.scheduler.is_scheduled(plugin_id, task_id)
    }

    #[cfg(test)]
    pub(crate) fn force_dynamic_handle_event(&mut self, plugin_id: usize) {
        if let Some(entry) = self.plugins.get(plugin_id)
            && let Ok(mut guard) = entry.lock()
            && let Some(PluginRuntime::V1(rt)) = guard.runtime.as_mut()
            && let HandleEventExport::Typed(typed) = &rt.exports.handle_event
        {
            rt.exports.handle_event = HandleEventExport::Dynamic(*typed.func());
        }
    }

    #[cfg(test)]
    pub(crate) fn ipc_router(&self) -> IpcRouter {
        Arc::clone(&self.ipc_router)
    }

    #[cfg(test)]
    pub(crate) fn shared_plugin(&self, plugin_id: usize) -> Option<SharedPlugin> {
        self.plugins.get(plugin_id).cloned()
    }
}
