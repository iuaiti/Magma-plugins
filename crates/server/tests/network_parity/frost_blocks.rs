use std::net::SocketAddr;

use calcite_data::Direction;

use super::commands::run;
use super::interaction::Sequence;
use super::join::Session;
use super::placement::{ground, place, place_beside};
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "frost-blocks";

const SETUP: &[&str] = &["gamerule random_tick_speed 0", "tp @s 0.5 -60 -2.5 0 40", "fill -3 -60 -1 3 -56 4 air"];
const ROW: [&str; 7] = ["calcite_wall", "polished_calcite_wall", "polished_calcite_brick_wall", "packed_ice_brick_wall", "snow_brick_wall", "calcite_pillar", "chiseled_packed_ice"];
const STAIRS: [&str; 5] = ["calcite_stairs", "polished_calcite_stairs", "polished_calcite_brick_stairs", "packed_ice_brick_stairs", "snow_brick_stairs"];
const SLABS: [&str; 5] = ["calcite_slab", "polished_calcite_slab", "polished_calcite_brick_slab", "packed_ice_brick_slab", "snow_brick_slab"];
const SINGLES: [&str; 5] = ["polished_calcite", "polished_calcite_bricks", "packed_ice_bricks", "snow_bricks", "chiseled_soulshale"];
const LOOKS: &[&str] = &["item replace entity @s weapon.mainhand with music_disc_flurry", "data get entity @s SelectedItem", "fill -3 -61 -1 3 -56 4 air", "fill -3 -61 -1 3 -61 4 stone"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, build)])
}

fn build(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, SETUP);
    let hand = Sequence::default();
    for (index, item) in ROW.iter().enumerate() {
        place(session, &hand, item, ground(index as i32 - 3, 1));
    }
    for (index, item) in STAIRS.iter().enumerate() {
        place(session, &hand, item, ground(index as i32 - 2, 2));
    }
    for (index, item) in SLABS.iter().enumerate() {
        place(session, &hand, item, ground(index as i32 - 2, 0));
        place_beside(session, &hand, item, [index as i32 - 2, -60, 0], Direction::Up);
    }
    for (index, item) in SINGLES.iter().enumerate() {
        place_beside(session, &hand, item, [index as i32 - 2, -60, 1], Direction::Up);
    }
    run(session, LOOKS);
}
