use crate::plugin::bindings::generated::pumpkin::plugin::ipc;
use crate::plugin::state::{HostAction, PluginState};

impl ipc::Host for PluginState {
    fn send_ipc_message(
        &mut self,
        recipient: ipc::PluginId,
        message: ipc::IpcMessage,
    ) -> wasmtime::Result<Result<Result<ipc::IpcMessage, String>, ()>> {
        let target = {
            let Ok(router) = self.ipc_router.lock() else {
                return Ok(Err(()));
            };
            router.get(&recipient).cloned()
        };
        let Some(target) = target else {
            return Ok(Err(()));
        };

        let Ok(mut target_guard) = target.try_lock() else {
            let reason = format!("reentrant IPC call to plugin '{recipient}' is not supported");
            return Ok(Ok(Err(reason)));
        };

        let loaded = &mut *target_guard;
        if loaded.unloaded {
            return Ok(Err(()));
        }
        let Some(rt) = loaded.runtime.as_mut() else {
            return Ok(Err(()));
        };
        let Some(handle_ipc) = rt.exports.handle_ipc_message else {
            return Ok(Err(()));
        };

        rt.store.data_mut().snapshot = self.snapshot.clone();
        let call_result = handle_ipc.call(&mut rt.store, (self.plugin_name.clone(), message));

        let target_actions = std::mem::take(&mut rt.store.data_mut().actions);
        let mut retained = Vec::new();
        for action in target_actions {
            match action {
                HostAction::Broadcast(_)
                | HostAction::SendToPlayer { .. }
                | HostAction::SendToSender { .. }
                | HostAction::ExecuteCommand { .. } => {
                    self.actions.push(action);
                }
                other => retained.push(other),
            }
        }
        rt.store.data_mut().actions = retained;

        match call_result {
            Ok((result,)) => Ok(Ok(result)),
            Err(trap) => {
                crate::log::error(&format!(
                    "[plugin:{}] handle-ipc-message from '{}' trapped (disabling plugin): {trap:#}",
                    loaded.name, self.plugin_name
                ));
                loaded.unloaded = true;
                loaded.runtime = None;
                let target_name = loaded.name.clone();
                drop(target_guard);
                if let Ok(mut router) = self.ipc_router.lock() {
                    router.remove(&target_name);
                }
                Ok(Ok(Err(format!(
                    "plugin '{target_name}' trapped during IPC"
                ))))
            }
        }
    }
}
