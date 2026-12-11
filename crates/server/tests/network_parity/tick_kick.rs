use std::net::SocketAddr;

use calcite_protocol::play;

use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::waits::KICK;

pub const GROUP: &str = "tick-kick";
pub const PROPERTIES: &str = "function-permission-level=3\n";

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, kicked_by_function)])
}

fn kicked_by_function(session: &mut Session) {
    session.step("schedules a function that kicks everyone", &[play::chat_command("schedule function test:kick 1t")], KICK);
}
