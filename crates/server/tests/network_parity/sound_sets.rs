use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer, MoveVehicle};

use super::combat::MEDIC;
use super::farm::{commands, gather};
use super::interaction::{Sequence, select};
use super::party::{Party, compare_parties};
use super::players::OPERATOR;

pub const GROUP: &str = "sound-sets";
const SETTLE: Duration = Duration::from_millis(600);
const GROUND: f64 = -60.0;
const FORWARD: u8 = 1;
const STILL: u8 = 0;
const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "fill -4 -61 -4 12 -61 2 stone",
    "fill -4 -61 3 12 -61 6 dirt",
    "tp Medic 0.5 -60 4.5",
    "tp Operator 0.5 -60 0.5",
    "clear Operator",
    "item replace entity Operator hotbar.0 with stone 4",
];
const DONKEY: &[&str] = &[
    r#"summon donkey 6.5 -60 -1.5 {NoAI:1b,UUID:[I;7,7,31,1],Tame:1b,PersistenceRequired:1b,Rotation:[-90f,0f],Tags:["steed"],equipment:{saddle:{id:"minecraft:saddle"}}}"#,
    "ride Operator mount @e[tag=steed,limit=1]",
];
const STONE_STRIDE: [f64; 4] = [7.5, 8.5, 9.5, 10.5];
const DIRT_STRIDE: [f64; 5] = [-0.5, 0.5, 1.5, 2.5, 3.5];
const DONE: &[&str] = &["ride Operator dismount"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_parties((vanilla, None), (ours, None), GROUP, listen)
}

fn walk(party: &mut Party<'_>, label: &str, path: &[([f64; 3], bool)]) {
    let mut packets: Vec<Vec<u8>> = Vec::new();
    for &(position, on_ground) in path {
        let movement = MovePlayer { position: Some(position), rotation: None, on_ground, horizontal_collision: false };
        packets.push(play::move_player(&movement));
        packets.push(play::client_tick_end());
    }
    party.step_for(OPERATOR, label, &packets, SETTLE);
}

fn ride(party: &mut Party<'_>, label: &str, input: u8, path: &[[f64; 3]]) {
    let mut packets = vec![play::player_input_flags(input)];
    for &position in path {
        packets.push(play::move_vehicle(&MoveVehicle { position, rotation: [-90.0, 0.0], on_ground: true }));
        packets.push(play::client_tick_end());
    }
    party.step_for(OPERATOR, label, &packets, SETTLE);
}

fn listen(party: &mut Party<'_>) {
    gather(party);
    party.confirm_teleports(OPERATOR);
    commands(party, SETUP, SETTLE);
    let hand = Sequence::default();
    party.step(OPERATOR, "places stone for the medic to hear", &[select(0), hand.place_on_top([2, -61, 0])]);
    let stroll: Vec<([f64; 3], bool)> = (1..=5).map(|step| ([0.5 + f64::from(step), GROUND, -1.5], true)).collect();
    walk(party, "walks along the stone", &stroll);
    commands(party, &["gamemode survival Operator"], SETTLE);
    walk(party, "falls five blocks onto stone", &[([5.5, GROUND + 5.0, -1.5], false), ([5.5, GROUND, -1.5], true)]);
    commands(party, &["gamemode creative Operator"], SETTLE);
    commands(party, DONKEY, SETTLE);
    let on_stone: Vec<[f64; 3]> = STONE_STRIDE.iter().map(|&x| [x, GROUND, -1.5]).collect();
    ride(party, "rides the donkey over stone the pack calls wooden", FORWARD, &on_stone);
    let to_dirt: Vec<[f64; 3]> = DIRT_STRIDE.iter().map(|&z| [10.5, GROUND, z]).collect();
    ride(party, "rides it onto dirt", FORWARD, &to_dirt);
    ride(party, "stops", STILL, &[]);
    commands(party, DONE, SETTLE);
    party.step(MEDIC, "keeps listening", &[play::client_tick_end()]);
}
