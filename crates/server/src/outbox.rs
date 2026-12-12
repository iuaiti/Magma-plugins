#![forbid(unsafe_code)]
#![deny(clippy::all)]

use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use crate::messages::Command;

thread_local! {
    static GAME_THREAD: Cell<bool> = const { Cell::new(false) };
    static BYPASS_PACKET_EVENTS: Cell<bool> = const { Cell::new(false) };
}

pub fn mark_game_thread() {
    GAME_THREAD.with(|game| game.set(true));
}

fn on_game_thread() -> bool {
    GAME_THREAD.with(Cell::get)
}

/// Handler-generated sends bypass only packet-sent interception, including sends to other players.
/// Drop restores nested scopes even if a handler unwinds.
pub(crate) fn without_packet_events<T>(run: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            BYPASS_PACKET_EVENTS.with(|flag| flag.set(self.0));
        }
    }
    let _restore = Restore(BYPASS_PACKET_EVENTS.with(|flag| flag.replace(true)));
    run()
}

#[derive(Default)]
struct Queue {
    commands: Vec<Command>,
    held: bool,
    woken: bool,
    closed: bool,
}

#[derive(Default)]
struct State {
    queue: Mutex<Queue>,
    ready: Notify,
}

#[derive(Clone, Default)]
pub struct Outbox(Arc<State>);

#[derive(Debug)]
pub struct Closed;

impl Outbox {
    pub fn new() -> Outbox {
        Outbox::default()
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.0.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn send(&self, command: Command) -> Result<(), Closed> {
        let mut queue = self.queue();
        if queue.closed {
            return Err(Closed);
        }
        let command = if BYPASS_PACKET_EVENTS.with(Cell::get) {
            Command::BypassPacketEvents(Box::new(command))
        } else {
            command
        };
        queue.commands.push(command);
        if !queue.woken && !(queue.held && on_game_thread()) {
            queue.woken = true;
            drop(queue);
            self.0.ready.notify_one();
        }
        Ok(())
    }

    pub fn hold(&self) {
        self.queue().held = true;
    }

    pub fn release(&self) {
        let mut queue = self.queue();
        queue.held = false;
        if !queue.woken && !queue.commands.is_empty() {
            queue.woken = true;
            drop(queue);
            self.0.ready.notify_one();
        }
    }

    pub fn take(&self) -> Vec<Command> {
        std::mem::take(&mut self.queue().commands)
    }

    pub(crate) fn swap(&self, spare: &mut Vec<Command>) {
        let mut queue = self.queue();
        queue.woken = false;
        std::mem::swap(&mut queue.commands, spare);
    }

    pub(crate) async fn ready(&self) {
        self.0.ready.notified().await;
    }

    pub(crate) fn close(&self) {
        let mut queue = self.queue();
        queue.closed = true;
        queue.commands.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_event_bypass_is_nested_and_restored_on_unwind() {
        let outbox = Outbox::new();
        without_packet_events(|| {
            outbox.send(Command::Send(vec![1])).expect("open");
            without_packet_events(|| outbox.send(Command::Send(vec![2])).expect("open"));
            outbox.send(Command::Send(vec![3])).expect("open");
        });
        let commands = outbox.take();
        assert_eq!(commands.len(), 3);
        assert!(
            commands
                .into_iter()
                .all(|command| matches!(command, Command::BypassPacketEvents(_)))
        );

        without_packet_events(|| {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                without_packet_events(|| panic!("nested handler unwind"));
            }));
            outbox.send(Command::Send(vec![4])).expect("open");
        });
        assert!(matches!(
            outbox.take().as_slice(),
            [Command::BypassPacketEvents(_)]
        ));
        outbox.send(Command::Send(vec![5])).expect("open");
        assert!(matches!(outbox.take().as_slice(), [Command::Send(packet)] if packet == &[5]));
    }
}
