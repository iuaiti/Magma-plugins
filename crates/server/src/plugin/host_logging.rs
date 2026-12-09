use crate::log;
use crate::plugin::bindings::generated::pumpkin::plugin::logging::{Host, Level};
use crate::plugin::state::PluginState;

impl Host for PluginState {
    fn log(&mut self, level: Level, message: String) -> wasmtime::Result<()> {
        let formatted = format!("[plugin:{}] {message}", self.plugin_name);
        let level_label = match level {
            Level::Trace => {
                log::info(&format!("[TRACE] {formatted}"));
                "TRACE"
            }
            Level::Debug => {
                log::info(&format!("[DEBUG] {formatted}"));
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
        self.record_log(level_label, &message);
        Ok(())
    }

    fn log_tracing(&mut self, event: Vec<u8>) -> wasmtime::Result<()> {
        let summary = match std::str::from_utf8(&event) {
            Ok(text)
                if text
                    .chars()
                    .all(|ch| !ch.is_control() || ch == '\n' || ch == '\t') =>
            {
                text.to_owned()
            }
            _ => format!("tracing event ({} bytes)", event.len()),
        };
        log::info(&format!("[plugin:{}] {summary}", self.plugin_name));
        self.record_log("TRACE", &summary);
        Ok(())
    }
}
