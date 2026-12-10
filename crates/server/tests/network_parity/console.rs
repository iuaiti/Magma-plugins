use std::fs;
use std::path::Path;

use super::chat::SPAM_ECHO;
use super::command_order::sorted_rule_choices;
use super::functions::masked_game_time;
use super::network_threads::{probes, without_probes};

const READY: &str = "]: Done (";
const TIMING_DEPENDENT: [&str; 7] = [
    "Something's taking too long!",
    SPAM_ECHO,
    "Can't keep up!",
    "Sprint completed with",
    "handleDisconnection() called twice",
    "Failed to deliver packet, sending fallback",
    "tried to set invalid beacon effects",
];
const NOT_PORTED: [&str; 3] = [
    "Error sending packet clientbound/minecraft:disconnect",
    "Flushed metrics to ",
    "Negative index in crash report handler",
];
const LOOPBACK: &str = "/127.0.0.1:";
const IDENTITY_HASHED: [&str; 3] = ["$1@", "Packet@", "BlockHitResult@"];
const SCORES_HEADER_MIDDLE: &str = " has ";
const SCORES_HEADER_END: &str = " score(s):";
const STACK_FRAME: &str = "	at ";
const STACK_ELLIPSIS: &str = "	... ";
const CONNECTION_RESET: &str = "Internal Exception: io.netty.channel.unix.Errors$NativeIoException: recvAddress(..) failed with error(-104): Connection reset by peer";
const CLOSED: &str = "Disconnected";
const LOST_CONNECTION: &str = " lost connection: ";
const NETWORK_PREFIX: &str = "[Netty ";
const STDOUT_LOG: &str = "stdout.log";
const AUTHENTICATOR_PREFIX: &str = "[User Authenticator #";
const HARNESS_FOLDER: &str = "/crates/server/tests/network_parity/";
const REPOSITORY: &str = "<repository>";
const POOLED_THREADS: [&str; 2] = ["[Worker-Main-", "[Chat-Filter-Worker-"];
const CONTEXT_KEYS: &str = " in context [";

