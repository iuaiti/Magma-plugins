#![forbid(unsafe_code)]
#![deny(clippy::all)]

use std::sync::Arc;

use wasmtime::component::{Accessor, HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    event::EventPriority as V1EventPriority,
    permission::{Permission as V1Permission, PermissionDefault as V1PermissionDefault},
};
use crate::plugin::bridge::HostQuery;
use crate::plugin::host_logging::{emit_plugin_log_u8, log_tracing_bytes};
use crate::plugin::host_text::{
    PluginText, TextClick, TextContent, TextHover, named_color_from_index, rgb_hex,
};
use crate::plugin::host_uuid::{format_uuid, generate_v4_u128, parse_uuid};
use crate::plugin::state::{GUEST_DATA_FOLDER, HostAction, PluginState};
use crate::plugin::v2::bindings::generated::pumpkin::plugin::{
    command::Command,
    common::{ArgbColor, NamedColor, RgbColor},
    context::{
        Context, Host as ContextHost, HostContext, HostContextWithStore, MarketplaceMetadata,
    },
    event::{EventPriority, EventType},
    ipc::{self, HostWithStore as IpcHostWithStore},
    logging::{Host as LoggingHost, Level},
    permission::{Permission, PermissionDefault, PermissionLevel},
    player::JavaMinecraftVersion,
    scheduler::Host as SchedulerHost,
    server::Server,
    text::{Host as TextHost, HostTextComponent, TextComponent},
    uuid::{Host as UuidHost, Uuid},
};
use crate::plugin::v2::host_event::v2_event_type_to_v1;
use crate::plugin::v2::host_server::push_v2_server;
use crate::plugin::{PluginRuntime, SharedPlugin};

pub fn push_v2_context(state: &mut PluginState) -> Resource<Context> {
    Resource::new_own(state.contexts.insert(()))
}

pub fn push_v2_text(state: &mut PluginState, text: PluginText) -> Resource<TextComponent> {
    Resource::new_own(state.texts.insert(text))
}

pub fn take_v2_text(
    state: &mut PluginState,
    handle: Resource<TextComponent>,
) -> wasmtime::Result<PluginText> {
    state
        .texts
        .remove(handle.rep())
        .ok_or_else(|| wasmtime::format_err!("stale text-component handle"))
}

fn text_mut_v2<'a>(
    state: &'a mut PluginState,
    handle: &Resource<TextComponent>,
) -> wasmtime::Result<&'a mut PluginText> {
    state
        .texts
        .get_mut(handle.rep())
        .ok_or_else(|| wasmtime::format_err!("stale text-component handle"))
}

fn text_ref_v2<'a>(
    state: &'a PluginState,
    handle: &Resource<TextComponent>,
) -> wasmtime::Result<&'a PluginText> {
    state
        .texts
        .get(handle.rep())
        .ok_or_else(|| wasmtime::format_err!("stale text-component handle"))
}

