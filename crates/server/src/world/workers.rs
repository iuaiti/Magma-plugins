use std::any::Any;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;


use crate::crash_report::Crash;
use crate::log;
use crate::wake::Wake;

use super::chunk_map::{ChunkPos, Step};
use super::light::LightEdits;
use super::loader::{Finished, Read, Source, finish};
use calcite_structures::StructureStart;
use calcite_worldgen::chunk::PoiChange;

use super::proto::{Draft, Proto};

const JAVA_THREAD_ID: u32 = 0;
const JAVA_PRIORITY: u32 = 5;
const JAVA_GROUP: &str = "main";

pub type Job = Box<dyn FnOnce() -> Generated + Send>;

pub enum Returned {
    Draft(Box<Draft>),
    Settled(Box<Proto>, LightEdits),
}

pub enum Output {
    Starts(Vec<StructureStart>),
    Chunks(Vec<(ChunkPos, Returned)>),
    Decorated(Vec<(ChunkPos, Returned)>, usize, Vec<PoiChange>),
    Proto(Box<Proto>),
    Abandoned(Vec<(ChunkPos, Returned)>, Option<Box<dyn Any + Send>>),
}

impl Output {
    fn take_crash(&mut self) -> Option<Box<dyn Any + Send>> {
        match self {
            Output::Abandoned(_, crash) => crash.take(),
            _ => None,
        }
    }
}

pub struct Generated {
    pub level: usize,
    pub step: Step,
    pub output: Output,
}

pub enum Work {
    Parse(Read),
    Generate(Job),
}

pub enum Background {
    Loaded(Finished),
    Generated(Generated),
}

impl Background {
    pub fn level(&self) -> usize {
        match self {
            Background::Loaded(finished) => finished.level,
            Background::Generated(generated) => generated.level,
        }
    }
}

pub struct Relayed(pub Box<dyn Any + Send>);

enum Sent {
    Done(Background),
    Crashed(Box<dyn Any + Send>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Crashes {
    Surface,
    Hold,
}

pub struct Results {
    receiver: Mutex<Receiver<Sent>>,
    stash: Mutex<VecDeque<Background>>,
    delayed: Mutex<Option<Box<dyn Any + Send>>>,
}

impl Results {
    fn receiver(&self) -> MutexGuard<'_, Receiver<Sent>> {
        self.receiver.lock().expect("no thread panics while it waits for chunk results")
    }

    fn stash(&self) -> MutexGuard<'_, VecDeque<Background>> {
        self.stash.lock().expect("no thread panics while it keeps chunk results")
    }

    fn delayed(&self) -> MutexGuard<'_, Option<Box<dyn Any + Send>>> {
        self.delayed.lock().expect("no thread panics while it keeps a worker's crash")
    }

    fn keep(&self, sent: Sent) -> Option<Background> {
        match sent {
            Sent::Done(result) => Some(result),
            Sent::Crashed(panic) => {
                self.delayed().get_or_insert(panic);
                None
            }
        }
    }

    fn throw_delayed(&self) {
        let delayed = self.delayed().take();
        if let Some(panic) = delayed {
            resume_unwind(Box::new(Relayed(panic)));
        }
    }

    fn take(&self, crashes: Crashes, receive: impl FnOnce(&Receiver<Sent>) -> Option<Sent>) -> Option<Background> {
        if crashes == Crashes::Surface {
            self.throw_delayed();
        }
        let stashed = self.stash().pop_front();
        if stashed.is_some() {
            return stashed;
        }
        let sent = receive(&self.receiver())?;
        let result = self.keep(sent);
        if crashes == Crashes::Surface {
            self.throw_delayed();
        }
        result
    }

    pub fn wait_for(&self, level: usize, timeout: Duration) -> Option<Background> {
        let sent = self.receiver().recv_timeout(timeout).ok()?;
        self.of_level(sent, level)
    }

    pub fn ready_for(&self, level: usize) -> Option<Background> {
        let sent = self.receiver().try_recv().ok()?;
        self.of_level(sent, level)
    }

    fn of_level(&self, sent: Sent, level: usize) -> Option<Background> {
        let result = self.keep(sent)?;
        if result.level() == level {
            return Some(result);
        }
        self.stash().push_back(result);
        None
    }
}

pub struct Workers {
    work: Sender<Work>,
    results: Arc<Results>,
}

impl Workers {
    pub fn start(dimensions: Vec<Source>, seed: i64, threads: usize, wake: &Wake) -> std::io::Result<Workers> {
        let (work, waiting) = channel::<Work>();
        let (finished, results) = channel();
        let waiting = Arc::new(Mutex::new(waiting));
        let dimensions = Arc::new(dimensions);
        for index in 0..threads {
            let waiting = Arc::clone(&waiting);
            let finished = finished.clone();
            let dimensions = Arc::clone(&dimensions);
            let wake = wake.clone();
            thread::Builder::new()
                .name(format!("Worker-Main-{index}"))
                .spawn(move || work_loop(&waiting, &finished, &dimensions, seed, &wake))?;
        }
        Ok(Workers { work, results: Arc::new(Results { receiver: Mutex::new(results), stash: Mutex::default(), delayed: Mutex::default() }) })
    }

    pub fn sender(&self) -> Sender<Work> {
        self.work.clone()
    }

    pub fn results(&self) -> Arc<Results> {
        Arc::clone(&self.results)
    }

    pub fn try_next(&self, crashes: Crashes) -> Option<Background> {
        self.results.take(crashes, |receiver| receiver.try_recv().ok())
    }

    pub fn wait(&self, timeout: Duration, crashes: Crashes) -> Option<Background> {
        self.results.take(crashes, |receiver| receiver.recv_timeout(timeout).ok())
    }
}

fn work_loop(waiting: &Mutex<Receiver<Work>>, finished: &Sender<Sent>, dimensions: &[Source], seed: i64, wake: &Wake) {
    loop {
        let next = waiting.lock().expect("a worker thread panicked").recv();
        let mut crash = None;
        let result = match next {
            Ok(Work::Parse(read)) => {
                let source = &dimensions[read.request.level];
                Some(Background::Loaded(finish(read, source, seed)))
            }
            Ok(Work::Generate(job)) => match catch_unwind(AssertUnwindSafe(job)) {
                Ok(mut generated) => {
                    crash = generated.output.take_crash();
                    Some(Background::Generated(generated))
                }
                Err(panic) => {
                    crash = Some(panic);
                    None
                }
            },
            Err(_) => return,
        };
        if let Some(panic) = &crash {
            report_caught(panic.as_ref());
        }
        let sent = result.map(Sent::Done).into_iter().chain(crash.map(Sent::Crashed));
        for message in sent {
            if finished.send(message).is_err() {
                return;
            }
        }
        wake.wake();
    }
}

fn report_caught(panic: &(dyn Any + Send)) {
    let current = thread::current();
    let name = current.name().unwrap_or_default();
    let trace = Crash::of(panic).trace();
    log::error_from(name, &format!("Caught exception in thread Thread[#{JAVA_THREAD_ID},{name},{JAVA_PRIORITY},{JAVA_GROUP}]\n{trace}"));
}
