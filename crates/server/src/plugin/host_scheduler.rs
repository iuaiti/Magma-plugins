use std::collections::BTreeMap;

use crate::plugin::bindings::generated::pumpkin::plugin::scheduler::Host;
use crate::plugin::state::{HostAction, PluginState};

#[derive(Debug, Clone)]
pub struct ScheduledTask {
    pub handler_id: u32,
    pub next_tick: u64,
    pub period: Option<u64>,
}

#[derive(Debug, Default)]
pub struct SchedulerTable {
    tasks: BTreeMap<(usize, u32), ScheduledTask>,
    pending_oneshot: BTreeMap<(usize, u32), u32>,
}

impl SchedulerTable {
    pub fn schedule(
        &mut self,
        plugin_id: usize,
        task_id: u32,
        handler_id: u32,
        current_tick: u64,
        delay_ticks: u64,
        period_ticks: Option<u64>,
    ) {
        let next_tick = current_tick.saturating_add(delay_ticks.max(1));
        self.tasks.insert(
            (plugin_id, task_id),
            ScheduledTask {
                handler_id,
                next_tick,
                period: period_ticks.map(|period| period.max(1)),
            },
        );
    }

    pub fn cancel(&mut self, plugin_id: usize, task_id: u32) {
        self.tasks.remove(&(plugin_id, task_id));
        self.pending_oneshot.remove(&(plugin_id, task_id));
    }

    pub fn remove_plugin(&mut self, plugin_id: usize) {
        self.tasks.retain(|&(pid, _), _| pid != plugin_id);
        self.pending_oneshot.retain(|&(pid, _), _| pid != plugin_id);
    }

    pub fn has_tasks(&self) -> bool {
        !self.tasks.is_empty() || !self.pending_oneshot.is_empty()
    }

    pub fn drain_due(&mut self, current_tick: u64) -> Vec<(usize, u32)> {
        let due_keys: Vec<(usize, u32)> = self
            .tasks
            .iter()
            .filter(|(_, task)| task.next_tick <= current_tick)
            .map(|(&key, _)| key)
            .collect();

        for &key in &due_keys {
            if let Some(task) = self.tasks.get_mut(&key) {
                match task.period {
                    Some(period) => task.next_tick = current_tick.saturating_add(period),
                    None => {
                        let handler_id = task.handler_id;
                        self.tasks.remove(&key);
                        self.pending_oneshot.insert(key, handler_id);
                    }
                }
            }
        }
        due_keys
    }

    pub fn take_handler_for(&mut self, plugin_id: usize, task_id: u32) -> Option<u32> {
        let key = (plugin_id, task_id);
        self.tasks
            .get(&key)
            .map(|task| task.handler_id)
            .or_else(|| self.pending_oneshot.remove(&key))
    }

    #[cfg(test)]
    pub fn is_scheduled(&self, plugin_id: usize, task_id: u32) -> bool {
        self.tasks.contains_key(&(plugin_id, task_id))
    }
}

impl Host for PluginState {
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
