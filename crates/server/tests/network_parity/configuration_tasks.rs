use std::net::SocketAddr;
use std::time::{Duration, Instant};

use calcite_bot::{Client, Event};
use calcite_data::PROTOCOL_VERSION;
use calcite_data::packets::configuration::clientbound as configuration_out;
use calcite_data::packets::configuration::serverbound as configuration_in;
use calcite_data::packets::login::clientbound as login_out;
use calcite_data::packets::play::clientbound as play_out;
use calcite_protocol::configuration;
use calcite_protocol::handshake::Intent;
use calcite_protocol::{Reader, login, write_varint};

use super::clock;
use super::intention;
use super::normalize::brand_unnamed;
use super::tape::on_vanilla;
use super::join::information;
use super::waits::{JOIN, RESPONSE};

pub const GROUP: &str = "configuration-tasks";
pub const PROPERTIES: &str = concat!(
    "enable-code-of-conduct=true\n",
    "resource-pack=https://example.com/pack.zip\n",
    "resource-pack-sha1=0123456789abcdef0123456789abcdef01234567\n",
    "resource-pack-id=6f0a5b2c-1d3e-4f50-8a9b-0c1d2e3f4a5b\n",
    "require-resource-pack=true\n",
    "resource-pack-prompt={\"text\":\"Please \",\"extra\":[{\"text\":\"take it\",\"color\":\"gold\"}]}\n",
    "bug-report-link=https://example.com/bugs\n",
);
pub const FILES: &[(&str, &str)] = &[
    ("codeofconduct/en_us.txt", "Be kind.\n\u{a7}cNo griefing.\nHave fun!"),
    ("codeofconduct/FR_fr.txt", "Soyez gentil."),
    ("codeofconduct/notes.md", "Not a code of conduct."),
];
const LOADED: i32 = 0;
const DECLINED: i32 = 1;
const FAILED_DOWNLOAD: i32 = 2;
const ACCEPTED: i32 = 3;
const DOWNLOADED: i32 = 4;
const UUID_BYTES: usize = 16;
const SETTLED: Linger = Linger::Syncs(5);
const LOADED_PACK: &[i32] = &[ACCEPTED, DOWNLOADED, LOADED];

enum Linger {
    Syncs(usize),
    For(Duration),
    FirstTick,
}

struct Bot {
    name: &'static str,
    language: &'static str,
    accept_conduct: bool,
    pack_answers: &'static [i32],
    linger: Linger,
}

