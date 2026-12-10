mod bindings;
pub mod host_command;
mod host_context;
mod host_ipc;
mod host_logging;
mod host_scheduler;
pub mod host_server;
pub mod host_text;
pub mod state;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use calcite_nbt::Tag;
use wasmtime::component::{Component, Func, HasSelf, Instance, Linker, Resource, TypedFunc, Val};
use wasmtime::{Config, Engine, Store};

use bindings::generated::exports::pumpkin::plugin::metadata::PluginMetadata;
use bindings::generated::pumpkin::plugin::command::{
    CommandError as WitCommandError, CommandSender, CommandSuggestions, ConsumedArgs,
};
use bindings::generated::pumpkin::plugin::context::Context;
use bindings::generated::pumpkin::plugin::event::{
    Event, ServerTickEndEventData, ServerTickStartEventData,
};
use bindings::generated::pumpkin::plugin::server::Server;
use host_scheduler::SchedulerTable;
use state::{HostAction, PluginCommandArgValue, PluginState, SenderSnapshot, ServerSnapshot};

pub use bindings::generated::pumpkin::plugin::command::SuggestionRequest;
pub use host_command::{
    encode_command_tree_with_plugins, extract_consumed_args, register_spec_in_commands,
};

pub(crate) type SharedPlugin = Arc<Mutex<LoadedPlugin>>;
pub(crate) type IpcRouter = Arc<Mutex<HashMap<String, SharedPlugin>>>;

pub(crate) type LifecycleFunc = TypedFunc<(Resource<Context>,), (Result<(), String>,)>;
pub(crate) type HandleEventTypedFunc = TypedFunc<(u32, Resource<Server>, Event), (Event,)>;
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

pub(crate) enum HandleEventExport {
    Typed(HandleEventTypedFunc),
    Dynamic(Func),
}

impl HandleEventExport {
    fn call_tick_start(
        &self,
        store: &mut Store<PluginState>,
        handler_id: u32,
        server: Resource<Server>,
        tick: i32,
    ) -> wasmtime::Result<()> {
        match self {
            Self::Typed(func) => {
                let event = Event::ServerTickStartEvent(ServerTickStartEventData { tick });
                let _ = func.call(&mut *store, (handler_id, server, event))?;
                Ok(())
            }
            Self::Dynamic(func) => {
                let payload = Val::Record(vec![("tick".to_owned(), Val::S32(tick))]);
                let event_val = Val::Variant(
                    "server-tick-start-event".to_owned(),
                    Some(Box::new(payload)),
                );
                call_dynamic_event(func, store, handler_id, server, event_val)
            }
        }
    }

    fn call_tick_end(
        &self,
        store: &mut Store<PluginState>,
        handler_id: u32,
        server: Resource<Server>,
        tick: i32,
        duration_nanos: i64,
    ) -> wasmtime::Result<()> {
        match self {
            Self::Typed(func) => {
                let event = Event::ServerTickEndEvent(ServerTickEndEventData {
                    tick,
                    duration_nanos,
                });
                let _ = func.call(&mut *store, (handler_id, server, event))?;
                Ok(())
            }
            Self::Dynamic(func) => {
                let payload = Val::Record(vec![
                    ("tick".to_owned(), Val::S32(tick)),
                    ("duration-nanos".to_owned(), Val::S64(duration_nanos)),
                ]);
                let event_val =
                    Val::Variant("server-tick-end-event".to_owned(), Some(Box::new(payload)));
                call_dynamic_event(func, store, handler_id, server, event_val)
            }
        }
    }
}

fn call_dynamic_event(
    func: &Func,
    store: &mut Store<PluginState>,
    handler_id: u32,
    server: Resource<Server>,
    event_val: Val,
) -> wasmtime::Result<()> {
    let server_is_borrow = matches!(
        func.ty(&*store).params().nth(1).map(|(_, ty)| ty),
        Some(wasmtime::component::Type::Borrow(_))
    );
    let server_any = server.try_into_resource_any(&mut *store)?;
    let mut results = [Val::Bool(false)];
    func.call(
        &mut *store,
        &[Val::U32(handler_id), Val::Resource(server_any), event_val],
        &mut results,
    )?;
    if server_is_borrow {
        server_any.resource_drop(&mut *store)?;
    }
    for val in results {
        drop_val_resources(val, &mut *store);
    }
    Ok(())
}

