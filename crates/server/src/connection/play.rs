use std::sync::atomic::Ordering;

use calcite_protocol::play::{self, Serverbound};

use super::login::unexpected_query;
use super::{Connection, Flow};
use crate::messages::Event;

impl Connection<'_> {
    pub(super) fn receive_play(&mut self, bytes: &[u8]) -> Flow {
        let capture = self.state.live.plugin_packet_received.load(Ordering::Relaxed);
        match Serverbound::decode(bytes) {
            Ok(Serverbound::Ignored) => Flow::Continue,
            Ok(Serverbound::PingRequest(time)) => {
                self.send(&play::pong_response(time));
                Flow::Continue
            }
            Ok(Serverbound::CookieResponse) => self.disconnect(&unexpected_query()),
            Ok(packet) => self.notify(Event::Play {
                id: self.id,
                packet,
                // Native decoding discards fields; re-encoding cannot recover the original bytes.
                raw_packet: capture.then(|| bytes.to_vec()),
            }),
            Err(error) => self.fail(&error.java_message()),
        }
    }
}