pub(crate) fn register_core_v2(
    linker: &mut Linker<PluginState>,
    register_ipc: bool,
) -> wasmtime::Result<()> {
    crate::plugin::v2::bindings::generated::pumpkin::plugin::logging::add_to_linker::<
        _,
        HasSelf<PluginState>,
    >(linker, |state| state)?;
    crate::plugin::v2::bindings::generated::pumpkin::plugin::uuid::add_to_linker::<
        _,
        HasSelf<PluginState>,
    >(linker, |state| state)?;
    crate::plugin::v2::bindings::generated::pumpkin::plugin::scheduler::add_to_linker::<
        _,
        HasSelf<PluginState>,
    >(linker, |state| state)?;
    crate::plugin::v2::bindings::generated::pumpkin::plugin::text::add_to_linker::<
        _,
        HasSelf<PluginState>,
    >(linker, |state| state)?;
    crate::plugin::v2::bindings::generated::pumpkin::plugin::context::add_to_linker::<
        _,
        HasSelf<PluginState>,
    >(linker, |state| state)?;
    if register_ipc {
        ipc::add_to_linker::<_, HasSelf<PluginState>>(linker, |state| state)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// logging
// ---------------------------------------------------------------------------

impl LoggingHost for PluginState {
    fn log(&mut self, level: Level, message: String) -> wasmtime::Result<()> {
        let level_u8 = match level {
            Level::Trace => 0,
            Level::Debug => 1,
            Level::Info => 2,
            Level::Warn => 3,
            Level::Error => 4,
        };
        emit_plugin_log_u8(self, level_u8, &message);
        Ok(())
    }

    fn log_tracing(&mut self, event: Vec<u8>) -> wasmtime::Result<()> {
        log_tracing_bytes(self, &event);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// uuid
// ---------------------------------------------------------------------------

impl UuidHost for PluginState {
    fn generate(&mut self) -> wasmtime::Result<Uuid> {
        let raw = generate_v4_u128()?;
        Ok(Uuid {
            high: (raw >> 64) as u64,
            low: raw as u64,
        })
    }

    fn parse(&mut self, s: String) -> wasmtime::Result<Option<Uuid>> {
        Ok(parse_uuid(&s).map(|u| Uuid {
            high: u.high,
            low: u.low,
        }))
    }

    fn to_string(&mut self, id: Uuid) -> wasmtime::Result<String> {
        Ok(format_uuid(
            crate::plugin::bindings::generated::pumpkin::plugin::uuid::Uuid {
                high: id.high,
                low: id.low,
            },
        ))
    }
}

// ---------------------------------------------------------------------------
// scheduler
// ---------------------------------------------------------------------------

impl SchedulerHost for PluginState {
    fn schedule_delayed_task(
        &mut self,
        handler_id: u32,
        delay_ticks: u64,
    ) -> wasmtime::Result<u32> {
        let task_id = self.alloc_task_id();
        self.actions.push(HostAction::ScheduleTask {
            task_id,
            handler_id,
            delay_ticks,
            period_ticks: None,
        });
        Ok(task_id)
    }

    fn schedule_repeating_task(
        &mut self,
        handler_id: u32,
        delay_ticks: u64,
        period_ticks: u64,
    ) -> wasmtime::Result<u32> {
        let task_id = self.alloc_task_id();
        self.actions.push(HostAction::ScheduleTask {
            task_id,
            handler_id,
            delay_ticks,
            period_ticks: Some(period_ticks.max(1)),
        });
        Ok(task_id)
    }

    fn cancel_task(&mut self, task_id: u32) -> wasmtime::Result<()> {
        self.actions.push(HostAction::CancelTask(task_id));
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// text
// ---------------------------------------------------------------------------

fn named_color_v2_str(color: NamedColor) -> &'static str {
    let idx = match color {
        NamedColor::Black => 0,
        NamedColor::DarkBlue => 1,
        NamedColor::DarkGreen => 2,
        NamedColor::DarkAqua => 3,
        NamedColor::DarkRed => 4,
        NamedColor::DarkPurple => 5,
        NamedColor::Gold => 6,
        NamedColor::Gray => 7,
        NamedColor::DarkGray => 8,
        NamedColor::Blue => 9,
        NamedColor::Green => 10,
        NamedColor::Aqua => 11,
        NamedColor::Red => 12,
        NamedColor::LightPurple => 13,
        NamedColor::Yellow => 14,
        NamedColor::White => 15,
    };
    named_color_from_index(idx)
}

fn rgb_hex_v2(color: RgbColor) -> String {
    rgb_hex(
        crate::plugin::bindings::generated::pumpkin::plugin::common::RgbColor {
            r: color.r,
            g: color.g,
            b: color.b,
        },
    )
}

impl TextHost for PluginState {}

impl HostTextComponent for PluginState {
    fn text(&mut self, plain: String) -> wasmtime::Result<Resource<TextComponent>> {
        Ok(push_v2_text(self, PluginText::plain(plain)))
    }

    fn translate(
        &mut self,
        key: String,
        with: Vec<Resource<TextComponent>>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let mut args = Vec::with_capacity(with.len());
        for child in with {
            args.push(take_v2_text(self, child)?);
        }
        let mut component = PluginText::plain(String::new());
        component.content = TextContent::Translatable { key, args };
        Ok(push_v2_text(self, component))
    }

    fn translate_cross(
        &mut self,
        java_key: String,
        _bedrock_key: String,
        with: Vec<Resource<TextComponent>>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        self.translate(java_key, with)
    }

    fn entity_names(
        &mut self,
        selector: String,
        separator: Option<String>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let mut component = PluginText::plain(String::new());
        component.content = TextContent::Selector {
            selector,
            separator: separator.map(|s| Box::new(PluginText::plain(s))),
        };
        Ok(push_v2_text(self, component))
    }

    fn keybind(&mut self, keybind: String) -> wasmtime::Result<Resource<TextComponent>> {
        let mut component = PluginText::plain(String::new());
        component.content = TextContent::Keybind(keybind);
        Ok(push_v2_text(self, component))
    }

    fn custom(
        &mut self,
        namespace: String,
        key: String,
        _locale: String,
        with: Vec<Resource<TextComponent>>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let full_key = if namespace.is_empty() {
            key
        } else {
            format!("{namespace}.{key}")
        };
        self.translate(full_key, with)
    }

    fn from_legacy_string(&mut self, input: String) -> wasmtime::Result<Resource<TextComponent>> {
        Ok(push_v2_text(self, PluginText::from_legacy(&input, '§')))
    }

    fn from_legacy_string_with_code(
        &mut self,
        input: String,
        code_symbol: char,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        Ok(push_v2_text(
            self,
            PluginText::from_legacy(&input, code_symbol),
        ))
    }

    fn from_json(
        &mut self,
        json_input: String,
    ) -> wasmtime::Result<Result<Resource<TextComponent>, String>> {
        Ok(PluginText::from_json(&json_input).map(|tc| push_v2_text(self, tc)))
    }

    fn to_json(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<String> {
        Ok(text_ref_v2(self, &self_)?.to_json())
    }

    fn add_child(
        &mut self,
        self_: Resource<TextComponent>,
        child: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let child_text = take_v2_text(self, child)?;
        text_mut_v2(self, &self_)?.extra.push(child_text);
        Ok(())
    }

    fn add_text(&mut self, self_: Resource<TextComponent>, text: String) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?
            .extra
            .push(PluginText::plain(text));
        Ok(())
    }

    fn get_text(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<String> {
        Ok(text_ref_v2(self, &self_)?.plain_text())
    }

    fn encode(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<Vec<u8>> {
        let nbt = text_ref_v2(self, &self_)?.to_nbt();
        let mut bytes = Vec::new();
        calcite_nbt::write_any(Some(&nbt), &mut bytes);
        Ok(bytes)
    }

    fn to_pretty_console(&mut self, self_: Resource<TextComponent>) -> wasmtime::Result<String> {
        <Self as HostTextComponent>::get_text(self, self_)
    }

    fn color_named(
        &mut self,
        self_: Resource<TextComponent>,
        color: NamedColor,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.color = Some(named_color_v2_str(color).to_owned());
        Ok(())
    }

    fn color_rgb(
        &mut self,
        self_: Resource<TextComponent>,
        color: RgbColor,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.color = Some(rgb_hex_v2(color));
        Ok(())
    }

    fn gradient_named(
        &mut self,
        self_: Resource<TextComponent>,
        colors: Vec<NamedColor>,
    ) -> wasmtime::Result<()> {
        if let Some(first) = colors.first().copied() {
            text_mut_v2(self, &self_)?.color = Some(named_color_v2_str(first).to_owned());
        }
        Ok(())
    }

    fn gradient(
        &mut self,
        self_: Resource<TextComponent>,
        colors: Vec<RgbColor>,
    ) -> wasmtime::Result<()> {
        if let Some(first) = colors.first().copied() {
            text_mut_v2(self, &self_)?.color = Some(rgb_hex_v2(first));
        }
        Ok(())
    }

    fn rainbow(&mut self, _self_: Resource<TextComponent>) -> wasmtime::Result<()> {
        Ok(())
    }

    fn bold(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.bold = Some(value);
        Ok(())
    }

    fn italic(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.italic = Some(value);
        Ok(())
    }

    fn underlined(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.underlined = Some(value);
        Ok(())
    }

    fn strikethrough(
        &mut self,
        self_: Resource<TextComponent>,
        value: bool,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.strikethrough = Some(value);
        Ok(())
    }

    fn obfuscated(&mut self, self_: Resource<TextComponent>, value: bool) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.obfuscated = Some(value);
        Ok(())
    }

    fn insertion(&mut self, self_: Resource<TextComponent>, text: String) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.insertion = Some(text);
        Ok(())
    }

    fn font(&mut self, self_: Resource<TextComponent>, font: String) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.font = Some(font);
        Ok(())
    }

    fn shadow_color(
        &mut self,
        self_: Resource<TextComponent>,
        color: ArgbColor,
    ) -> wasmtime::Result<()> {
        let argb = ((u32::from(color.a) << 24)
            | (u32::from(color.r) << 16)
            | (u32::from(color.g) << 8)
            | u32::from(color.b)) as i32;
        text_mut_v2(self, &self_)?.shadow_color = Some(argb);
        Ok(())
    }

    fn click_open_url(
        &mut self,
        self_: Resource<TextComponent>,
        url: String,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.click = Some(TextClick::OpenUrl(url));
        Ok(())
    }

    fn click_open_file(
        &mut self,
        self_: Resource<TextComponent>,
        path: String,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.click = Some(TextClick::OpenFile(path));
        Ok(())
    }

    fn click_run_command(
        &mut self,
        self_: Resource<TextComponent>,
        command: String,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.click = Some(TextClick::RunCommand(command));
        Ok(())
    }

    fn click_suggest_command(
        &mut self,
        self_: Resource<TextComponent>,
        command: String,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.click = Some(TextClick::SuggestCommand(command));
        Ok(())
    }

    fn click_change_page(
        &mut self,
        self_: Resource<TextComponent>,
        page: u32,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.click = Some(TextClick::ChangePage(page));
        Ok(())
    }

    fn click_copy_to_clipboard(
        &mut self,
        self_: Resource<TextComponent>,
        text: String,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.click = Some(TextClick::CopyToClipboard(text));
        Ok(())
    }

    fn hover_show_text(
        &mut self,
        self_: Resource<TextComponent>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let inner = take_v2_text(self, text)?;
        text_mut_v2(self, &self_)?.hover = Some(TextHover::Text(Box::new(inner)));
        Ok(())
    }

    fn hover_show_item(
        &mut self,
        self_: Resource<TextComponent>,
        item: String,
    ) -> wasmtime::Result<()> {
        text_mut_v2(self, &self_)?.hover = Some(TextHover::Item(item));
        Ok(())
    }

    fn hover_show_entity(
        &mut self,
        self_: Resource<TextComponent>,
        entity_type: String,
        id: String,
        name: Option<Resource<TextComponent>>,
    ) -> wasmtime::Result<()> {
        let inner = name
            .map(|h| take_v2_text(self, h))
            .transpose()?
            .map(Box::new);
        text_mut_v2(self, &self_)?.hover = Some(TextHover::Entity {
            entity_type,
            id,
            name: inner,
        });
        Ok(())
    }

    fn drop(&mut self, rep: Resource<TextComponent>) -> wasmtime::Result<()> {
        self.texts.remove(rep.rep());
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// context
// ---------------------------------------------------------------------------

fn priority_from_v2(priority: EventPriority) -> V1EventPriority {
    match priority {
        EventPriority::Highest => V1EventPriority::Highest,
        EventPriority::High => V1EventPriority::High,
        EventPriority::Normal => V1EventPriority::Normal,
        EventPriority::Low => V1EventPriority::Low,
        EventPriority::Lowest => V1EventPriority::Lowest,
    }
}

pub(crate) fn permission_from_v2(perm: Permission) -> V1Permission {
    use crate::plugin::bindings::generated::pumpkin::plugin::permission::{
        PermissionChild as V1Child, PermissionLevel as V1PermLevel,
    };

    let convert_level = |lvl: PermissionLevel| match lvl {
        PermissionLevel::Zero => V1PermLevel::Zero,
        PermissionLevel::One => V1PermLevel::One,
        PermissionLevel::Two => V1PermLevel::Two,
        PermissionLevel::Three => V1PermLevel::Three,
        PermissionLevel::Four => V1PermLevel::Four,
    };
    let default = match perm.default {
        PermissionDefault::Deny => V1PermissionDefault::Deny,
        PermissionDefault::Allow => V1PermissionDefault::Allow,
        PermissionDefault::Op(level) => V1PermissionDefault::Op(convert_level(level)),
    };
    let children = perm
        .children
        .into_iter()
        .map(|c| V1Child {
            node: c.node,
            value: c.value,
        })
        .collect();
    V1Permission {
        node: perm.node,
        description: perm.description,
        default,
        children,
    }
}

pub(crate) fn java_version_label(version: JavaMinecraftVersion) -> String {
    format!("{version:?}")
}

impl ContextHost for PluginState {}

impl HostContext for PluginState {
    fn register_event(
        &mut self,
        _self_: Resource<Context>,
        handler_id: u32,
        event_type: EventType,
        event_priority: EventPriority,
        blocking: bool,
    ) -> wasmtime::Result<()> {
        if let Some(mapped) = v2_event_type_to_v1(event_type) {
            self.actions.push(HostAction::RegisterEvent {
                handler_id,
                event_type: mapped,
                priority: priority_from_v2(event_priority),
                blocking,
            });
        } else {
            crate::log::warn(&format!(
                "[plugin:{}] ignoring unsupported v0.2 event subscription `{event_type:?}`",
                self.plugin_name
            ));
        }
        Ok(())
    }

    fn register_permission(
        &mut self,
        _self_: Resource<Context>,
        permission: Permission,
    ) -> wasmtime::Result<Result<(), String>> {
        let converted = permission_from_v2(permission);
        self.permissions.insert(converted.node.clone(), converted);
        Ok(Ok(()))
    }

    fn register_java_versions(
        &mut self,
        _self_: Resource<Context>,
        versions: Vec<JavaMinecraftVersion>,
    ) -> wasmtime::Result<()> {
        self.registered_java_versions = versions.into_iter().map(java_version_label).collect();
        Ok(())
    }

    fn register_bedrock_versions(
        &mut self,
        _self_: Resource<Context>,
        protocols: Vec<u32>,
    ) -> wasmtime::Result<()> {
        self.registered_bedrock_versions = protocols;
        Ok(())
    }

    fn get_data_folder(&mut self, _self_: Resource<Context>) -> wasmtime::Result<String> {
        Ok(GUEST_DATA_FOLDER.to_owned())
    }

    fn get_server(&mut self, _self_: Resource<Context>) -> wasmtime::Result<Resource<Server>> {
        Ok(push_v2_server(self))
    }

    fn get_marketplace_metadata(
        &mut self,
        _self_: Resource<Context>,
    ) -> wasmtime::Result<Option<MarketplaceMetadata>> {
        Ok(None)
    }

    fn drop(&mut self, rep: Resource<Context>) -> wasmtime::Result<()> {
        self.contexts.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostContextWithStore<T> for HasSelf<PluginState> {
    async fn register_command(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Context>,
        command: Resource<Command>,
        permission: String,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let spec = state
                .commands
                .remove(command.rep())
                .ok_or_else(|| wasmtime::format_err!("stale command handle"))?;
            state
                .actions
                .push(HostAction::RegisterCommand { spec, permission });
            Ok(())
        })
    }

    async fn reload_commands_for_everyone(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Context>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let _ = state.query_live(HostQuery::ReloadCommandsForEveryone);
            Ok(())
        })
    }
}

// ---------------------------------------------------------------------------
// ipc (cross-ABI V1 <-> V2 async routing)
// ---------------------------------------------------------------------------

impl ipc::Host for PluginState {}

pub(crate) fn extract_immediate_ipc_actions(
    actions: Vec<HostAction>,
) -> (Vec<HostAction>, Vec<HostAction>) {
    let mut immediate = Vec::new();
    let mut retained = Vec::new();
    for action in actions {
        match action {
            HostAction::Broadcast(_)
            | HostAction::SendToPlayer { .. }
            | HostAction::SendToSender { .. }
            | HostAction::ExecuteCommand { .. } => immediate.push(action),
            other => retained.push(other),
        }
    }
    (immediate, retained)
}

type V1IpcResult = Result<Result<Vec<u8>, String>, ()>;

fn call_v1_ipc_blocking(
    target: &SharedPlugin,
    sender_name: &str,
    recipient: &str,
    message: Vec<u8>,
    snapshot: crate::plugin::state::ServerSnapshot,
    ipc_router: &crate::plugin::IpcRouter,
) -> (V1IpcResult, Vec<HostAction>) {
    let Ok(mut target_guard) = target.try_lock() else {
        let reason = format!("reentrant IPC call to plugin '{recipient}' is not supported");
        return (Ok(Err(reason)), Vec::new());
    };
    let loaded = &mut *target_guard;
    if loaded.unloaded {
        return (Err(()), Vec::new());
    }
    let Some(PluginRuntime::V1(rt)) = loaded.runtime.as_mut() else {
        return (Err(()), Vec::new());
    };
    let Some(handle_ipc) = rt.exports.handle_ipc_message else {
        return (Err(()), Vec::new());
    };
    rt.store.data_mut().snapshot = snapshot;
    let call_result = handle_ipc.call(&mut rt.store, (sender_name.to_owned(), message));
    let target_actions = std::mem::take(&mut rt.store.data_mut().actions);
    let (immediate, retained) = extract_immediate_ipc_actions(target_actions);
    rt.store.data_mut().actions = retained;

    match call_result {
        Ok((result,)) => (Ok(result), immediate),
        Err(trap) => {
            crate::log::error(&format!(
                "[plugin:{}] handle-ipc-message from '{sender_name}' trapped (disabling plugin): {trap:#}",
                loaded.name
            ));
            loaded.unloaded = true;
            loaded.runtime = None;
            let target_name = loaded.name.clone();
            drop(target_guard);
            if let Ok(mut router) = ipc_router.lock() {
                router.remove(&target_name);
            }
            (
                Ok(Err(format!("plugin '{target_name}' trapped during IPC"))),
                Vec::new(),
            )
        }
    }
}

enum IpcTargetKind {
    None,
    Reentrant,
    V1(SharedPlugin),
    V2(crate::plugin::v2::actor::V2PluginHandle),
}

impl<T> IpcHostWithStore<T> for HasSelf<PluginState> {
    async fn send_ipc_message(
        accessor: &Accessor<T, Self>,
        recipient: ipc::PluginId,
        message: ipc::IpcMessage,
    ) -> wasmtime::Result<Result<Result<ipc::IpcMessage, String>, ()>> {
        let (sender_name, snapshot, ipc_router, target_opt) = accessor.with(|mut access| {
            let state = access.get();
            let target = if state.plugin_name == recipient {
                None
            } else {
                state
                    .ipc_router
                    .lock()
                    .ok()
                    .and_then(|router| router.get(&recipient).cloned())
            };
            (
                state.plugin_name.clone(),
                state.snapshot.clone(),
                Arc::clone(&state.ipc_router),
                target,
            )
        });

        let Some(target) = target_opt else {
            return Ok(if sender_name == recipient {
                Ok(Err(format!(
                    "reentrant IPC call to plugin '{recipient}' is not supported"
                )))
            } else {
                Err(())
            });
        };

        let kind = {
            let Ok(target_guard) = target.try_lock() else {
                return Ok(Ok(Err(format!(
                    "reentrant IPC call to plugin '{recipient}' is not supported"
                ))));
            };
            if target_guard.unloaded {
                IpcTargetKind::None
            } else {
                match target_guard.runtime.as_ref() {
                    None => IpcTargetKind::None,
                    Some(PluginRuntime::V1(_)) => IpcTargetKind::V1(Arc::clone(&target)),
                    Some(PluginRuntime::V2(handle)) => {
                        if handle.is_busy() {
                            IpcTargetKind::Reentrant
                        } else {
                            IpcTargetKind::V2(handle.clone())
                        }
                    }
                }
            }
        };

        let (reply, immediate_actions) = match kind {
            IpcTargetKind::None => return Ok(Err(())),
            IpcTargetKind::Reentrant => {
                return Ok(Ok(Err(format!(
                    "reentrant IPC call to plugin '{recipient}' is not supported"
                ))));
            }
            IpcTargetKind::V2(handle) => {
                let outcome = handle
                    .send_ipc_async(sender_name.clone(), message, snapshot)
                    .await;
                if outcome.trapped {
                    if let Ok(mut guard) = target.lock() {
                        guard.unloaded = true;
                        guard.runtime = None;
                    }
                    if let Ok(mut router) = ipc_router.lock() {
                        router.remove(&recipient);
                    }
                }
                let (immediate, _) = extract_immediate_ipc_actions(outcome.actions);
                (Ok(outcome.result), immediate)
            }
            IpcTargetKind::V1(target_plugin) => {
                let recipient_name = recipient.clone();
                let router_clone = Arc::clone(&ipc_router);
                let joined = tokio::task::spawn_blocking(move || {
                    call_v1_ipc_blocking(
                        &target_plugin,
                        &sender_name,
                        &recipient_name,
                        message,
                        snapshot,
                        &router_clone,
                    )
                })
                .await;
                match joined {
                    Ok(pair) => pair,
                    Err(_) => {
                        return Ok(Ok(Err(format!("IPC call to plugin '{recipient}' failed"))));
                    }
                }
            }
        };

        if !immediate_actions.is_empty() {
            accessor.with(|mut access| {
                access.get().actions.extend(immediate_actions);
            });
        }
        Ok(reply)
    }
}