fn drop_val_resources(val: Val, store: &mut Store<PluginState>) {
    match val {
        Val::Resource(res) => {
            let _ = res.resource_drop(&mut *store);
        }
        Val::List(items) | Val::Tuple(items) | Val::FixedLengthList(items) => {
            for item in items {
                drop_val_resources(item, store);
            }
        }
        Val::Map(entries) => {
            for (key, value) in entries {
                drop_val_resources(key, store);
                drop_val_resources(value, store);
            }
        }
        Val::Record(fields) => {
            for (_, value) in fields {
                drop_val_resources(value, store);
            }
        }
        Val::Variant(_, Some(inner)) | Val::Option(Some(inner)) => {
            drop_val_resources(*inner, store);
        }
        Val::Result(Ok(Some(inner)) | Err(Some(inner))) => {
            drop_val_resources(*inner, store);
        }
        _ => {}
    }
}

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
                    "[plugin:{label}] handle-event ABI differs from vendored v0.1 WIT ({err:#}); using dynamic tick event dispatch"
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

pub(crate) struct LoadedPlugin {
    pub name: String,
    pub version: String,
    pub metadata: PluginMetadata,
    pub(crate) store: Store<PluginState>,
    pub(crate) exports: PluginExports,
    tick_start_handlers: Vec<u32>,
    tick_end_handlers: Vec<u32>,
    pub(crate) unloaded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInfo {
    pub name: String,
    pub version: String,
    pub authors: Vec<String>,
    pub description: String,
}

pub enum PluginCommandError {
    InvalidConsumption(Option<String>),
    InvalidRequirement,
    PermissionDenied,
    CommandFailed(Tag),
}

pub struct PluginSuggestionResult {
    pub start: u32,
    #[allow(dead_code)]
    pub length: u32,
    pub values: Vec<(String, Option<Tag>)>,
}

pub struct PluginHost {
    engine: Engine,
    plugins: Vec<SharedPlugin>,
    ipc_router: IpcRouter,
    scheduler: SchedulerTable,
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        if let Ok(mut router) = self.ipc_router.lock() {
            router.clear();
        }
    }
}

