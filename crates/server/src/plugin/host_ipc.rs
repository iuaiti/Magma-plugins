use crate::plugin::PluginRuntime;
use crate::plugin::bindings::generated::pumpkin::plugin::ipc;
use crate::plugin::state::{HostAction, PluginState};
use crate::plugin::v2::host_core::extract_immediate_ipc_actions;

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
        let target_name = loaded.name.clone();
        match loaded.runtime.as_mut() {
            None => Ok(Err(())),
            Some(PluginRuntime::V2(handle)) => {
                if handle.is_busy() {
                    return Ok(Ok(Err(format!(
                        "reentrant IPC call to plugin '{recipient}' is not supported"
                    ))));
                }
                let handle = handle.clone();
                drop(target_guard);

                let outcome = handle.send_ipc_blocking(
                    self.plugin_name.clone(),
                    message,
                    self.snapshot.clone(),
                );
                let (immediate, _) = extract_immediate_ipc_actions(outcome.actions);
                self.actions.extend(immediate);
                if outcome.trapped {
                    if let Ok(mut guard) = target.lock() {
                        guard.unloaded = true;
                        guard.runtime = None;
                    }
                    if let Ok(mut router) = self.ipc_router.lock() {
                        router.remove(&target_name);
                    }
                }
                Ok(Ok(outcome.result))
            }
            Some(PluginRuntime::V1(rt)) => {
                let Some(handle_ipc) = rt.exports.handle_ipc_message else {
                    return Ok(Err(()));
                };

                rt.store.data_mut().snapshot = self.snapshot.clone();
                let call_result =
                    handle_ipc.call(&mut rt.store, (self.plugin_name.clone(), message));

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
                            "[plugin:{target_name}] handle-ipc-message from '{}' trapped (disabling plugin): {trap:#}",
                            self.plugin_name
                        ));
                        loaded.unloaded = true;
                        loaded.runtime = None;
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
    }
}