const BOTS: [Bot; 6] = [
    Bot { name: "Agreeable", language: "fr_fr", accept_conduct: true, pack_answers: LOADED_PACK, linger: SETTLED },
    Bot { name: "Refuser", language: "en_us", accept_conduct: true, pack_answers: &[DECLINED], linger: SETTLED },
    Bot { name: "Stranger", language: "xx_xx", accept_conduct: true, pack_answers: &[ACCEPTED, FAILED_DOWNLOAD], linger: SETTLED },
    Bot { name: "Leaver", language: "en_us", accept_conduct: false, pack_answers: &[], linger: SETTLED },
    Bot { name: "Hasty", language: "en_us", accept_conduct: true, pack_answers: LOADED_PACK, linger: Linger::FirstTick },
    Bot { name: "Brief", language: "en_us", accept_conduct: true, pack_answers: LOADED_PACK, linger: Linger::For(Duration::from_millis(500)) },
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    let mut failures = Vec::new();
    for bot in &BOTS {
        let left = on_vanilla(vanilla, &format!("{GROUP} {}", bot.name), || converse(vanilla, bot));
        let right = converse(ours, bot);
        if left != right {
            failures.push(format!("{GROUP} {}: the configuration differs\n  vanilla:\n    {}\n  ours:\n    {}", bot.name, left.join("\n    "), right.join("\n    ")));
        }
    }
    failures
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn framed(id: i32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    out
}

fn pack_answer(push: &[u8], action: i32) -> Vec<u8> {
    let mut body = push[1..=UUID_BYTES].to_vec();
    write_varint(&mut body, action);
    framed(configuration_in::RESOURCE_PACK, &body)
}

fn converse(address: SocketAddr, bot: &Bot) -> Vec<String> {
    let mut transcript = Vec::new();
    let mut client = Client::connect(address).expect("server accepts connections");
    client.send(&intention(PROTOCOL_VERSION, Intent::Login)).expect("handshake sent");
    client.send(&login::hello(bot.name, 0).expect("short name")).expect("hello sent");
    let mut configuring = false;
    let mut playing = false;
    loop {
        let packet = match client.next(clock::scaled(address, RESPONSE)).expect("socket works") {
            Event::Packet(packet) => packet,
            other => {
                transcript.push(format!("{other:?}"));
                return transcript;
            }
        };
        let id = Reader::new(&packet).varint().expect("packet id");
        if playing {
            transcript.push(format!("play {}", if id == play_out::LOGIN { "login".to_owned() } else { hex(&packet) }));
            linger(&mut client, &bot.linger, address);
            return transcript;
        }
        if !configuring {
            match id {
                login_out::SETUP_COMPRESSION => {
                    let threshold = Reader::new(&packet[1..]).varint().expect("threshold");
                    client.setup_compression(usize::try_from(threshold).expect("threshold"));
                }
                login_out::LOGIN_FINISHED => {
                    configuring = true;
                    client.finish_login(&packet).expect("acknowledgement sent");
                    let mut info = information();
                    info.language = bot.language.to_owned();
                    client.send(&configuration::client_information(&info).expect("short")).expect("information sent");
                }
                _ => transcript.push(format!("login {}", hex(&packet))),
            }
            continue;
        }
        match id {
            configuration_out::KEEP_ALIVE => {
                let challenge = Reader::new(&packet[1..]).i64().expect("challenge");
                client.send(&configuration::keep_alive_reply(challenge)).expect("keep-alive answered");
            }
            configuration_out::SELECT_KNOWN_PACKS => {
                let mut reply = packet.clone();
                reply[0] = configuration_in::SELECT_KNOWN_PACKS as u8;
                client.send(&reply).expect("known packs sent");
            }
            configuration_out::REGISTRY_DATA | configuration_out::UPDATE_TAGS => {}
            configuration_out::CODE_OF_CONDUCT => {
                transcript.push(format!("code of conduct {}", hex(&packet)));
                if !bot.accept_conduct {
                    return transcript;
                }
                client.send(&framed(configuration_in::ACCEPT_CODE_OF_CONDUCT, &[])).expect("conduct accepted");
            }
            configuration_out::RESOURCE_PACK_PUSH => {
                transcript.push(format!("pack {}", hex(&packet)));
                for action in bot.pack_answers {
                    client.send(&pack_answer(&packet, *action)).expect("pack answered");
                }
            }
            configuration_out::FINISH_CONFIGURATION => {
                transcript.push("finish configuration".to_owned());
                client.send(&configuration::finish_configuration_reply()).expect("configuration finished");
                playing = true;
            }
            _ => transcript.push(brand_unnamed(&packet)),
        }
    }
}

fn linger(client: &mut Client, linger: &Linger, address: SocketAddr) {
    let join = clock::scaled(address, JOIN);
    match linger {
        Linger::Syncs(count) => {
            let mut syncs = 0;
            while syncs < *count
                && let Ok(Event::Packet(next)) = client.next(join)
            {
                syncs += usize::from(Reader::new(&next).varint().ok() == Some(play_out::SET_TIME));
            }
        }
        Linger::FirstTick => {
            while let Ok(Event::Packet(next)) = client.next(join) {
                if Reader::new(&next).varint().ok() == Some(play_out::CHUNK_BATCH_START) {
                    return;
                }
            }
        }
        Linger::For(duration) => {
            let until = Instant::now() + clock::scaled(address, *duration);
            while let Some(left) = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
                if !matches!(client.next(left), Ok(Event::Packet(_))) {
                    return;
                }
            }
        }
    }
}
