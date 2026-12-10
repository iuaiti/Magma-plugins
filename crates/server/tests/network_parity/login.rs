use std::env;
use std::net::SocketAddr;
use std::thread;

use calcite_bot::{Client, Event};
use calcite_data::PROTOCOL_VERSION;
use calcite_data::packets::configuration::clientbound as configuration_out;
use calcite_data::packets::login::clientbound as login_out;
use calcite_protocol::configuration::{self, KnownPack};
use calcite_protocol::handshake::Intent;
use calcite_protocol::{Compressor, Reader, login, write_utf, write_varint};

use super::clock;
use super::tape::on_vanilla;
use super::intention;
use super::normalize::brand_unnamed;
use super::online::{self, Key};
use super::players::{BAN_EXPIRED, BAN_IN_GMT, BAN_ROLLED_OVER, BANNED, BANNED_FOREVER, OPERATOR};
use super::registry_order::registry_data_with_identity_maps_sorted;
use super::services::MockServices;
use super::waits::KICK;

pub const WHITELISTED: &str = "Parity";
const SESSION_ID_LENGTH: usize = 16;
const MAX_STRING: usize = 32767;
const SHOWN_HEX: usize = 240;
const SHOW_VARIABLE: &str = "PARITY_SHOW";
const TAGS_PREFIX: &str = "update_tags ";

pub enum Send {
    Packet(Vec<u8>),
    Raw(Vec<u8>),
}

pub struct Scenario {
    pub name: &'static str,
    pub login: Vec<Vec<u8>>,
    pub key: Option<Key<'static>>,
    pub before_acknowledging: Vec<Send>,
    pub acknowledge: bool,
    pub configuration: Vec<Send>,
    pub reply_packs: bool,
    pub reaches_registries: bool,
}

impl Scenario {
    pub fn new(name: &'static str, login: Vec<Vec<u8>>) -> Scenario {
        Scenario {
            name,
            login,
            key: None,
            before_acknowledging: Vec::new(),
            acknowledge: true,
            configuration: Vec::new(),
            reply_packs: true,
            reaches_registries: false,
        }
    }

    fn in_configuration(name: &'static str, configuration: Vec<Send>) -> Scenario {
        Scenario {
            configuration,
            reply_packs: false,
            ..Scenario::new(name, vec![hello(WHITELISTED)])
        }
    }
}

pub fn hello(name: &str) -> Vec<u8> {
    login::hello(name, 0).expect("test names are short")
}

fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    out
}

fn identifier(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_utf(&mut out, text, MAX_STRING).expect("short identifier");
    out
}

fn compressed(declared: i32, payload: &[u8]) -> Vec<u8> {
    let mut zlib = Vec::new();
    Compressor::default()
        .encode(payload, 0, &mut zlib)
        .expect("small payload");
    let mut reader = Reader::new(&zlib);
    reader.varint().expect("length prefix");
    let mut out = Vec::new();
    write_varint(&mut out, declared);
    out.extend_from_slice(&zlib[zlib.len() - reader.remaining()..]);
    out
}

