use std::sync::OnceLock;

use crate::log;
use crate::plugin::bindings::generated::pumpkin::plugin::logging::{Host, Level};
use crate::plugin::state::PluginState;

static PLUGIN_DEBUG: OnceLock<bool> = OnceLock::new();

fn env_truthy(name: &str) -> Option<bool> {
    std::env::var(name).ok().map(|raw| {
        let trimmed = raw.trim();
        trimmed == "1"
            || trimmed.eq_ignore_ascii_case("true")
            || trimmed.eq_ignore_ascii_case("yes")
            || trimmed.eq_ignore_ascii_case("on")
    })
}

pub(crate) fn plugin_debug_enabled() -> bool {
    *PLUGIN_DEBUG.get_or_init(|| {
        if let Some(enabled) = env_truthy("MAGMA_PLUGIN_DEBUG") {
            return enabled;
        }
        env_truthy("CALCITE_PLUGIN_DEBUG").unwrap_or(false)
    })
}

fn emit_plugin_log(state: &mut PluginState, level: Level, message: &str) {
    let formatted = format!("[plugin:{}] {message}", state.plugin_name);
    let level_label = match level {
        Level::Trace => {
            if plugin_debug_enabled() {
                log::info(&format!("[TRACE] {formatted}"));
            }
            "TRACE"
        }
        Level::Debug => {
            if plugin_debug_enabled() {
                log::info(&format!("[DEBUG] {formatted}"));
            }
            "DEBUG"
        }
        Level::Info => {
            log::info(&formatted);
            "INFO"
        }
        Level::Warn => {
            log::warn(&formatted);
            "WARN"
        }
        Level::Error => {
            log::error(&formatted);
            "ERROR"
        }
    };
    state.record_log(level_label, message);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DecodedTracingEvent {
    pub level: Level,
    pub message: String,
}

pub(crate) fn log_level_from_u8(level: u8) -> Level {
    match level {
        0 => Level::Trace,
        1 => Level::Debug,
        2 => Level::Info,
        3 => Level::Warn,
        _ => Level::Error,
    }
}

pub(crate) fn emit_plugin_log_u8(state: &mut PluginState, level: u8, message: &str) {
    emit_plugin_log(state, log_level_from_u8(level), message);
}

pub(crate) fn log_tracing_bytes(state: &mut PluginState, event: &[u8]) {
    if let Some(decoded) = decode_tracing_event(event) {
        emit_plugin_log(state, decoded.level, &decoded.message);
        return;
    }

    match std::str::from_utf8(event) {
        Ok(text)
            if text
                .chars()
                .all(|ch| !ch.is_control() || ch == '\n' || ch == '\t') =>
        {
            emit_plugin_log(state, Level::Info, text);
        }
        _ => {
            let summary = format!("tracing event ({} bytes)", event.len());
            emit_plugin_log(state, Level::Debug, &summary);
        }
    }
}

struct PostcardReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> PostcardReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn read_u8(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.offset)?;
        self.offset += 1;
        Some(byte)
    }

    fn read_bool(&mut self) -> Option<bool> {
        match self.read_u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn read_varint_u64(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        let mut shift = 0_u32;
        for _ in 0..10 {
            let byte = self.read_u8()?;
            let part = u64::from(byte & 0x7F).checked_shl(shift)?;
            value |= part;
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
        }
        None
    }

    fn read_varint_usize(&mut self) -> Option<usize> {
        usize::try_from(self.read_varint_u64()?).ok()
    }

    fn read_zigzag_i64(&mut self) -> Option<i64> {
        let raw = self.read_varint_u64()?;
        Some(((raw >> 1) as i64) ^ -((raw & 1) as i64))
    }

    fn read_f64(&mut self) -> Option<f64> {
        let end = self.offset.checked_add(8)?;
        let slice = self.bytes.get(self.offset..end)?;
        self.offset = end;
        let arr: [u8; 8] = slice.try_into().ok()?;
        Some(f64::from_le_bytes(arr))
    }

    fn read_str(&mut self) -> Option<&'a str> {
        let len = self.read_varint_usize()?;
        let end = self.offset.checked_add(len)?;
        let slice = self.bytes.get(self.offset..end)?;
        self.offset = end;
        std::str::from_utf8(slice).ok()
    }

    fn skip_option_str(&mut self) -> Option<()> {
        match self.read_u8()? {
            0 => Some(()),
            1 => {
                let _ = self.read_str()?;
                Some(())
            }
            _ => None,
        }
    }
}

pub(crate) fn decode_tracing_event(bytes: &[u8]) -> Option<DecodedTracingEvent> {
    let mut reader = PostcardReader::new(bytes);
    let field_count = reader.read_varint_usize()?;
    if field_count > 128 {
        return None;
    }

    let mut main_message: Option<String> = None;
    let mut extra_fields = Vec::new();
    for _ in 0..field_count {
        let key = reader.read_str()?.to_owned();
        let variant = reader.read_varint_u64()?;
        let value = match variant {
            0 | 1 => reader.read_str()?.to_owned(),
            2 => reader.read_f64()?.to_string(),
            3 => reader.read_zigzag_i64()?.to_string(),
            4 => reader.read_varint_u64()?.to_string(),
            5 => reader.read_bool()?.to_string(),
            _ => return None,
        };
        if key == "message" {
            main_message = Some(value);
        } else {
            extra_fields.push(format!("{key}={value}"));
        }
    }

    let _name = reader.read_str()?;
    let target = reader.read_str()?.to_owned();
    let level = match reader.read_varint_u64()? {
        0 => Level::Trace,
        1 => Level::Debug,
        2 => Level::Info,
        3 => Level::Warn,
        4 => Level::Error,
        _ => return None,
    };
    reader.skip_option_str()?;
    reader.skip_option_str()?;
    match reader.read_u8()? {
        0 => {}
        1 => {
            let _line = reader.read_varint_u64()?;
        }
        _ => return None,
    }
    let meta_fields = reader.read_varint_usize()?;
    if meta_fields > 128 {
        return None;
    }
    for _ in 0..meta_fields {
        let _ = reader.read_str()?;
    }
    let _is_span = reader.read_bool()?;
    let _is_event = reader.read_bool()?;
    match reader.read_u8()? {
        0 => {}
        1 => {
            let _parent = reader.read_varint_u64()?;
        }
        _ => return None,
    }
    if reader.offset != bytes.len() {
        return None;
    }

    let mut message = main_message.unwrap_or_default();
    if !extra_fields.is_empty() {
        let joined = extra_fields.join(" ");
        if message.is_empty() {
            message = joined;
        } else {
            message.push(' ');
            message.push_str(&joined);
        }
    }
    if message.is_empty() {
        message = target;
    }

    Some(DecodedTracingEvent { level, message })
}

impl Host for PluginState {
    fn log(&mut self, level: Level, message: String) -> wasmtime::Result<()> {
        emit_plugin_log(self, level, &message);
        Ok(())
    }

    fn log_tracing(&mut self, event: Vec<u8>) -> wasmtime::Result<()> {
        log_tracing_bytes(self, &event);
        Ok(())
    }
}
