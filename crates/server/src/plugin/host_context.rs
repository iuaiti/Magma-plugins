use wasmtime::component::Resource;

use crate::plugin::bindings::generated::pumpkin::plugin::{
    command::Command,
    context::{Context, Host, HostContext, MarketplaceMetadata},
    event::{EventPriority, EventType},
    permission::Permission,
    server::Server,
};
use crate::plugin::state::{GUEST_DATA_FOLDER, HostAction, PluginState};

impl PluginState {
    pub fn push_context(&mut self) -> Resource<Context> {
        Resource::new_own(self.contexts.insert(()))
    }
}

impl Host for PluginState {}

impl HostContext for PluginState {
    fn register_event(
        &mut self,
        _self_: Resource<Context>,
        handler_id: u32,
        event_type: EventType,
        event_priority: EventPriority,
        blocking: bool,
    ) -> wasmtime::Result<()> {
        self.actions.push(HostAction::RegisterEvent {
            handler_id,
            event_type,
            priority: event_priority,
            blocking,
        });
        Ok(())
    }

    fn register_command(
        &mut self,
        _self_: Resource<Context>,
        command: Resource<Command>,
        permission: String,
    ) -> wasmtime::Result<()> {
        let spec = self
            .commands
            .remove(command.rep())
            .ok_or_else(|| wasmtime::format_err!("stale command handle"))?;
        self.actions
            .push(HostAction::RegisterCommand { spec, permission });
        Ok(())
    }

    fn register_permission(
        &mut self,
        _self_: Resource<Context>,
        permission: Permission,
    ) -> wasmtime::Result<Result<(), String>> {
        self.permissions.insert(permission.node.clone(), permission);
        Ok(Ok(()))
    }

    fn get_data_folder(&mut self, _self_: Resource<Context>) -> wasmtime::Result<String> {
        Ok(GUEST_DATA_FOLDER.to_owned())
    }

    fn get_server(&mut self, _self_: Resource<Context>) -> wasmtime::Result<Resource<Server>> {
        Ok(self.push_server())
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
