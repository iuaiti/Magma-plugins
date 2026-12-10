use calcite_data::packets::login::{clientbound, serverbound};

use crate::component::Component;
use crate::cookie;
use crate::inbound::{self, PacketError, Table};
use crate::profile::{Property, write_properties};
use crate::reader::{DecodeError, Reader};
use crate::session_keys::{PeerKey, SIGNATURE_BYTES};
use crate::writer::{EncodeError, PacketWriter, write_utf, write_varint};

const MAX_REASON_JSON: usize = 262144;
const MAX_NAME_LENGTH: usize = 16;
const MAX_QUERY_ANSWER: usize = 1048576;
const MAX_SERVER_ID: usize = 20;
const MAX_XDH_KEY: usize = 384;
pub const SERVER_NAME: &str = "server";
pub const ENCRYPTION: u8 = 1;
pub const COMPRESSION: u8 = 2;

const TABLE: Table = Table {
    state: "login",
    packets: &serverbound::BY_ID,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Serverbound {
    Hello { name: String, profile_id: u128 },
    Key { key: PeerKey, signature: [u8; SIGNATURE_BYTES] },
    CustomQueryAnswer,
    OptionsApplied,
    LoginAcknowledged,
    CookieResponse,
}

impl Serverbound {
    pub fn decode(body: &[u8]) -> Result<Serverbound, PacketError> {
        inbound::decode(body, &TABLE, |id, reader| match id {
            serverbound::HELLO => Ok(Serverbound::Hello {
                name: reader.utf(MAX_NAME_LENGTH)?,
                profile_id: reader.uuid()?,
            }),
            serverbound::KEY => {
                let key = PeerKey::decode(reader.byte_array(MAX_XDH_KEY)?).ok_or(DecodeError::BadPublicKey)?;
                let signature = reader.bytes(SIGNATURE_BYTES)?.try_into().expect("the length was read");
                Ok(Serverbound::Key { key, signature })
            }
            serverbound::OPTIONS_APPLIED => Ok(Serverbound::OptionsApplied),
            serverbound::CUSTOM_QUERY_ANSWER => {
                reader.varint()?;
                if reader.rest().len() > MAX_QUERY_ANSWER {
                    return Err(DecodeError::TooLarge);
                }
                Ok(Serverbound::CustomQueryAnswer)
            }
            serverbound::LOGIN_ACKNOWLEDGED => Ok(Serverbound::LoginAcknowledged),
            serverbound::COOKIE_RESPONSE => {
                cookie::read_response(reader)?;
                Ok(Serverbound::CookieResponse)
            }
            _ => Err(DecodeError::UnknownPacket(id)),
        })
    }
}

pub fn hello(name: &str, profile_id: u128) -> Result<Vec<u8>, EncodeError> {
    let mut out = Vec::with_capacity(name.len() + 18);
    write_varint(&mut out, serverbound::HELLO);
    write_utf(&mut out, name, MAX_NAME_LENGTH)?;
    out.extend_from_slice(&profile_id.to_be_bytes());
    Ok(out)
}

pub fn login_acknowledged() -> Vec<u8> {
    let mut out = Vec::with_capacity(1);
    write_varint(&mut out, serverbound::LOGIN_ACKNOWLEDGED);
    out
}

pub fn login_disconnect(reason: &Component) -> Result<Vec<u8>, EncodeError> {
    let json = reason.to_json();
    let mut out = Vec::with_capacity(json.len() + 4);
    write_varint(&mut out, clientbound::LOGIN_DISCONNECT);
    write_utf(&mut out, &json, MAX_REASON_JSON)?;
    Ok(out)
}

pub fn setup_compression(threshold: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    write_varint(&mut out, clientbound::SETUP_COMPRESSION);
    write_varint(&mut out, threshold);
    out
}

pub fn apply_options(options: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(2);
    write_varint(&mut out, clientbound::APPLY_OPTIONS);
    out.push(options);
    out
}

pub fn options_applied() -> Vec<u8> {
    let mut out = Vec::with_capacity(1);
    write_varint(&mut out, serverbound::OPTIONS_APPLIED);
    out
}

pub fn login_finished(
    profile_id: u128,
    name: &str,
    properties: &[Property],
    session_id: u128,
    options: u8,
) -> Result<Vec<u8>, EncodeError> {
    let mut packet = PacketWriter::new(clientbound::LOGIN_FINISHED);
    packet.uuid(profile_id).utf(name, MAX_NAME_LENGTH)?;
    write_properties(&mut packet, properties)?;
    Ok(packet.uuid(session_id).u8(options).finish())
}

pub fn key_request(salt: i64, server_id: &str, public_key: &PeerKey, authenticate: bool) -> Vec<u8> {
    PacketWriter::new(clientbound::KEY)
        .i64(salt)
        .utf(server_id, MAX_SERVER_ID)
        .expect("the server name is short")
        .varint(public_key.encoded().len() as i32)
        .bytes(public_key.encoded())
        .bool(authenticate)
        .finish()
}

pub struct KeyRequest {
    pub salt: i64,
    pub server_id: String,
    pub public_key: PeerKey,
    pub authenticate: bool,
}

pub fn read_key_request(packet: &[u8]) -> Result<KeyRequest, DecodeError> {
    let mut reader = Reader::new(packet);
    if reader.varint()? != clientbound::KEY {
        return Err(DecodeError::UnknownPacket(clientbound::KEY));
    }
    let salt = reader.i64()?;
    let server_id = reader.utf(MAX_SERVER_ID)?;
    let public_key = PeerKey::decode(reader.byte_array(MAX_XDH_KEY)?).ok_or(DecodeError::BadPublicKey)?;
    let authenticate = reader.bool()?;
    reader.finish()?;
    Ok(KeyRequest {
        salt,
        server_id,
        public_key,
        authenticate,
    })
}

pub fn key(public_key: &[u8], signature: &[u8; SIGNATURE_BYTES]) -> Vec<u8> {
    PacketWriter::new(serverbound::KEY)
        .varint(public_key.len() as i32)
        .bytes(public_key)
        .bytes(signature)
        .finish()
}