impl PluginHost {
    pub fn new() -> wasmtime::Result<Self> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut config = Config::new();
        config.wasm_component_model(true);
        let engine = Engine::new(&config)?;
        Ok(Self {
            engine,
            plugins: Vec::new(),
            ipc_router: IpcRouter::default(),
            scheduler: SchedulerTable::default(),
        })
    }

    pub fn plugin_count(&self) -> usize {
        self.plugins.len()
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

    pub fn check_permission(&self, plugin_id: usize, node: &str, op_level: u8) -> bool {
        use bindings::generated::pumpkin::plugin::permission::PermissionDefault;

        if node.is_empty() {
            return true;
        }
        let Some(entry) = self.plugins.get(plugin_id) else {
            return op_level > 0;
        };
        let Ok(guard) = entry.lock() else {
            return op_level > 0;
        };
        match guard.store.data().permissions.get(node) {
            Some(perm) => match perm.default {
                PermissionDefault::Allow => true,
                PermissionDefault::Deny => op_level > 0,
                PermissionDefault::Op(required) => {
                    op_level >= host_server::permission_level_to_u8(required)
                }
            },
            None => op_level > 0,
        }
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

        let mut collected = Vec::new();
        for path in paths {
            let label = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "plugin".to_owned());
            let host_data_dir = dir.join(&label);
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(err) => {
                    crate::log::error(&format!("Failed to read plugin {}: {err}", path.display()));
                    continue;
                }
            };
            match self.load_bytes(
                &label,
                Some(&host_data_dir),
                &bytes,
                snapshot.clone(),
                current_tick,
                false,
            ) {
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

    pub fn load_bytes(
        &mut self,
        label: &str,
        host_data_dir: Option<&Path>,
        bytes: &[u8],
        snapshot: ServerSnapshot,
        current_tick: u64,
        capture_logs: bool,
    ) -> wasmtime::Result<(usize, Vec<HostAction>)> {
        self.load_bytes_with_options(
            label,
            host_data_dir,
            bytes,
            snapshot,
            current_tick,
            capture_logs,
            true,
        )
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
        self.load_bytes_with_options(
            label,
            host_data_dir,
            bytes,
            snapshot,
            current_tick,
            capture_logs,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn load_bytes_with_options(
        &mut self,
        label: &str,
        host_data_dir: Option<&Path>,
        bytes: &[u8],
        snapshot: ServerSnapshot,
        current_tick: u64,
        capture_logs: bool,
        register_ipc: bool,
    ) -> wasmtime::Result<(usize, Vec<HostAction>)> {
        let component = Component::new(&self.engine, bytes)?;
        let mut linker: Linker<PluginState> = Linker::new(&self.engine);

        bindings::generated::pumpkin::plugin::logging::add_to_linker::<_, HasSelf<_>>(
            &mut linker,
            |state| state,
        )?;
        bindings::generated::pumpkin::plugin::context::add_to_linker::<_, HasSelf<_>>(
            &mut linker,
            |state| state,
        )?;
        bindings::generated::pumpkin::plugin::server::add_to_linker::<_, HasSelf<_>>(
            &mut linker,
            |state| state,
        )?;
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
        if register_ipc {
            bindings::generated::pumpkin::plugin::ipc::add_to_linker::<_, HasSelf<_>>(
                &mut linker,
                |state| state,
            )?;
        }

        host_server::register_readonly_player(&mut linker)?;
        bindings::register_trapped_resource_types(&mut linker)?;
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
        wasmtime_wasi_http::p2::add_only_http_to_linker_sync(&mut linker)?;
        bindings::define_unknown_imports_as_traps_preserving_wasi(
            &mut linker,
            &self.engine,
            &component,
            !register_ipc,
        )?;

        let mut store = Store::new(
            &self.engine,
            PluginState::new(
                label.to_owned(),
                host_data_dir,
                snapshot,
                capture_logs,
                Arc::clone(&self.ipc_router),
            )?,
        );
        let instance_pre = linker.instantiate_pre(&component)?;
        let raw_instance = instance_pre.instantiate(&mut store)?;
        let exports = PluginExports::from_instance(
            &self.engine,
            &component,
            &raw_instance,
            &mut store,
            label,
        )?;

        exports.init_plugin.call(&mut store, ())?;
        let (metadata,) = exports.get_metadata.call(&mut store, ())?;
        let plugin_name = metadata.name.clone();
        let plugin_version = metadata.version.clone();
        store.data_mut().plugin_name.clone_from(&plugin_name);
        store
            .data_mut()
            .apply_wasi_permissions(host_data_dir, &metadata.permissions)?;

        let ctx = store.data_mut().push_context();
        let (load_result,) = exports.on_load.call(&mut store, (ctx,))?;
        match load_result {
            Ok(()) => {}
            Err(reason) => {
                return Err(wasmtime::format_err!(
                    "plugin '{plugin_name}' v{plugin_version} on-load failed: {reason}"
                ));
            }
        }

        crate::log::info(&format!("Loaded plugin {plugin_name} v{plugin_version}"));
        let raw_actions = std::mem::take(&mut store.data_mut().actions);
        let router_key = plugin_name.clone();
        let shared = Arc::new(Mutex::new(LoadedPlugin {
            name: plugin_name,
            version: plugin_version,
            metadata,
            store,
            exports,
            tick_start_handlers: Vec::new(),
            tick_end_handlers: Vec::new(),
            unloaded: false,
        }));
        let plugin_id = self.plugins.len();
        self.plugins.push(Arc::clone(&shared));
        if let Ok(mut router) = self.ipc_router.lock() {
            router.insert(router_key, shared);
        }
        let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
        Ok((plugin_id, remaining))
    }

    pub fn unload_all(
        &mut self,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        let mut all_actions = Vec::new();
        for plugin_id in 0..self.plugins.len() {
            let entry = Arc::clone(&self.plugins[plugin_id]);
            let Some((name, raw_actions)) = (|| {
                let mut guard = entry.lock().ok()?;
                if guard.unloaded {
                    return None;
                }
                guard.unloaded = true;
                let name = guard.name.clone();
                let version = guard.version.clone();
                let loaded = &mut *guard;
                loaded.store.data_mut().snapshot = snapshot.clone();
                loaded.store.data_mut().actions.clear();
                let ctx = loaded.store.data_mut().push_context();
                match loaded.exports.on_unload.call(&mut loaded.store, (ctx,)) {
                    Ok((Ok(()),)) => {
                        crate::log::info(&format!("Unloaded plugin {name} v{version}"));
                    }
                    Ok((Err(reason),)) => {
                        crate::log::error(&format!("[plugin:{name}] on-unload failed: {reason}"));
                    }
                    Err(trap) => {
                        crate::log::error(&format!("[plugin:{name}] on-unload trapped: {trap:#}"));
                    }
                }
                Some((name, std::mem::take(&mut loaded.store.data_mut().actions)))
            })() else {
                continue;
            };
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

    pub fn dispatch_tick_start(
        &mut self,
        tick: i32,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        let mut all_actions = Vec::new();
        for plugin_id in 0..self.plugins.len() {
            let entry = Arc::clone(&self.plugins[plugin_id]);
            let Some((raw_actions, trapped)) = (|| {
                let mut guard = entry.lock().ok()?;
                if guard.unloaded || guard.tick_start_handlers.is_empty() {
                    return None;
                }
                let handlers = guard.tick_start_handlers.clone();
                let plugin_name = guard.name.clone();
                let loaded = &mut *guard;
                loaded.store.data_mut().snapshot = snapshot.clone();
                let mut trapped = false;
                for handler_id in handlers {
                    let server = loaded.store.data_mut().push_server();
                    if let Err(trap) = loaded.exports.handle_event.call_tick_start(
                        &mut loaded.store,
                        handler_id,
                        server,
                        tick,
                    ) {
                        crate::log::error(&format!(
                            "[plugin:{plugin_name}] tick-start handler {handler_id} trapped (disabling plugin): {trap:#}"
                        ));
                        trapped = true;
                        break;
                    }
                }
                Some((
                    std::mem::take(&mut loaded.store.data_mut().actions),
                    trapped,
                ))
            })() else {
                continue;
            };
            let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
            if trapped {
                self.disable_trapped_plugin(plugin_id);
            }
            if !remaining.is_empty() {
                all_actions.push((plugin_id, remaining));
            }
        }
        all_actions
    }

    pub fn dispatch_tick_end(
        &mut self,
        tick: i32,
        duration_nanos: i64,
        snapshot: &ServerSnapshot,
        current_tick: u64,
    ) -> Vec<(usize, Vec<HostAction>)> {
        let mut all_actions = Vec::new();
        for plugin_id in 0..self.plugins.len() {
            let entry = Arc::clone(&self.plugins[plugin_id]);
            let Some((raw_actions, trapped)) = (|| {
                let mut guard = entry.lock().ok()?;
                if guard.unloaded || guard.tick_end_handlers.is_empty() {
                    return None;
                }
                let handlers = guard.tick_end_handlers.clone();
                let plugin_name = guard.name.clone();
                let loaded = &mut *guard;
                loaded.store.data_mut().snapshot = snapshot.clone();
                let mut trapped = false;
                for handler_id in handlers {
                    let server = loaded.store.data_mut().push_server();
                    if let Err(trap) = loaded.exports.handle_event.call_tick_end(
                        &mut loaded.store,
                        handler_id,
                        server,
                        tick,
                        duration_nanos,
                    ) {
                        crate::log::error(&format!(
                            "[plugin:{plugin_name}] tick-end handler {handler_id} trapped (disabling plugin): {trap:#}"
                        ));
                        trapped = true;
                        break;
                    }
                }
                Some((
                    std::mem::take(&mut loaded.store.data_mut().actions),
                    trapped,
                ))
            })() else {
                continue;
            };
            let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
            if trapped {
                self.disable_trapped_plugin(plugin_id);
            }
            if !remaining.is_empty() {
                all_actions.push((plugin_id, remaining));
            }
        }
        all_actions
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
        let Some((raw_actions, trapped)) = (|| {
            let mut guard = entry.lock().ok()?;
            if guard.unloaded {
                return None;
            }
            let plugin_name = guard.name.clone();
            let loaded = &mut *guard;
            loaded.store.data_mut().snapshot = snapshot.clone();
            let server = loaded.store.data_mut().push_server();
            let mut trapped = false;
            if let Err(trap) = loaded
                .exports
                .handle_task
                .call(&mut loaded.store, (handler_id, server))
            {
                crate::log::error(&format!(
                    "[plugin:{plugin_name}] task {task_id} (handler {handler_id}) trapped (disabling plugin): {trap:#}"
                ));
                trapped = true;
            }
            Some((
                std::mem::take(&mut loaded.store.data_mut().actions),
                trapped,
            ))
        })() else {
            return Vec::new();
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

    pub fn execute_command(
        &mut self,
        plugin_id: usize,
        command_id: u32,
        sender: SenderSnapshot,
        args: HashMap<String, PluginCommandArgValue>,
        snapshot: ServerSnapshot,
        current_tick: u64,
    ) -> Result<(Result<i32, PluginCommandError>, Vec<HostAction>), String> {
        let Some(entry) = self.plugins.get(plugin_id).cloned() else {
            return Err(format!("unknown plugin id {plugin_id}"));
        };
        let (outcome, raw_actions) = {
            let mut guard = entry
                .lock()
                .map_err(|_| format!("plugin id {plugin_id} lock poisoned"))?;
            if guard.unloaded {
                return Err(format!("plugin '{}' is unloaded", guard.name));
            }
            let plugin_name = guard.name.clone();
            let loaded = &mut *guard;
            loaded.store.data_mut().snapshot = snapshot;
            let sender_handle = loaded.store.data_mut().push_sender(sender);
            let server_handle = loaded.store.data_mut().push_server();
            let args_handle = loaded.store.data_mut().push_consumed_args(args);
            let call = loaded.exports.handle_command.call(
                &mut loaded.store,
                (command_id, sender_handle, server_handle, args_handle),
            );
            let raw_actions = std::mem::take(&mut loaded.store.data_mut().actions);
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
                    let tag = loaded
                        .store
                        .data_mut()
                        .take_text(tc)
                        .map(|text| text.to_nbt())
                        .unwrap_or_else(|_| Tag::String("command failed".to_owned()));
                    Ok(Err(PluginCommandError::CommandFailed(tag)))
                }
                Err(trap) => {
                    let msg =
                        format!("[plugin:{plugin_name}] command {command_id} trapped: {trap:#}");
                    crate::log::error(&msg);
                    Err(msg)
                }
            };
            (outcome, raw_actions)
        };
        let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
        if outcome.is_err() {
            self.disable_trapped_plugin(plugin_id);
        }
        outcome.map(|res| (res, remaining))
    }

    pub fn suggest_command(
        &mut self,
        plugin_id: usize,
        handler_id: u32,
        sender: SenderSnapshot,
        request: SuggestionRequest,
        snapshot: ServerSnapshot,
        current_tick: u64,
    ) -> Result<(PluginSuggestionResult, Vec<HostAction>), String> {
        let Some(entry) = self.plugins.get(plugin_id).cloned() else {
            return Err(format!("unknown plugin id {plugin_id}"));
        };
        let (result, raw_actions) = {
            let mut guard = entry
                .lock()
                .map_err(|_| format!("plugin id {plugin_id} lock poisoned"))?;
            if guard.unloaded {
                return Err(format!("plugin '{}' is unloaded", guard.name));
            }
            let plugin_name = guard.name.clone();
            let loaded = &mut *guard;
            loaded.store.data_mut().snapshot = snapshot;
            let sender_handle = loaded.store.data_mut().push_sender(sender);
            let server_handle = loaded.store.data_mut().push_server();
            let call = loaded.exports.handle_command_suggestion.call(
                &mut loaded.store,
                (handler_id, sender_handle, server_handle, request),
            );
            let raw_actions = std::mem::take(&mut loaded.store.data_mut().actions);
            let result = match call {
                Ok((suggestions,)) => {
                    let mut values = Vec::with_capacity(suggestions.values.len());
                    for item in suggestions.values {
                        let tooltip = item
                            .tooltip
                            .and_then(|handle| loaded.store.data_mut().take_text(handle).ok())
                            .map(|text| text.to_nbt());
                        values.push((item.value, tooltip));
                    }
                    Ok(PluginSuggestionResult {
                        start: suggestions.start,
                        length: suggestions.length,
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
            (result, raw_actions)
        };
        let remaining = self.consume_host_actions(plugin_id, raw_actions, current_tick);
        if result.is_err() {
            self.disable_trapped_plugin(plugin_id);
        }
        result.map(|res| (res, remaining))
    }

    fn disable_trapped_plugin(&mut self, plugin_id: usize) {
        let name = if let Some(entry) = self.plugins.get(plugin_id)
            && let Ok(mut guard) = entry.lock()
        {
            guard.unloaded = true;
            Some(guard.name.clone())
        } else {
            None
        };
        if let Some(name) = name
            && let Ok(mut router) = self.ipc_router.lock()
        {
            router.remove(&name);
        }
        self.scheduler.remove_plugin(plugin_id);
    }

    fn consume_host_actions(
        &mut self,
        plugin_id: usize,
        raw_actions: Vec<HostAction>,
        current_tick: u64,
    ) -> Vec<HostAction> {
        use bindings::generated::pumpkin::plugin::event::EventType;

        let mut remaining = Vec::new();
        for action in raw_actions {
            match action {
                HostAction::RegisterEvent {
                    handler_id,
                    event_type: EventType::ServerTickStartEvent,
                    ..
                } => {
                    if let Some(entry) = self.plugins.get(plugin_id)
                        && let Ok(mut guard) = entry.lock()
                    {
                        guard.tick_start_handlers.push(handler_id);
                    }
                }
                HostAction::RegisterEvent {
                    handler_id,
                    event_type: EventType::ServerTickEndEvent,
                    ..
                } => {
                    if let Some(entry) = self.plugins.get(plugin_id)
                        && let Ok(mut guard) = entry.lock()
                    {
                        guard.tick_end_handlers.push(handler_id);
                    }
                }
                HostAction::RegisterEvent { event_type, .. } => {
                    if let Some(entry) = self.plugins.get(plugin_id)
                        && let Ok(guard) = entry.lock()
                    {
                        crate::log::warn(&format!(
                            "[plugin:{}] ignoring unsupported event type {:?} (Phase 3)",
                            guard.name, event_type
                        ));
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
        remaining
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
        self.plugins
            .get(plugin_id)
            .and_then(|entry| entry.lock().ok())
            .and_then(|guard| guard.store.data().captured_logs.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn is_task_scheduled(&self, plugin_id: usize, task_id: u32) -> bool {
        self.scheduler.is_scheduled(plugin_id, task_id)
    }

    #[cfg(test)]
    pub(crate) fn force_dynamic_handle_event(&mut self, plugin_id: usize) {
        if let Some(entry) = self.plugins.get(plugin_id)
            && let Ok(mut guard) = entry.lock()
            && let HandleEventExport::Typed(typed) = &guard.exports.handle_event
        {
            guard.exports.handle_event = HandleEventExport::Dynamic(*typed.func());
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
