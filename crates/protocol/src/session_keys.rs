use calcite_random::{LegacyRandom, RandomSource};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

pub const SIGNATURE_BYTES: usize = 32;
pub const STREAM_KEY_BYTES: usize = 16;
pub const IV_BYTES: usize = 16;

const SEPARATOR: u8 = 43;
const X25519_HEADER: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00];
const X448_HEADER: [u8; 12] = [0x30, 0x42, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6f, 0x03, 0x39, 0x00];
const X25519_BYTES: usize = 32;
const X448_BYTES: usize = 56;
const SALT: [i64; 3] = [3_195_254_534_265_565_831, 8_302_438_179_253_405_948, 6_794_457_759_077_931_664];
const AUTH_DIGEST_BYTES: usize = 25;
const BASE32_HEX: &[u8; 32] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    A,
    B,
}

pub const SERVER_SIDE: Side = Side::A;
pub const CLIENT_SIDE: Side = Side::B;

#[derive(Clone, Copy)]
pub struct SessionInfo {
    pub protocol: i32,
    pub salt: i64,
    pub authenticate: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerKey {
    encoded: Vec<u8>,
    x25519: Option<[u8; X25519_BYTES]>,
}

impl PeerKey {
    pub fn decode(encoded: &[u8]) -> Option<PeerKey> {
        if let Some(point) = encoded.strip_prefix(&X25519_HEADER) {
            let point: [u8; X25519_BYTES] = point.try_into().ok()?;
            return Some(PeerKey { encoded: encoded.to_vec(), x25519: Some(point) });
        }
        let point = encoded.strip_prefix(&X448_HEADER)?;
        (point.len() == X448_BYTES).then(|| PeerKey { encoded: encoded.to_vec(), x25519: None })
    }

    pub fn encoded(&self) -> &[u8] {
        &self.encoded
    }
}

pub struct KeyPair {
    secret: StaticSecret,
    public: PeerKey,
}

impl KeyPair {
    pub fn generate() -> KeyPair {
        let mut bytes = [0u8; X25519_BYTES];
        getrandom::fill(&mut bytes).expect("the system random source works");
        let secret = StaticSecret::from(bytes);
        let point = PublicKey::from(&secret).to_bytes();
        let mut encoded = X25519_HEADER.to_vec();
        encoded.extend_from_slice(&point);
        KeyPair { secret, public: PeerKey { encoded, x25519: Some(point) } }
    }

    pub fn public(&self) -> &PeerKey {
        &self.public
    }

    pub fn session_keys(
        &self,
        info: SessionInfo,
        own: Side,
        own_name: &str,
        peer_name: &str,
        peer: &PeerKey,
    ) -> Option<SessionKeys> {
        let point = peer.x25519?;
        let shared = self.secret.diffie_hellman(&PublicKey::from(point));
        if !shared.was_contributory() {
            return None;
        }
        let own_peer = Peer { name: own_name.to_owned(), key: self.public.encoded.clone() };
        let other = Peer { name: peer_name.to_owned(), key: peer.encoded.clone() };
        let (a, b) = match own {
            Side::A => (own_peer, other),
            Side::B => (other, own_peer),
        };
        let connection = format!("a={};b={};protocol={}", a.name, b.name, info.protocol);
        let auth = format!("a={};b={}", a.name, b.name);
        let mut salt = info.salt.to_be_bytes().to_vec();
        for part in SALT {
            salt.extend_from_slice(&part.to_be_bytes());
        }
        let pseudo_random = hmac(&salt, &[shared.as_bytes()]);
        let expand = |label: &str, params: &str| hmac(&pseudo_random, &[label.as_bytes(), params.as_bytes(), &[1]]);
        let a_to_b = expand("a_to_b;", &connection);
        let b_to_a = expand("b_to_a;", &connection);
        Some(SessionKeys {
            info,
            a,
            b,
            a_to_b: a_to_b[..STREAM_KEY_BYTES].try_into().expect("HMAC-SHA256 is 32 bytes"),
            b_to_a: b_to_a[..STREAM_KEY_BYTES].try_into().expect("HMAC-SHA256 is 32 bytes"),
            auth_signature: expand("authenticate;", &auth),
            integrity_signature: expand("verify;", &auth),
        })
    }
}

struct Peer {
    name: String,
    key: Vec<u8>,
}

pub struct SessionKeys {
    info: SessionInfo,
    a: Peer,
    b: Peer,
    a_to_b: [u8; STREAM_KEY_BYTES],
    b_to_a: [u8; STREAM_KEY_BYTES],
    auth_signature: [u8; 32],
    integrity_signature: [u8; 32],
}

impl SessionKeys {
    pub fn inbound_key(&self, own: Side) -> [u8; STREAM_KEY_BYTES] {
        match own {
            Side::A => self.b_to_a,
            Side::B => self.a_to_b,
        }
    }

    pub fn outbound_key(&self, own: Side) -> [u8; STREAM_KEY_BYTES] {
        match own {
            Side::A => self.a_to_b,
            Side::B => self.b_to_a,
        }
    }

    pub fn authentication_digest(&self) -> String {
        let digest = hmac(&self.auth_signature, &[&self.a.key, &[SEPARATOR], &self.b.key]);
        base32_hex(&digest[..AUTH_DIGEST_BYTES])
    }

    pub fn integrity_digest(&self) -> [u8; SIGNATURE_BYTES] {
        let protocol = self.info.protocol.to_be_bytes();
        let salt = self.info.salt.to_be_bytes();
        let authenticate = [if self.info.authenticate { 1 } else { 2 }];
        hmac(
            &self.integrity_signature,
            &[
                &protocol,
                &[SEPARATOR],
                &salt,
                &[SEPARATOR],
                &authenticate,
                &[SEPARATOR],
                self.a.name.as_bytes(),
                &[SEPARATOR],
                &self.a.key,
                &[SEPARATOR],
                self.b.name.as_bytes(),
                &[SEPARATOR],
                &self.b.key,
            ],
        )
    }
}

pub struct StreamIvs {
    pub server_to_client: [u8; IV_BYTES],
    pub client_to_server: [u8; IV_BYTES],
}

pub fn stream_ivs(signature: &[u8]) -> StreamIvs {
    let seed = signature
        .iter()
        .fold(1i32, |hash, &byte| hash.wrapping_mul(31).wrapping_add(i32::from(byte as i8)));
    let mut random = LegacyRandom::new(i64::from(seed));
    let server_to_client = next_bytes(&mut random);
    let client_to_server = next_bytes(&mut random);
    StreamIvs { server_to_client, client_to_server }
}

fn next_bytes(random: &mut LegacyRandom) -> [u8; IV_BYTES] {
    let mut bytes = [0u8; IV_BYTES];
    for chunk in bytes.chunks_mut(4) {
        let value = random.next_int().to_le_bytes();
        chunk.copy_from_slice(&value[..chunk.len()]);
    }
    bytes
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes keys of any length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

fn base32_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    for group in bytes.chunks(5) {
        let mut block = [0u8; 5];
        block[..group.len()].copy_from_slice(group);
        let bits = block.iter().fold(0u64, |bits, &byte| (bits << 8) | u64::from(byte));
        let digits = (group.len() * 8).div_ceil(5);
        for index in 0..8 {
            if index < digits {
                let digit = (bits >> (35 - index * 5)) & 31;
                out.push(char::from(BASE32_HEX[digit as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}
