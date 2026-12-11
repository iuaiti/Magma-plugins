use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play;

use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::sight::moving;

pub const GROUP: &str = "portal-chimes";

const SETTLE: Duration = Duration::from_millis(1500);
const BESIDE_GATEWAY: [f64; 3] = [3.5, -60.0, 5.5];
const IN_GATEWAY: [f64; 3] = [3.5, -60.0, 7.5];
const SCENE: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamemode creative",
    "setblock 3 -60 7 minecraft:end_gateway{exit_portal:[I;3,-60,20],ExactTeleport:1b}",
    r#"item replace entity @s armor.feet with leather_boots[enchantments={"chimes:chime":1}]"#,
    "tp @s 3.5 -60 5.5 0 0",
];
const BACK: &[&str] = &["data get entity @s Pos", "tp @s 3.5 -60 0.5 0 0", "setblock 3 -60 7 minecraft:air"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, chime)])
}

fn chime(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    }
    session.step("stands beside the gateway", &moving(Some(BESIDE_GATEWAY), None, true), SETTLE);
    session.step("steps into the gateway", &moving(Some(IN_GATEWAY), None, true), SETTLE);
    for command in BACK {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    }
}
