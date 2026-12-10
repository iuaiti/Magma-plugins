use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::io::{BufReader, BufWriter, ErrorKind, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::Serialize;
use serde::de::DeserializeOwned;
use calcite_bot::{Ending, Exchange};
use calcite_data::VERSION_ID;

use super::join::Transcript;
use super::raw::{Taken, replay};
use super::tape_key::group_key;

const VANILLA_VARIABLE: &str = "PARITY_VANILLA";
const LIVE: &str = "live";
const RECORD: &str = "record";
const TAPES: &str = "calcite-tapes";
const HOME: &str = "HOME";
const UNTAPED: [&str; 1] = ["online"];
const LOCK: &str = "lock";
const RECORDING: &str = "recording-";
const PROCESSES: &str = "/proc";
pub const COMPLETE: &str = "complete";
const ENTRIES: &str = "entries";

pub struct Tape {
    pub dir: PathBuf,
    target: PathBuf,
    pub replaying: bool,
    counters: Mutex<HashMap<String, usize>>,
}

static PLAYING: Mutex<Vec<(SocketAddr, Arc<Tape>)>> = Mutex::new(Vec::new());

pub trait Taped: Sized {
    type Stored: Serialize + DeserializeOwned;
    fn store(&self) -> Self::Stored;
    fn restore(stored: Self::Stored) -> Self;
}

impl Taped for Transcript {
    type Stored = Vec<Taken>;

    fn store(&self) -> Vec<Taken> {
        self.raw_events()
    }

    fn restore(stored: Vec<Taken>) -> Transcript {
        replay(stored)
    }
}

impl<T: Taped> Taped for Vec<T> {
    type Stored = Vec<T::Stored>;

    fn store(&self) -> Self::Stored {
        self.iter().map(Taped::store).collect()
    }

    fn restore(stored: Self::Stored) -> Self {
        stored.into_iter().map(T::restore).collect()
    }
}

impl<A: Taped, B: Taped> Taped for (A, B) {
    type Stored = (A::Stored, B::Stored);

    fn store(&self) -> Self::Stored {
        (self.0.store(), self.1.store())
    }

    fn restore((a, b): Self::Stored) -> Self {
        (A::restore(a), B::restore(b))
    }
}

impl Taped for &'static str {
    type Stored = String;

    fn store(&self) -> String {
        (*self).to_owned()
    }

    fn restore(stored: String) -> &'static str {
        Box::leak(stored.into_boxed_str())
    }
}

impl Taped for Exchange {
    type Stored = (Vec<u8>, u8);

    fn store(&self) -> Self::Stored {
        let ending = match self.ending {
            Ending::Closed => 0,
            Ending::Reset => 1,
            Ending::StillOpen => 2,
        };
        (self.received.clone(), ending)
    }

    fn restore((received, ending): Self::Stored) -> Exchange {
        let ending = match ending {
            0 => Ending::Closed,
            1 => Ending::Reset,
            _ => Ending::StillOpen,
        };
        Exchange { received, ending }
    }
}

impl Taped for String {
    type Stored = String;

    fn store(&self) -> String {
        self.clone()
    }

    fn restore(stored: String) -> String {
        stored
    }
}

pub fn records(address: SocketAddr) -> bool {
    PLAYING.lock().expect("no tape user panicked").iter().any(|(at, tape)| *at == address && !tape.replaying)
}

pub fn on_vanilla<T: Taped>(address: SocketAddr, label: &str, live: impl FnOnce() -> T) -> T {
    let playing = PLAYING.lock().expect("no tape user panicked");
    let Some(tape) = playing.iter().find(|(at, _)| *at == address).map(|(_, tape)| Arc::clone(tape)) else {
        drop(playing);
        return live();
    };
    drop(playing);
    let entry = tape.entry(label);
    if tape.replaying {
        let file = fs::File::open(&entry).unwrap_or_else(|error| panic!("the tape has {}: {error}", entry.display()));
        return T::restore(serde_json::from_reader(GzDecoder::new(BufReader::new(file))).expect("tapes hold what was stored"));
    }
    let value = live();
    let file = fs::File::create(&entry).expect("the tape is writable");
    let mut encoder = GzEncoder::new(BufWriter::new(file), Compression::fast());
    serde_json::to_writer(&mut encoder, &value.store()).expect("taped values serialize");
    encoder.finish().expect("the tape is writable").flush().expect("the tape is writable");
    value
}

impl Tape {
    pub fn wanted() -> bool {
        env::var(VANILLA_VARIABLE).unwrap_or_default() != LIVE
    }

