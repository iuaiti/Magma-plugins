use std::net::SocketAddr;

use calcite_bot::Client;
use calcite_bot::encryption;
use calcite_protocol::login;

use super::login::{Scenario, compare_scenarios, hello};
use super::services::{CROWDED, GARBLED, GHOST, MISFILED, MockServices, NAMELESS, OUTAGE, PREMIUM, TWICE};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyAnswer {
    Valid,
    WrongSignature,
    OtherCurve,
    MalformedKey,
    Twice,
}

#[derive(Clone, Copy)]
pub struct Key<'a> {
    account: &'a str,
    answer: KeyAnswer,
}

impl Key<'_> {
    pub fn valid(account: &str) -> Key<'_> {
        Key {
            account,
            answer: KeyAnswer::Valid,
        }
    }
}

fn answered(name: &'static str, account: &'static str, answer: KeyAnswer) -> Scenario {
    Scenario {
        key: Some(Key { account, answer }),
        ..Scenario::new(name, vec![hello(account)])
    }
}

fn scenarios() -> Vec<Scenario> {
    vec![
        Scenario {
            reaches_registries: true,
            ..answered("premium player", PREMIUM, KeyAnswer::Valid)
        },
        answered("unknown session", GHOST, KeyAnswer::Valid),
        answered("services down", OUTAGE, KeyAnswer::Valid),
        answered("garbled session", GARBLED, KeyAnswer::Valid),
        answered("profile without id", NAMELESS, KeyAnswer::Valid),
        answered("profile id with a bad digit", MISFILED, KeyAnswer::Valid),
        answered("profile id one digit too long", CROWDED, KeyAnswer::Valid),
        answered("wrong signature", "Fumbler", KeyAnswer::WrongSignature),
        answered("x448 key", "Curvy", KeyAnswer::OtherCurve),
        answered("malformed key", "Shorty", KeyAnswer::MalformedKey),
        answered("key twice", TWICE, KeyAnswer::Twice),
        Scenario::new("hello twice before the key", vec![hello("Echo"), hello("Echo")]),
        Scenario::new(
            "acknowledged before the key",
            vec![hello("Eager"), login::login_acknowledged()],
        ),
    ]
}

const X448_KEY_HEADER: [u8; 12] = [0x30, 0x42, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6f, 0x03, 0x39, 0x00];
const X448_POINT_BYTES: usize = 56;

pub fn answer(client: &mut Client, packet: &[u8], key: Option<Key>, services: Option<&MockServices>) -> String {
    let request = login::read_key_request(packet).expect("vanilla's key request");
    let shown = format!(
        "key request id {:?} key {} bytes authenticate {}",
        request.server_id,
        request.public_key.encoded().len(),
        request.authenticate
    );
    let (Some(key), Some(services)) = (key, services) else {
        return shown;
    };
    let mut answer = encryption::answer(&request, key.account).expect("vanilla's key is X25519");
    match key.answer {
        KeyAnswer::Valid | KeyAnswer::Twice => services.expect_join(key.account, &answer.join_id),
        KeyAnswer::WrongSignature => answer.signature[0] = !answer.signature[0],
        KeyAnswer::OtherCurve => {
            answer.public_key = X448_KEY_HEADER.to_vec();
            answer.public_key.extend_from_slice(&[9; X448_POINT_BYTES]);
        }
        KeyAnswer::MalformedKey => answer.public_key.truncate(answer.public_key.len() - 1),
    }
    let mut sent = vec![answer.packet()];
    if key.answer == KeyAnswer::Twice {
        sent.push(answer.packet());
    }
    client.send_together(&sent).expect("key sent");
    if matches!(key.answer, KeyAnswer::Valid | KeyAnswer::Twice) {
        client.prepare_encryption(answer.cipher);
    }
    shown
}

pub fn compare(
    vanilla: SocketAddr,
    vanilla_services: &MockServices,
    ours: SocketAddr,
    our_services: &MockServices,
) -> Vec<String> {
    compare_scenarios(
        &scenarios(),
        (vanilla, Some(vanilla_services)),
        (ours, Some(our_services)),
    )
}
