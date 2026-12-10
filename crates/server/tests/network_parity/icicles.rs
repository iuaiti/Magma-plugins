use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::Direction;
use calcite_protocol::play;

use super::commands::run;
use super::interaction::Sequence;
use super::join::Session;
use super::placement::{CLEAR, DOWN, KILL_DROPS, LEVEL, RESTORE, SETUP, SOUTH, ground, look, place, place_beside};
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "icicles";

const UP: f32 = -60.0;
const FALL: Duration = Duration::from_millis(3000);
const CEILING: &[&str] = &["fill -3 -57 1 3 -57 4 stone"];
const PIGS: &[&str] = &[
    r#"summon pig 2.5 -60 4.5 {NoAI:1b,Silent:1b,Tags:["under"]}"#,
    r#"summon pig -0.5 -54 5.5 {NoAI:1b,Silent:1b,Tags:["faller"]}"#,
];
const CHECKS: &[&str] = &[
    "data get entity @e[tag=under,limit=1] Health",
    "data get entity @e[tag=faller,limit=1] Health",
    "kill @e[type=pig]",
];
const TRIDENT: &str = "summon trident -3.5 -59.5 2.5 {Motion:[1.0d,0.0d,0.0d],NoGravity:1b}";
const CLEANUP: &[&str] = &["kill @e[type=trident]", "kill @e[type=falling_block]"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, hang)])
}

fn hang(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.scattered_drops = true;
    let hand = Sequence::default();
    run(session, SETUP);
    run(session, CEILING);
    look(session, SOUTH, UP);
    place_beside(session, &hand, "icicle", [-2, -57, 2], Direction::Down);
    place_beside(session, &hand, "icicle", [-2, -58, 2], Direction::Down);
    place_beside(session, &hand, "icicle", [2, -57, 4], Direction::Down);
    place_beside(session, &hand, "icicle", [2, -58, 4], Direction::Down);
    look(session, SOUTH, DOWN);
    place(session, &hand, "icicle", ground(-1, 2));
    place(session, &hand, "icicle", [-1, -60, 2]);
    look(session, SOUTH, LEVEL);
    place(session, &hand, "icicle", ground(-1, 5));
    run(session, PIGS);
    session.step("drops the pig onto the stalagmite", &[play::client_tick_end()], FALL);
    session.step("/setblock 2 -57 4 air", &[play::chat_command("setblock 2 -57 4 air")], FALL);
    run(session, CHECKS);
    session.step("shoots a trident at the stalactite", &[play::chat_command(TRIDENT)], FALL);
    run(session, CLEANUP);
    run(session, &[CLEAR, KILL_DROPS, RESTORE]);
}