    pub fn ready(group: &str) -> bool {
        Tape::wanted_for(group) && env::var(VANILLA_VARIABLE).unwrap_or_default() != RECORD && keyed_dir(group).join(COMPLETE).is_file()
    }

    fn wanted_for(group: &str) -> bool {
        Tape::wanted() && !UNTAPED.contains(&group)
    }

    pub fn for_group(group: &str, fresh: bool) -> Option<Tape> {
        if !Tape::wanted_for(group) {
            return None;
        }
        let keyed = keyed_dir(group);
        if !fresh && Tape::ready(group) {
            mark_used(&keyed);
            return Some(Tape {
                dir: keyed.clone(),
                target: keyed,
                replaying: true,
                counters: Mutex::new(HashMap::new()),
            });
        }
        if !lock(&keyed) {
            return None;
        }
        let recording = keyed.with_extension(format!("{RECORDING}{}", process::id()));
        if recording.exists() {
            fs::remove_dir_all(&recording).expect("an old recording can be removed");
        }
        fs::create_dir_all(recording.join(ENTRIES)).expect("the tape folder can be created");
        Some(Tape {
            dir: recording,
            target: keyed,
            replaying: false,
            counters: Mutex::new(HashMap::new()),
        })
    }

    pub fn play(self, vanilla: SocketAddr) -> Arc<Tape> {
        let tape = Arc::new(self);
        PLAYING.lock().expect("no tape user panicked").push((vanilla, Arc::clone(&tape)));
        tape
    }

    pub fn stop(vanilla: SocketAddr) {
        PLAYING.lock().expect("no tape user panicked").retain(|(at, _)| *at != vanilla);
    }

    pub fn complete(&self) {
        fs::write(self.dir.join(COMPLETE), "").expect("the tape is writable");
        if self.target.exists() {
            fs::remove_dir_all(&self.target).expect("an older tape can be replaced");
        }
        fs::rename(&self.dir, &self.target).expect("the tape can be moved into place");
    }

    fn entry(&self, label: &str) -> PathBuf {
        let name: String = label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let mut counters = self.counters.lock().expect("no tape user panicked");
        let count = counters.entry(name.clone()).or_insert(0);
        *count += 1;
        self.dir.join(ENTRIES).join(format!("{name}-{count}.json.gz"))
    }
}

impl Drop for Tape {
    fn drop(&mut self) {
        if !self.replaying {
            if self.dir.exists()
                && let Err(error) = fs::remove_dir_all(&self.dir)
            {
                eprintln!("the unfinished recording {} can't be removed: {error}", self.dir.display());
            }
            unlock(&self.target.with_extension(LOCK));
        }
    }
}

fn mark_used(keyed: &Path) {
    let marker = keyed.join(COMPLETE);
    if let Err(error) = fs::File::options().write(true).open(&marker).and_then(|file| file.set_modified(SystemTime::now())) {
        eprintln!("the tape marker {} can't be touched: {error}", marker.display());
    }
}

fn unlock(lock: &Path) {
    if let Err(error) = fs::remove_file(lock)
        && error.kind() != ErrorKind::NotFound
    {
        eprintln!("the tape lock {} can't be removed: {error}", lock.display());
    }
}

pub fn shelf() -> PathBuf {
    let home = env::var_os(HOME).expect("HOME is set");
    Path::new(&home).join(TAPES).join(VERSION_ID)
}

pub fn keyed_dir(group: &str) -> PathBuf {
    static KEYS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
    let key = *KEYS.lock().expect("no tape user panicked").entry(group.to_owned()).or_insert_with(|| group_key(group));
    shelf().join(group).join(format!("{key:016x}"))
}

fn lock(keyed: &Path) -> bool {
    fs::create_dir_all(keyed.parent().expect("a tape sits in its group folder")).expect("the tape shelf can be created");
    let lock = keyed.with_extension(LOCK);
    for _ in 0..2 {
        match fs::OpenOptions::new().write(true).create_new(true).open(&lock) {
            Ok(mut file) => {
                file.write_all(process::id().to_string().as_bytes()).expect("the lock is writable");
                return true;
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                let holder = fs::read_to_string(&lock).unwrap_or_default();
                if Path::new(PROCESSES).join(holder.trim()).exists() && !holder.trim().is_empty() {
                    return false;
                }
                unlock(&lock);
            }
            Err(error) => panic!("the tape lock can't be taken: {error}"),
        }
    }
    false
}
