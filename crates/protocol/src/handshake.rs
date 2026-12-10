use calcite_data::packets::handshake::serverbound::INTENTION;

use crate::reader::{DecodeError, Reader};
use crate::writer::{EncodeError, write_utf, write_varint};

const MAX_HOST_LENGTH: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Status,
    Login,
    Transfer,
}

impl Intent {
    fn from_id(id: i32) -> Result<Intent, DecodeError> {
        match id {
            1 => Ok(Intent::Status),
            2 => Ok(Intent::Login),
            3 => Ok(Intent::Transfer),
            _ => Err(DecodeError::UnknownIntent(id)),
        }
    }

    fn id(self) -> i32 {
        match self {
            Intent::Status => 1,
            Intent::Login => 2,
            Intent::Transfer => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intention {
    pub protocol_version: i32,
    pub host: String,
    pub port: u16,
    pub intent: Intent,
}

impl Intention {
    pub fn decode(body: &[u8]) -> Result<Intention, DecodeError> {
        let mut reader = Reader::new(body);
        let id = reader.varint()?;
        if id != INTENTION {
            return Err(DecodeError::UnknownPacket(id));
        }
        let intention = Intention {
            protocol_version: reader.varint()?,
            host: reader.utf(MAX_HOST_LENGTH)?,
            port: reader.u16()?,
            intent: Intent::from_id(reader.varint()?)?,
        };
        reader.finish()?;
        Ok(intention)
    }

    pub fn encode(&self) -> Result<Vec<u8>, EncodeError> {
        let mut out = Vec::new();
        write_varint(&mut out, INTENTION);
        write_varint(&mut out, self.protocol_version);
        write_utf(&mut out, &self.host, MAX_HOST_LENGTH)?;
        out.extend_from_slice(&self.port.to_be_bytes());
        write_varint(&mut out, self.intent.id());
        Ok(out)
    }
}