fn scenarios() -> Vec<Scenario> {
    let mut long_name = Vec::new();
    write_varint(&mut long_name, 0);
    write_utf(&mut long_name, "SeventeenLetters1", MAX_STRING).expect("short");
    long_name.extend_from_slice(&[0; 16]);
    let mut trailing = hello(WHITELISTED);
    trailing.extend_from_slice(&[1, 2, 3]);
    let mut cookie = identifier("minecraft:cookie");
    cookie.push(0);
    let core = KnownPack {
        namespace: "minecraft".to_owned(),
        id: "core".to_owned(),
        version: calcite_data::VERSION_ID.to_owned(),
    };
    let three_hundred = vec![7u8; 300];
    vec![
        Scenario {
            reaches_registries: true,
            ..Scenario::new("whitelisted player", vec![hello(WHITELISTED)])
        },
        Scenario::new("player not on the whitelist", vec![hello("Stranger")]),
        Scenario {
            reaches_registries: true,
            ..Scenario::new("operator not on the whitelist", vec![hello(OPERATOR)])
        },
        Scenario::new("banned player", vec![hello(BANNED)]),
        Scenario::new("player banned forever", vec![hello(BANNED_FOREVER)]),
        Scenario::new("player whose ban expired", vec![hello(BAN_EXPIRED)]),
        Scenario::new("player whose expired ban is gone", vec![hello(BAN_EXPIRED)]),
        Scenario::new("ban expiring on a rolled over date", vec![hello(BAN_ROLLED_OVER)]),
        Scenario::new("ban expiring in a GMT zone", vec![hello(BAN_IN_GMT)]),
        Scenario::new("empty name", vec![hello("")]),
        Scenario::new("space in name", vec![hello("Bad Name")]),
        Scenario::new("name too long", vec![long_name]),
        Scenario::new("hello with extra bytes", vec![trailing]),
        Scenario::new("two hellos", vec![hello(WHITELISTED), hello(WHITELISTED)]),
        Scenario::new(
            "acknowledged too early",
            vec![hello(WHITELISTED), login::login_acknowledged()],
        ),
        Scenario::new("acknowledged first", vec![login::login_acknowledged()]),
        Scenario::new("key without hello", vec![packet(1, &[0, 0])]),
        Scenario::new("custom query answer", vec![packet(2, &[0])]),
        Scenario::new("login cookie response", vec![packet(4, &cookie)]),
        Scenario::new("unknown login packet", vec![packet(9, &[])]),
        Scenario::new(
            "packet id too big",
            vec![vec![0xff, 0xff, 0xff, 0xff, 0xff, 0x01]],
        ),
        Scenario {
            before_acknowledging: vec![Send::Packet(packet(9, &[]))],
            acknowledge: false,
            ..Scenario::new(
                "unknown packet instead of acknowledging",
                vec![hello(WHITELISTED)],
            )
        },
        Scenario::in_configuration(
            "configuration cookie response",
            vec![Send::Packet(packet(1, &cookie))],
        ),
        Scenario::in_configuration(
            "unknown configuration packet",
            vec![Send::Packet(packet(0x7f, &[]))],
        ),
        Scenario::in_configuration(
            "keep alive with extra bytes",
            vec![Send::Packet(packet(4, &[0; 9]))],
        ),
        Scenario::in_configuration(
            "unexpected keep alive",
            vec![Send::Packet(configuration::keep_alive_reply(5))],
        ),
        Scenario::in_configuration(
            "code of conduct accepted unasked",
            vec![Send::Packet(packet(9, &[]))],
        ),
        Scenario::in_configuration(
            "compressed below threshold",
            vec![Send::Raw(compressed(1, &[9]))],
        ),
        Scenario::in_configuration(
            "compressed above maximum",
            vec![Send::Raw(compressed(8_388_609, &three_hundred))],
        ),
        Scenario::in_configuration(
            "compressed length mismatch",
            vec![Send::Raw(compressed(301, &three_hundred))],
        ),
        Scenario::in_configuration(
            "empty packet is ignored",
            vec![Send::Raw(vec![0]), Send::Packet(packet(1, &cookie))],
        ),
        Scenario {
            reply_packs: false,
            reaches_registries: true,
            configuration: vec![Send::Packet(
                configuration::select_known_packs_reply(&[core]).expect("short"),
            )],
            ..Scenario::new("known packs before being asked", vec![hello(WHITELISTED)])
        },
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Login,
    Configuration,
}

fn send_all(client: &mut Client, sends: &[Send]) {
    for send in sends {
        match send {
            Send::Packet(packet) => client.send(packet),
            Send::Raw(body) => {
                client.send_raw(&calcite_protocol::frame(body).expect("small test frame"))
            }
        }
        .expect("the server accepts data");
    }
}

pub type Target<'a> = (SocketAddr, Option<&'a MockServices>);

