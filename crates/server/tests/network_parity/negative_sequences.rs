use std::net::SocketAddr;
use std::time::Duration;

use super::commands;
use super::interaction::{MAIN_HAND, Sequence};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "negative-sequences";
const SETTLE: Duration = Duration::from_millis(1500);
const GROUND: [i32; 3] = [1, -61, 0];
const DIRT: [i32; 3] = [2, -60, 0];
const AHEAD: [f32; 2] = [-90.0, 0.0];

const SCENE: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule block_drops false",
    "tp @s 0.5 -60 0.5 -90 0",
    "setblock 2 -60 0 dirt",
    "item replace entity @s weapon.mainhand with minecraft:stone",
];
const PLACED: &[&str] = &["execute if block 1 -60 0 stone", "data get entity @s SelectedItem"];
const SNOWBALL: &[&str] = &["item replace entity @s weapon.mainhand with minecraft:snowball"];
const THROWN: &[&str] = &["data get entity @s SelectedItem"];
const CREATIVE: &[&str] = &["gamemode creative", "item replace entity @s weapon.mainhand with minecraft:stone"];
const DUG: &[&str] = &["execute if block 2 -60 0 dirt"];
const CLEARED: &[&str] = &["setblock 1 -60 0 air", "clear @s", "gamemode survival"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios(
        (vanilla, None),
        (ours, None),
        GROUP,
        &[(OPERATOR, refused_place), (OPERATOR, refused_throw), (OPERATOR, refused_dig), (OPERATOR, recovered)],
    )
}

fn broken() -> Sequence {
    Sequence::starting_at(-3)
}

fn refused_place(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands::run(session, SCENE);
    session.step("places a block with a negative sequence", &[broken().place_on_top(GROUND)], SETTLE);
}

fn refused_throw(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands::run(session, PLACED);
    commands::run(session, SNOWBALL);
    session.step("throws a snowball with a negative sequence", &[broken().use_item(MAIN_HAND, AHEAD)], SETTLE);
}

fn refused_dig(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands::run(session, THROWN);
    commands::run(session, CREATIVE);
    session.step("breaks a block with a negative sequence", &[broken().start(DIRT)], SETTLE);
}

fn recovered(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands::run(session, DUG);
    let hand = Sequence::default();
    session.step("places a block with a sequence", &[hand.place_on_top(GROUND)], SETTLE);
    commands::run(session, PLACED);
    commands::run(session, CLEARED);
}
