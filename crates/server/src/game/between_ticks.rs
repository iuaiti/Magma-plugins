use std::thread;
use std::time::Duration;
use crate::clock::Moment;

use super::Game;
use super::play::Followup;
use std::rc::Rc;

use super::commands::CommandSource;
use crate::messages::{ConnectionId, RconRequest};

const OVERDUE_TICKS: u64 = 3;

pub(super) struct ServerTask {
    tick: u64,
    work: Work,
}

enum Work {
    Player(ConnectionId, Followup),
    Rcon(RconRequest),
    Management(crate::management::ManagementRequest),
    Plugin { plugin_id: usize, task_id: u32 },
}

struct Wait {
    next_tick: Moment,
    delayed_until: Moment,
    may_have_delayed: bool,
    sprinting: bool,
    tickets_released: bool,
}

impl Wait {
    fn have_time(&self) -> bool {
        Moment::now() < if self.may_have_delayed { self.delayed_until } else { self.next_tick }
    }
}

impl Game {
    pub(super) fn submit_task(&mut self, origin: ConnectionId, followup: Followup) {
        self.tasks.push_back(ServerTask { tick: self.tick_count, work: Work::Player(origin, followup) });
    }

    pub(super) fn submit_rcon(&mut self, request: RconRequest) {
        self.tasks.push_back(ServerTask { tick: self.tick_count, work: Work::Rcon(request) });
    }

    pub(super) fn submit_management(&mut self, request: crate::management::ManagementRequest) {
        self.tasks.push_back(ServerTask { tick: self.tick_count, work: Work::Management(request) });
    }

    pub(super) fn submit_plugin_task(&mut self, plugin_id: usize, task_id: u32) {
        self.tasks.push_back(ServerTask {
            tick: self.tick_count,
            work: Work::Plugin { plugin_id, task_id },
        });
    }

    fn run_rcon(&mut self, request: RconRequest) {
        self.rcon_output.borrow_mut().clear();
        let source = CommandSource::rcon(&self.shared.world);
        self.perform_prefixed_command(Rc::new(source), &request.command);
        let _ = request.reply.send(std::mem::take(&mut *self.rcon_output.borrow_mut()));
    }

    pub(super) fn wait_until_next_tick(&mut self, next_tick: Moment, tick_nanos: u64, sprinting: bool) {
        let mut wait = Wait {
            next_tick,
            delayed_until: (Moment::now() + Duration::from_nanos(tick_nanos)).max(next_tick),
            may_have_delayed: true,
            sprinting,
            tickets_released: false,
        };
        while self.poll_task(&mut wait) {}
        if self.is_headless() {
            return;
        }
        while wait.have_time() {
            if !self.poll_task(&mut wait) {
                let parked = Moment::now();
                thread::park_timeout(wait.next_tick.real_since(parked));
                self.debug.tick_time.idled(parked);
            }
        }
    }

    fn poll_task(&mut self, wait: &mut Wait) -> bool {
        self.receive_events();
        let ran = self.run_server_task(wait) || ((wait.sprinting || wait.have_time()) && (self.release_tickets_once(wait) || self.poll_chunk_report() || self.poll_chunk_task() || self.poll_light()));
        wait.may_have_delayed = ran;
        ran
    }

    fn release_tickets_once(&mut self, wait: &mut Wait) -> bool {
        if wait.tickets_released {
            return false;
        }
        wait.tickets_released = true;
        self.release_staged_tickets();
        true
    }

    fn run_server_task(&mut self, wait: &Wait) -> bool {
        let Some(task) = self.tasks.front() else {
            return false;
        };
        if task.tick + OVERDUE_TICKS >= self.tick_count && !wait.have_time() {
            return false;
        }
        let Some(task) = self.tasks.pop_front() else {
            return false;
        };
        match task.work {
            Work::Player(origin, followup) => self.follow_up(origin, followup),
            Work::Rcon(request) => self.run_rcon(request),
            Work::Management(request) => self.run_management(request),
            Work::Plugin { plugin_id, task_id } => self.run_plugin_task(plugin_id, task_id),
        }
        self.recompute_every_reshaped_path();
        true
    }
}