pub fn compare(vanilla: &Path, ours: &Path) -> Vec<String> {
    let vanilla_records = records(vanilla);
    let our_records = records(ours);
    let mut failures = Vec::new();
    for thread in [Thread::Server, Thread::Network, Thread::Authenticator] {
        let pick = |records: &[String]| -> Vec<String> {
            records
                .iter()
                .filter(|record| Thread::of(record) == thread)
                .cloned()
                .collect()
        };
        failures.extend(compare_records(&pick(&vanilla_records), &pick(&our_records)));
    }
    failures
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Thread {
    Server,
    Network,
    Authenticator,
}

impl Thread {
    fn of(record: &str) -> Thread {
        if record.starts_with(NETWORK_PREFIX) {
            Thread::Network
        } else if record.starts_with(AUTHENTICATOR_PREFIX) {
            Thread::Authenticator
        } else {
            Thread::Server
        }
    }
}

fn compare_records(vanilla_records: &[String], our_records: &[String]) -> Vec<String> {
    let line = vanilla_records
        .iter()
        .zip(our_records.iter())
        .position(|(left, right)| !same(left, right))
        .unwrap_or_else(|| vanilla_records.len().min(our_records.len()));
    if line == vanilla_records.len() && line == our_records.len() {
        return Vec::new();
    }
    let window = |records: &[String]| {
        records
            .iter()
            .skip(line.saturating_sub(2))
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n    ")
    };
    vec![format!(
        "the console differs at record {line}\n  vanilla:\n    {}\n  ours:\n    {}",
        window(vanilla_records),
        window(our_records)
    )]
}

fn same(vanilla: &str, ours: &str) -> bool {
    if vanilla == ours {
        return true;
    }
    match (vanilla.split_once(LOST_CONNECTION), ours.split_once(LOST_CONNECTION)) {
        (Some((who, reason)), Some((our_who, _))) => who == our_who && reason == CLOSED,
        _ => false,
    }
}

fn records(dir: &Path) -> Vec<String> {
    let text = fs::read_to_string(dir.join(STDOUT_LOG)).unwrap_or_default();
    let probes = probes(dir);
    let mut records: Vec<String> = Vec::new();
    for line in text.lines() {
        if starts_record(line) {
            records.push(line[11..].to_owned());
        } else if line.starts_with(STACK_FRAME) || line.starts_with(STACK_ELLIPSIS) {
            continue;
        } else if let Some(last) = records.last_mut() {
            last.push('\n');
            last.push_str(line);
        }
    }
    let ready = records
        .iter()
        .position(|record| record.contains(READY))
        .map_or(records.len(), |index| index + 1);
    let records = records
        .split_off(ready)
        .into_iter()
        .filter(|record| {
            !TIMING_DEPENDENT
                .iter()
                .chain(&NOT_PORTED)
                .any(|skipped| record.contains(skipped))
        })
        .map(|record| normalize(&without_probes(&record, probes)))
        .collect();
    settled_self_kicks(sorted_score_entries(sorted_level_saves(records)))
}

const LEVEL_SAVE: &str = "Saving chunks for level";

fn sorted_level_saves(mut records: Vec<String>) -> Vec<String> {
    for run in records.chunk_by_mut(|left, right| left.contains(LEVEL_SAVE) && right.contains(LEVEL_SAVE)) {
        run.sort_unstable();
    }
    records
}

const LEFT_THE_GAME: &str = " left the game";
const KICKED: &str = ": Kicked ";

fn kick_part(record: &str) -> Option<usize> {
    if record.contains(LOST_CONNECTION) {
        Some(0)
    } else if record.ends_with(LEFT_THE_GAME) {
        Some(1)
    } else if record.contains(KICKED) {
        Some(2)
    } else {
        None
    }
}

fn settled_self_kicks(mut records: Vec<String>) -> Vec<String> {
    for index in 0..records.len().saturating_sub(2) {
        let window = &mut records[index..index + 3];
        let mut parts: Vec<Option<usize>> = window.iter().map(|record| kick_part(record)).collect();
        parts.sort_unstable();
        if parts == [Some(0), Some(1), Some(2)] {
            window.sort_by_key(|record| kick_part(record));
        }
    }
    records
}

fn sorted_score_entries(mut records: Vec<String>) -> Vec<String> {
    for index in 0..records.len() {
        let end = (index + 1 + score_count(&records[index])).min(records.len());
        records[index + 1..end].sort_unstable();
    }
    records
}

fn score_count(record: &str) -> usize {
    record
        .strip_suffix(SCORES_HEADER_END)
        .and_then(|head| head.rsplit_once(SCORES_HEADER_MIDDLE))
        .and_then(|(_, count)| count.parse().ok())
        .unwrap_or(0)
}

fn starts_record(line: &str) -> bool {
    let bytes = line.as_bytes();
    bytes.len() > 11
        && bytes[0] == b'['
        && bytes[3] == b':'
        && bytes[6] == b':'
        && bytes[9] == b']'
        && bytes[10] == b' '
}

fn normalize(record: &str) -> String {
    let out = record.replace(CONNECTION_RESET, CLOSED);
    let mut masked = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(start) = rest.find(LOOPBACK) {
        let after = start + LOOPBACK.len();
        masked.push_str(&rest[..after]);
        masked.push_str("port");
        let digits = rest[after..]
            .find(|character: char| !character.is_ascii_digit())
            .map_or(rest.len(), |end| after + end);
        rest = &rest[digits..];
    }
    masked.push_str(rest);
    let timed = super::profiling::masked_profiling(&masked);
    sorted_context_keys(&sorted_rule_choices(&super::debug_trace::masked_trace_name(&masked_game_time(&masked_worker(&masked_identity(&masked_repository(&timed)))))))
}

fn sorted_context_keys(record: &str) -> String {
    let mut sorted = String::with_capacity(record.len());
    let mut rest = record;
    while let Some(start) = rest.find(CONTEXT_KEYS) {
        let open = start + CONTEXT_KEYS.len();
        let Some(close) = rest[open..].find(']') else {
            break;
        };
        let mut keys: Vec<&str> = rest[open..open + close].split(", ").collect();
        keys.sort_unstable_by_key(|key| key.trim_start_matches('!'));
        sorted.push_str(&rest[..open]);
        sorted.push_str(&keys.join(", "));
        rest = &rest[open + close..];
    }
    sorted.push_str(rest);
    sorted
}

fn masked_repository(record: &str) -> String {
    let mut masked = String::with_capacity(record.len());
    let mut rest = record;
    while let Some(folder) = rest.find(HARNESS_FOLDER) {
        let root = rest[..folder].rfind(|character: char| character.is_whitespace() || character == '>').map_or(0, |end| end + 1);
        masked.push_str(&rest[..root]);
        masked.push_str(REPOSITORY);
        masked.push_str(HARNESS_FOLDER);
        rest = &rest[folder + HARNESS_FOLDER.len()..];
    }
    masked.push_str(rest);
    masked
}

fn masked_identity(record: &str) -> String {
    IDENTITY_HASHED.iter().fold(record.to_owned(), |record, marker| masked_hash(&record, marker))
}

fn masked_hash(record: &str, marker: &str) -> String {
    let mut masked = String::with_capacity(record.len());
    let mut rest = record;
    while let Some(start) = rest.find(marker) {
        let after = start + marker.len();
        masked.push_str(&rest[..after]);
        masked.push_str("hash");
        let digits = rest[after..].find(|character: char| !character.is_ascii_hexdigit()).map_or(rest.len(), |end| after + end);
        rest = &rest[digits..];
    }
    masked.push_str(rest);
    masked
}

fn masked_worker(record: &str) -> String {
    let Some((prefix, rest)) = POOLED_THREADS.iter().find_map(|prefix| record.strip_prefix(prefix).map(|rest| (prefix, rest))) else {
        return record.to_owned();
    };
    let digits = rest.find(|character: char| !character.is_ascii_digit()).unwrap_or(rest.len());
    format!("{prefix}N{}", &rest[digits..])
}
