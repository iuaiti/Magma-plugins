use calcite_data::packets::login::{clientbound, serverbound};

use crate::component::Component;
use crate::cookie;
use crate::inbound::{self, PacketError, Table};
use crate::profile::{Property, write_properties};
use crate::reader::{DecodeError, Reader};
use crate::writer::{EncodeError, PacketWriter, write_utf, write_varint};

const MAX_REASON_JSON: usize = 262144;
const MAX_NAME_LENGTH: usize = 16;
const MAX_CHANNEL_LENGTH: usize = 32767;
const MAX_QUERY_ANSWER: usize = 1048576;
const MAX_SERVER_ID: usize = 20;
const SERVER_ID: &str = "";

const TABLE: Table = Table {
    state: "login",
    packets: &serverbound::BY_ID,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Serverbound {
    Hello { name: String, profile_id: u128 },
    Key { key: Vec<u8>, challenge: Vec<u8> },
    CustomQueryAnswer { transaction_id: i32, payload: Option<Vec<u8>> },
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
                let key = reader.byte_array(reader.remaining())?.to_vec();
                let challenge = reader.byte_array(reader.remaining())?.to_vec();
                Ok(Serverbound::Key { key, challenge })
            }
            serverbound::CUSTOM_QUERY_ANSWER => {
                let transaction_id = reader.varint()?;
                let payload = if reader.bool()? {
                    let bytes = reader.rest();
                    if bytes.len() > MAX_QUERY_ANSWER {
                        return Err(DecodeError::TooLarge);
                    }
                    Some(bytes.to_vec())
                } else {
                    None
                };
                Ok(Serverbound::CustomQueryAnswer { transaction_id, payload })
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

pub fn login_compression(threshold: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(6);
    write_varint(&mut out, clientbound::LOGIN_COMPRESSION);
    write_varint(&mut out, threshold);
    out
}

pub fn login_finished(
    profile_id: u128,
    name: &str,
    properties: &[Property],
    session_id: u128,
) -> Result<Vec<u8>, EncodeError> {
    let mut packet = PacketWriter::new(clientbound::LOGIN_FINISHED);
    packet.uuid(profile_id).utf(name, MAX_NAME_LENGTH)?;
    write_properties(&mut packet, properties)?;
    Ok(packet.uuid(session_id).finish())
}

pub fn encryption_request(public_key: &[u8], challenge: &[u8]) -> Vec<u8> {
    PacketWriter::new(clientbound::HELLO)
        .utf(SERVER_ID, MAX_SERVER_ID)
        .expect("the server id is empty")
        .varint(public_key.len() as i32)
        .bytes(public_key)
        .varint(challenge.len() as i32)
        .bytes(challenge)
        .bool(true)
        .finish()
}

pub struct EncryptionRequest {
    pub server_id: String,
    pub public_key: Vec<u8>,
    pub challenge: Vec<u8>,
    pub authenticate: bool,
}

pub fn read_encryption_request(packet: &[u8]) -> Result<EncryptionRequest, DecodeError> {
    let mut reader = Reader::new(packet);
    if reader.varint()? != clientbound::HELLO {
        return Err(DecodeError::UnknownPacket(clientbound::HELLO));
    }
    let server_id = reader.utf(MAX_SERVER_ID)?;
    let public_key = reader.byte_array(reader.remaining())?.to_vec();
    let challenge = reader.byte_array(reader.remaining())?.to_vec();
    let authenticate = reader.bool()?;
    reader.finish()?;
    Ok(EncryptionRequest {
        server_id,
        public_key,
        challenge,
        authenticate,
    })
}

pub fn key(encrypted_secret: &[u8], encrypted_challenge: &[u8]) -> Vec<u8> {
    PacketWriter::new(serverbound::KEY)
        .varint(encrypted_secret.len() as i32)
        .bytes(encrypted_secret)
        .varint(encrypted_challenge.len() as i32)
        .bytes(encrypted_challenge)
        .finish()
}

pub fn custom_query(
    transaction_id: i32,
    channel: &str,
    payload: &[u8],
) -> Result<Vec<u8>, EncodeError> {
    if payload.len() > MAX_QUERY_ANSWER {
        return Err(EncodeError::FrameTooLarge);
    }
    let mut packet = PacketWriter::new(clientbound::CUSTOM_QUERY);
    packet.varint(transaction_id).utf(channel, MAX_CHANNEL_LENGTH)?;
    Ok(packet.bytes(payload).finish())
}

pub fn custom_query_answer(transaction_id: i32, payload: Option<&[u8]>) -> Vec<u8> {
    let mut packet = PacketWriter::new(serverbound::CUSTOM_QUERY_ANSWER);
    packet.varint(transaction_id).bool(payload.is_some());
    if let Some(bytes) = payload {
        packet.bytes(bytes);
    }
    packet.finish()
}

pub fn read_custom_query(packet: &[u8]) -> Result<(i32, String, Vec<u8>), DecodeError> {
    let mut reader = Reader::new(packet);
    let id = reader.varint()?;
    if id != clientbound::CUSTOM_QUERY {
        return Err(DecodeError::UnknownPacket(id));
    }
    let transaction_id = reader.varint()?;
    let channel = reader.utf(MAX_CHANNEL_LENGTH)?;
    let payload = reader.rest().to_vec();
    Ok((transaction_id, channel, payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_query_roundtrip() {
        let packet = custom_query(42, "velocity:player_info", &[4]).expect("encode custom query");
        let (tx_id, channel, payload) = read_custom_query(&packet).expect("decode custom query");
        assert_eq!(tx_id, 42);
        assert_eq!(channel, "velocity:player_info");
        assert_eq!(payload, vec![4]);
    }

    #[test]
    fn custom_query_answer_roundtrip_and_trailing_bytes_check() {
        let some_packet = custom_query_answer(99, Some(&[1, 2, 3, 4]));
        assert_eq!(
            Serverbound::decode(&some_packet),
            Ok(Serverbound::CustomQueryAnswer {
                transaction_id: 99,
                payload: Some(vec![1, 2, 3, 4]),
            })
        );

        let none_packet = custom_query_answer(100, None);
        assert_eq!(
            Serverbound::decode(&none_packet),
            Ok(Serverbound::CustomQueryAnswer {
                transaction_id: 100,
                payload: None,
            })
        );

        let mut malformed_none = none_packet;
        malformed_none.push(0xAA);
        assert!(Serverbound::decode(&malformed_none).is_err());
    }
}