fn converse((address, services): Target, scenario: &Scenario) -> Vec<String> {
    let mut transcript = Vec::new();
    let mut client = Client::connect(address).expect("server accepts connections");
    client
        .send(&intention(PROTOCOL_VERSION, Intent::Login))
        .expect("handshake sent");
    for packet in &scenario.login {
        client.send(packet).expect("login packet sent");
    }
    let mut state = State::Login;
    loop {
        let packet = match client.next(clock::scaled(address, KICK)).expect("socket works") {
            Event::Packet(packet) => packet,
            other => {
                transcript.push(format!("{other:?}").chars().take(SHOWN_HEX).collect());
                return transcript;
            }
        };
        let mut reader = Reader::new(&packet);
        let id = reader.varint().expect("packet id");
        let shown = match (state, id) {
            (State::Login, login_out::KEY) => {
                online::answer(&mut client, &packet, scenario.key, services)
            }
            (State::Login, login_out::APPLY_OPTIONS) => {
                client.apply_encryption().expect("options applied sent");
                hex(&packet)
            }
            (State::Login, login_out::SETUP_COMPRESSION) => {
                let threshold = reader.varint().expect("threshold");
                client.setup_compression(usize::try_from(threshold).expect("threshold"));
                hex(&packet)
            }
            (State::Login, login_out::LOGIN_FINISHED) => {
                send_all(&mut client, &scenario.before_acknowledging);
                if scenario.acknowledge {
                    client.finish_login(&packet).expect("acknowledgement sent");
                    state = State::Configuration;
                    send_all(&mut client, &scenario.configuration);
                }
                let options = packet.len() - 1;
                hex(&[&packet[..options - SESSION_ID_LENGTH], &packet[options..]].concat())
            }
            (State::Configuration, configuration_out::KEEP_ALIVE) => continue,
            (State::Configuration, configuration_out::SELECT_KNOWN_PACKS) => {
                if scenario.reply_packs {
                    let mut reply = packet.clone();
                    reply[0] =
                        calcite_data::packets::configuration::serverbound::SELECT_KNOWN_PACKS as u8;
                    client.send(&reply).expect("known packs sent");
                }
                hex(&packet)
            }
            (State::Configuration, configuration_out::REGISTRY_DATA) => hex(&registry_data_with_identity_maps_sorted(&packet)),
            (State::Configuration, configuration_out::UPDATE_TAGS) => {
                transcript.push(format!("{TAGS_PREFIX}{}", hex(&sorted_tags(&packet))));
                return transcript;
            }
            _ => brand_unnamed(&packet),
        };
        transcript.push(shown);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sorted_tags(packet: &[u8]) -> Vec<u8> {
    let mut reader = Reader::new(packet);
    let id = reader.varint().expect("id");
    let mut registries = Vec::new();
    for _ in 0..reader.varint().expect("registry count") {
        let registry = reader.utf(MAX_STRING).expect("registry name");
        let mut tags = Vec::new();
        for _ in 0..reader.varint().expect("tag count") {
            let tag = reader.utf(MAX_STRING).expect("tag name");
            let entries: Vec<i32> = (0..reader.varint().expect("entry count"))
                .map(|_| reader.varint().expect("entry"))
                .collect();
            tags.push((tag, entries));
        }
        tags.sort();
        registries.push((registry, tags));
    }
    reader.finish().expect("update_tags has no extra bytes");
    registries.sort();
    let mut out = Vec::new();
    write_varint(&mut out, id);
    write_varint(&mut out, registries.len() as i32);
    for (registry, tags) in registries {
        write_utf(&mut out, &registry, MAX_STRING).expect("short");
        write_varint(&mut out, tags.len() as i32);
        for (tag, entries) in tags {
            write_utf(&mut out, &tag, MAX_STRING).expect("short");
            write_varint(&mut out, entries.len() as i32);
            for entry in entries {
                write_varint(&mut out, entry);
            }
        }
    }
    out
}

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios(&scenarios(), (vanilla, None), (ours, None))
}

pub fn compare_scenarios(scenarios: &[Scenario], vanilla: Target, ours: Target) -> Vec<String> {
    let mut failures = Vec::new();
    for scenario in scenarios {
        let (vanilla_transcript, our_transcript) = thread::scope(|scope| {
            let vanilla = scope.spawn(|| on_vanilla(vanilla.0, &format!("login {}", scenario.name), || converse(vanilla, scenario)));
            let ours = converse(ours, scenario);
            (vanilla.join().expect("vanilla conversation"), ours)
        });
        if env::var_os(SHOW_VARIABLE).is_some() {
            println!("{}:", scenario.name);
            for entry in &vanilla_transcript {
                println!("  {}", entry.chars().take(SHOWN_HEX).collect::<String>());
            }
        }
        let finished = vanilla_transcript
            .last()
            .is_some_and(|entry| entry.starts_with(TAGS_PREFIX));
        if finished != scenario.reaches_registries {
            failures.push(format!(
                "{}: vanilla did not end as the scenario expects",
                scenario.name
            ));
        }
        if vanilla_transcript == our_transcript {
            continue;
        }
        let position = vanilla_transcript
            .iter()
            .zip(&our_transcript)
            .position(|(left, right)| left != right)
            .unwrap_or(vanilla_transcript.len().min(our_transcript.len()));
        let shown = |transcript: &[String]| {
            transcript
                .get(position)
                .map_or("(nothing)".to_owned(), |entry| {
                    entry.chars().take(SHOWN_HEX).collect()
                })
        };
        if let Ok(dir) = env::var("PARITY_DUMP") {
            let name = scenario.name.replace(' ', "-");
            for (side, transcript) in [("vanilla", &vanilla_transcript), ("ours", &our_transcript)] {
                let _ = std::fs::write(format!("{dir}/login-{name}.{position}.{side}"), transcript.join("\n"));
            }
        }
        failures.push(format!(
            "{}: packet {position} differs\n  vanilla {}\n  ours    {}",
            scenario.name,
            shown(&vanilla_transcript),
            shown(&our_transcript)
        ));
    }
    failures
}
