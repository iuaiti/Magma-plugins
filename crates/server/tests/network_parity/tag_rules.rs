use std::net::SocketAddr;
use std::time::Duration;

use super::commands::run;
use super::datapacks::run_reloading;
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "tag-rules";

const SETTLING: Duration = Duration::from_secs(3);
const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule block_drops false",
    "setblock 9 -60 6 sculk_sensor",
    "setblock 10 -60 6 redstone_lamp",
];
const COBBLESTONE: &[&str] = &["setblock 6 -60 4 cobblestone", "setblock 6 -60 4 air destroy"];
const DIRT: &[&str] = &["setblock 6 -60 4 dirt", "setblock 6 -60 4 air destroy"];
const STONE_WALL: &[&str] = &["fill 7 -60 0 7 -55 12 stone"];
const NO_WALL: &[&str] = &["fill 7 -60 0 7 -55 12 air"];
const QUIET: &[&str] = &["datapack enable \"file/quiet\""];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, listen)])
}

fn listen(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, SETUP);
    session.listen("the sensor settles", SETTLING);
    run(session, COBBLESTONE);
    session.listen("the sensor hears cobblestone break, clicks and cools down", SETTLING);
    run(session, DIRT);
    session.listen("dirt, which the pack dampens, breaks unheard", SETTLING);
    run(session, STONE_WALL);
    session.listen("the wall settles", SETTLING);
    run(session, COBBLESTONE);
    session.listen("stone, which the pack makes occlude, hides the break", SETTLING);
    run(session, NO_WALL);
    run_reloading(session, QUIET);
    run(session, COBBLESTONE);
    session.listen("a reloaded vibrations tag without block_destroy hears no break", SETTLING);
}
