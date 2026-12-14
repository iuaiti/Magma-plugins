use crate::plugin::bindings::generated::pumpkin::plugin::uuid::{Host, Uuid};
use crate::plugin::state::PluginState;

pub(crate) fn parse_uuid(input: &str) -> Option<Uuid> {
    let bytes = input.as_bytes();
    let hex_only = match bytes.len() {
        32 => true,
        36 => {
            if bytes[8] != b'-' || bytes[13] != b'-' || bytes[18] != b'-' || bytes[23] != b'-' {
                return None;
            }
            false
        }
        _ => return None,
    };
    let mut raw = 0u128;
    let mut digits = 0usize;
    for (idx, &byte) in bytes.iter().enumerate() {
        if !hex_only && (idx == 8 || idx == 13 || idx == 18 || idx == 23) {
            continue;
        }
        let nibble = match byte {
            b'0'..=b'9' => u128::from(byte - b'0'),
            b'a'..=b'f' => u128::from(byte - b'a' + 10),
            b'A'..=b'F' => u128::from(byte - b'A' + 10),
            _ => return None,
        };
        raw = (raw << 4) | nibble;
        digits += 1;
    }
    if digits != 32 {
        return None;
    }
    Some(Uuid {
        high: (raw >> 64) as u64,
        low: raw as u64,
    })
}

pub(crate) fn format_uuid(id: Uuid) -> String {
    let raw = (u128::from(id.high) << 64) | u128::from(id.low);
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        (raw >> 96) as u32,
        ((raw >> 80) & 0xffff) as u16,
        ((raw >> 64) & 0xffff) as u16,
        ((raw >> 48) & 0xffff) as u16,
        raw & 0xffff_ffff_ffff
    )
}

pub(crate) fn generate_v4_u128() -> wasmtime::Result<u128> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|err| wasmtime::format_err!("uuid.generate entropy error: {err}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(u128::from_be_bytes(bytes))
}

impl Host for PluginState {
    fn generate(&mut self) -> wasmtime::Result<Uuid> {
        let raw = generate_v4_u128()?;
        Ok(Uuid {
            high: (raw >> 64) as u64,
            low: raw as u64,
        })
    }

    fn parse(&mut self, s: String) -> wasmtime::Result<Option<Uuid>> {
        Ok(parse_uuid(&s))
    }

    fn to_string(&mut self, id: Uuid) -> wasmtime::Result<String> {
        Ok(format_uuid(id))
    }
}
