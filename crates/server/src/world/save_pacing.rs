use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub enum Next<M> {
    Received(M),
    Deferred(M),
    Closed,
}

pub struct Pacing<M> {
    deferred: VecDeque<M>,
    rest_until: Instant,
}

impl<M> Pacing<M> {
    pub fn new() -> Pacing<M> {
        Pacing { deferred: VecDeque::new(), rest_until: Instant::now() }
    }

    pub fn next(&mut self, waiting: &Receiver<M>) -> Next<M> {
        loop {
            let now = Instant::now();
            if now >= self.rest_until
                && let Some(deferred) = self.deferred.pop_front()
            {
                return Next::Deferred(deferred);
            }
            let received = if self.deferred.is_empty() {
                waiting.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                waiting.recv_timeout(self.rest_until.saturating_duration_since(now))
            };
            match received {
                Ok(message) => return Next::Received(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Next::Closed,
            }
        }
    }

    pub fn resting(&self) -> bool {
        !self.deferred.is_empty() || Instant::now() < self.rest_until
    }

    pub fn defer(&mut self, message: M) {
        self.deferred.push_back(message);
    }

    pub fn rest(&mut self, rest: Duration) {
        self.rest_until = Instant::now() + rest;
    }

    pub fn take_matching(&mut self, matches: impl Fn(&M) -> bool) -> Vec<M> {
        let (taken, kept): (VecDeque<M>, VecDeque<M>) = self.deferred.drain(..).partition(|message| matches(message));
        self.deferred = kept;
        taken.into()
    }

    pub fn take_all(&mut self) -> Vec<M> {
        self.deferred.drain(..).collect()
    }
}
