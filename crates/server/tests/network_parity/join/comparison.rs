use std::env;
use std::net::SocketAddr;
use std::thread;

use calcite_data::packets::play::clientbound;

use crate::login::WHITELISTED;
use crate::returning::RETURNING;
use crate::tape::on_vanilla;
use crate::window::harness_failures;
use super::{Transcript, converse};

const SHOW_VARIABLE: &str = "PARITY_SHOW";
const FULL: &str = "full";
const SHOWN_WIDTH: usize = 240;
const FOLLOWING_PACKETS: usize = 4;

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    let mut failures = compare_player(vanilla, ours, WHITELISTED);
    failures.extend(compare_player(vanilla, ours, RETURNING));
    failures
}

fn compare_player(vanilla: SocketAddr, ours: SocketAddr, name: &str) -> Vec<String> {
    let (vanilla, ours) = thread::scope(|scope| {
        let vanilla = scope.spawn(|| on_vanilla(vanilla, &format!("join {name}"), || converse(vanilla, name)));
        let ours = converse(ours, name);
        (vanilla.join().expect("vanilla conversation"), ours)
    });
    compare_transcripts(&format!("join {name}"), &vanilla, &ours)
}

pub fn compare_transcripts(name: &str, vanilla: &Transcript, ours: &Transcript) -> Vec<String> {
    if let Some(show) = env::var_os(SHOW_VARIABLE) {
        let width = if show == FULL { usize::MAX } else { SHOWN_WIDTH };
        println!("{name}:");
        for packet in &vanilla.packets {
            println!("  {}", packet.chars().take(width).collect::<String>());
        }
        println!("  {} chunks", vanilla.chunks.len());
        println!("{name} ours:");
        for packet in &ours.packets {
            println!("  {}", packet.chars().take(width).collect::<String>());
        }
    }
    let mut failures = harness_failures(name, "vanilla", &vanilla.packets);
    failures.extend(harness_failures(name, "ours", &ours.packets));
    if vanilla.chunks.is_empty() {
        failures.push(format!("{name}: vanilla sent no chunks"));
    }
    let length = vanilla.packets.len().max(ours.packets.len());
    for index in 0..length {
        let left = vanilla.packets.get(index);
        let right = ours.packets.get(index);
        if left != right {
            let from = match (left, right) {
                (Some(left), Some(right)) => left
                    .chars()
                    .zip(right.chars())
                    .take_while(|(a, b)| a == b)
                    .count()
                    .saturating_sub(80),
                _ => 0,
            };
            let shown = |entry: Option<&String>| {
                entry.map_or("(nothing)".to_owned(), |entry| {
                    let window: String = entry.chars().skip(from).take(240).collect();
                    if from > 0 { format!("...{window}") } else { window }
                })
            };
            let following: String = vanilla
                .packets
                .iter()
                .skip(index + 1)
                .take(FOLLOWING_PACKETS)
                .map(|packet| format!("\n    then {}", packet.chars().take(240).collect::<String>()))
                .collect();
            if let Ok(dir) = std::env::var("PARITY_DUMP") {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(format!("{dir}/{}.{index}.vanilla", name.replace(' ', "_")), vanilla.packets.join("\n"));
                let _ = std::fs::write(format!("{dir}/{}.{index}.ours", name.replace(' ', "_")), ours.packets.join("\n"));
            }
            failures.push(format!(
                "{name}: packet {index} differs{}\n  vanilla {}{following}\n  ours    {}",
                whereabouts(&vanilla.packets, index, left.or(right)),
                shown(left),
                shown(right)
            ));
            break;
        }
    }
    let positions: Vec<_> = vanilla.chunks.keys().chain(ours.chunks.keys()).collect();
    for position in positions {
        let part = match (vanilla.chunks.get(position), ours.chunks.get(position)) {
            (Some(_), None) => Some("only vanilla sent it"),
            (None, Some(_)) => Some("only we sent it"),
            (Some(left), Some(right)) if left.heightmaps != right.heightmaps => Some("heightmaps"),
            (Some(left), Some(right)) if left.sections != right.sections => Some("sections"),
            (Some(left), Some(right)) if left.block_entities != right.block_entities => {
                Some("block entities")
            }
            (Some(left), Some(right)) if left.light != right.light => Some("light"),
            _ => None,
        };
        if let Some(part) = part {
            failures.push(format!("{name}: chunk {position:?} differs in {part}"));
            if let (Some(left), Some(right)) =
                (vanilla.chunks.get(position), ours.chunks.get(position))
                && part == "light"
            {
                failures.push(format!(
                    "  vanilla {}\n  ours    {}\n  layers  {}",
                    short(&left.light),
                    short(&right.light),
                    differing_layers(&left.light, &right.light)
                ));
            }
            if let (Some(left), Some(right)) = (vanilla.chunks.get(position), ours.chunks.get(position))
                && part == "block entities"
            {
                failures.push(format!("  vanilla {}
  ours    {}", left.block_entities, right.block_entities));
            }
            if let (Some(left), Some(right)) = (vanilla.chunks.get(position), ours.chunks.get(position))
                && part == "sections"
            {
                let from = left.sections.chars().zip(right.sections.chars()).take_while(|(a, b)| a == b).count();
                let window = |text: &str| text.chars().skip(from.saturating_sub(16)).take(64).collect::<String>();
                failures.push(format!(
                    "  from hex {from}\n  vanilla {}\n  ours    {}",
                    window(&left.sections),
                    window(&right.sections)
                ));
            }
            break;
        }
    }
    failures
}

fn whereabouts(packets: &[String], index: usize, packet: Option<&String>) -> String {
    let Some(step) = packets.iter().take(index).rev().find_map(|line| line.strip_prefix("step ")) else {
        return String::new();
    };
    let kind = packet.and_then(|packet| play_packet_name(packet)).unwrap_or("packet");
    format!(" ({kind} in step \"{step}\")")
}

fn play_packet_name(packet: &str) -> Option<&str> {
    let first = packet.split(' ').next()?;
    if first.len() != packet.len() && !first.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Some(first);
    }
    let mut id = 0usize;
    for (position, pair) in first.as_bytes().chunks(2).take(3).enumerate() {
        let byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        id |= usize::from(byte & 0x7F) << (7 * position);
        if byte & 0x80 == 0 {
            return clientbound::NAMES.get(id).copied();
        }
    }
    None
}

fn differing_layers(vanilla: &str, ours: &str) -> String {
    let layers = |text: &str| -> Vec<String> {
        let kinds = text.split('|').zip(["sky", "block"]);
        kinds.flat_map(|(kind, name)| kind.split(' ').filter(|part| !part.is_empty()).map(move |part| format!("{name} {part}")).collect::<Vec<_>>()).collect()
    };
    let (vanilla, ours) = (layers(vanilla), layers(ours));
    let label = |layer: &String| layer.split(':').next().unwrap_or_default().to_owned();
    let mut differing = Vec::new();
    for layer in &vanilla {
        match ours.iter().find(|other| label(other) == label(layer)) {
            Some(other) if other == layer => {}
            Some(other) => {
                let at = layer.bytes().zip(other.bytes()).position(|(left, right)| left != right).unwrap_or(0);
                let unlike = layer.bytes().zip(other.bytes()).filter(|(left, right)| left != right).count();
                let near = |text: &String| text.chars().skip(at.saturating_sub(8)).take(24).collect::<String>();
                differing.push(format!("{}: {unlike} nibbles from {at}, vanilla ..{}.. ours ..{}..", label(layer), near(layer), near(other)));
            }
            None => differing.push(format!("{}: only vanilla", label(layer))),
        }
    }
    for layer in &ours {
        if !vanilla.iter().any(|other| label(other) == label(layer)) {
            differing.push(format!("{}: only ours", label(layer)));
        }
    }
    differing.join("; ")
}

fn short(text: &str) -> String {
    text.split(' ')
        .map(|part| match part.split_once(':') {
            Some((bit, data)) if data.len() > 8 => format!("{bit}:{}..", &data[..8]),
            _ => part.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}
