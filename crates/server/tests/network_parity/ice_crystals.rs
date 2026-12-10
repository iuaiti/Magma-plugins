use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::Direction;
use calcite_protocol::play;

use super::commands::run;
use super::interaction::Sequence;
use super::join::Session;
use super::placement::place_beside;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::waits::STEP;

pub const GROUP: &str = "ice-crystals";

const FLIGHT: Duration = Duration::from_millis(2500);
const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule block_drops false",
    "tp @s 0.5 -60 -1.5 0 30",
    "fill -3 -60 -1 3 -57 4 air",
    "setblock 0 -59 2 stone",
    "setblock 2 -60 1 stone",
    "fill -3 -61 1 -1 -60 3 glass",
    "setblock -2 -60 2 water",
];
const PLACED: &[&str] = &[
    "execute if block 0 -58 2 ice_crystal[facing=up,waterlogged=false]",
    "execute if block 0 -60 2 ice_crystal[facing=down]",
    "execute if block 0 -59 1 ice_crystal[facing=north]",
    "execute if block 1 -59 2 ice_crystal[facing=east]",
    "execute if block -2 -60 2 ice_crystal[waterlogged=true]",
];
const UNSUPPORTED: &[&str] = &["setblock 0 -59 2 air", "execute if block 0 -58 2 ice_crystal", "execute if block 0 -59 1 air"];
const PUSHED: &[&str] = &[
    "setblock 2 -59 1 ice_crystal[facing=up]",
    "setblock 2 -59 0 sticky_piston[facing=south]",
    "setblock 2 -59 -1 redstone_block",
];
const PUSH_LOOKS: &[&str] = &["execute if block 2 -59 1 piston_head", "execute if block 2 -59 2 air"];
const SHOTS: &[&str] = &[
    "fill 2 -59 -1 2 -59 2 air",
    "setblock 2 -59 3 ice_crystal[facing=up]",
    "setblock -2 -59 3 amethyst_cluster[facing=up]",
    "setblock 2 -60 3 stone",
    "setblock -2 -60 3 stone",
    "summon arrow 2.5 -58.6 0.5 {Motion:[0d,0d,1d],NoGravity:1b,pickup:0b}",
    "summon arrow -1.5 -58.6 0.5 {Motion:[0d,0d,1d],NoGravity:1b,pickup:0b}",
];
const CLEANUP: &[&str] = &["kill @e[type=arrow]", "fill -3 -61 -1 3 -57 4 air", "fill -3 -61 -1 3 -61 4 stone", "gamerule block_drops true"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, crystals)])
}

fn crystals(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, SETUP);
    let hand = Sequence::default();
    place_beside(session, &hand, "ice_crystal", [0, -59, 2], Direction::Up);
    place_beside(session, &hand, "ice_crystal", [0, -59, 2], Direction::Down);
    place_beside(session, &hand, "ice_crystal", [0, -59, 2], Direction::North);
    place_beside(session, &hand, "ice_crystal", [0, -59, 2], Direction::East);
    place_beside(session, &hand, "ice_crystal", [-2, -61, 2], Direction::Up);
    run(session, PLACED);
    run(session, UNSUPPORTED);
    for command in PUSHED {
        session.step(&format!("/{command}"), &[play::chat_command(command)], STEP);
    }
    run(session, PUSH_LOOKS);
    for command in SHOTS {
        session.step(&format!("/{command}"), &[play::chat_command(command)], FLIGHT);
    }
    run(session, CLEANUP);
}
