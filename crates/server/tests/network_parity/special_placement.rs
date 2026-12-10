use std::net::SocketAddr;

use calcite_data::Direction;

use super::commands::run;
use super::interaction::{MAIN_HAND, Sequence, select};
use super::join::Session;
use super::placement::{CLEAR, DOWN, KILL_DROPS, LEVEL, RESTORE, SETUP, SOUTH, ground, hold, look, place, place_beside, sneak};
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::waits::STEP;

const UP: f32 = -60.0;
const NEAR_THE_FAR_SIDE: &[&str] = &["tp @s 1.5 -60 3.5"];
const BACK_AT_THE_START: &[&str] = &["tp @s 0.5 -60 0.5 0 30"];
const CIRCUIT: &[&str] = &[
    "setblock -2 -60 3 redstone_block",
    "setblock -1 -60 3 redstone_block",
    "setblock 2 -60 4 redstone_block",
    "setblock 1 -60 4 repeater[facing=east,powered=true]",
    "setblock 0 -61 2 hopper",
    "setblock 3 -61 2 stone_slab",
    "setblock 2 -61 2 stone_slab[type=top]",
    "setblock -3 -60 5 stone",
    "setblock 1 -60 5 stone",
];
const POND: &[&str] = &[
    "fill -4 -61 1 4 -61 6 glass",
    "fill -3 -61 2 3 -61 5 water",
    "setblock 3 -59 6 stone",
    "setblock 2 -61 1 stone",
];
const CAVE: &[&str] = &[
    "fill -3 -57 1 3 -57 6 stone",
    "fill -3 -61 4 3 -61 6 end_stone",
    "setblock 3 -61 2 farmland",
    "setblock 2 -59 3 stone",
    "setblock -1 -61 1 soul_sand",
    "fill -2 -60 1 0 -60 1 soul_sand",
];
const GARDEN: &[&str] = &[
    "fill -4 -60 1 4 -59 1 glass",
    "fill -4 -60 3 4 -59 3 glass",
    "fill -4 -60 2 -4 -59 2 glass",
    "fill 4 -60 2 4 -59 2 glass",
    "fill -3 -61 2 3 -61 2 sand",
    "fill -3 -60 2 3 -59 2 water",
    "fill -3 -57 4 3 -57 6 stone",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "placement-special", &[(OPERATOR, place_special)])
}

fn place_special(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.scattered_drops = true;
    let hand = Sequence::default();
    run(session, SETUP);
    place_redstone(session, &hand);
    run(session, &[CLEAR, KILL_DROPS, RESTORE]);
    place_supports(session, &hand);
    run(session, &[CLEAR, KILL_DROPS, RESTORE]);
    place_natural(session, &hand);
    run(session, &[CLEAR, KILL_DROPS, RESTORE]);
    session.transcript.mask_plant_ages = true;
    place_growing(session, &hand);
    run(session, &[CLEAR, KILL_DROPS, RESTORE]);
    session.transcript.mask_plant_ages = false;
    place_technical(session, &hand);
}

fn place_redstone(session: &mut Session, hand: &Sequence) {
    run(session, CIRCUIT);
    place(session, hand, "redstone", ground(-3, 2));
    place(session, hand, "redstone", ground(-3, 3));
    sneak(session, true);
    place(session, hand, "redstone", [0, -61, 2]);
    sneak(session, false);
    place(session, hand, "redstone", ground(-1, 2));
    place(session, hand, "redstone", [3, -61, 2]);
    place(session, hand, "comparator", ground(-2, 4));
    place(session, hand, "repeater", ground(-1, 4));
    place(session, hand, "repeater", ground(0, 4));
    place(session, hand, "comparator", [3, -61, 2]);
    place(session, hand, "repeater", [2, -61, 2]);
    place_beside(session, hand, "tripwire_hook", [-3, -60, 5], Direction::East);
    place_beside(session, hand, "tripwire_hook", [1, -60, 5], Direction::West);
    place(session, hand, "string", ground(-1, 5));
    place(session, hand, "string", ground(3, 5));
    run(session, NEAR_THE_FAR_SIDE);
    place(session, hand, "string", ground(3, 6));
    run(session, BACK_AT_THE_START);
}

fn use_toward(session: &mut Session, hand: &Sequence, item: &str, rotation: [f32; 2]) {
    hold(session, item);
    session.step(&format!("uses {item} toward {rotation:?}"), &[hand.use_item(MAIN_HAND, rotation)], STEP);
}

fn place_supports(session: &mut Session, hand: &Sequence) {
    run(session, POND);
    use_toward(session, hand, "lily_pad", [0.0, 30.0]);
    use_toward(session, hand, "frogspawn", [45.0, 10.0]);
    use_toward(session, hand, "lily_pad", [-45.0, 30.0]);
    use_toward(session, hand, "lily_pad", [0.0, UP]);
    place(session, hand, "lily_pad", [1, -61, 3]);
    place(session, hand, "scaffolding", [2, -61, 1]);
    place(session, hand, "scaffolding", [2, -60, 1]);
    place_beside(session, hand, "scaffolding", [2, -60, 1], Direction::West);
    sneak(session, true);
    place_beside(session, hand, "scaffolding", [2, -60, 1], Direction::West);
    sneak(session, false);
    run(session, NEAR_THE_FAR_SIDE);
    place_beside(session, hand, "scaffolding", [3, -59, 6], Direction::West);
    run(session, BACK_AT_THE_START);
}

fn place_natural(session: &mut Session, hand: &Sequence) {
    run(session, CAVE);
    look(session, SOUTH, DOWN);
    place(session, hand, "pointed_dripstone", ground(-3, 2));
    place(session, hand, "pointed_dripstone", [-3, -60, 2]);
    look(session, SOUTH, UP);
    place_beside(session, hand, "pointed_dripstone", [-2, -57, 2], Direction::Down);
    place_beside(session, hand, "pointed_dripstone", [-2, -58, 2], Direction::Down);
    sneak(session, true);
    place_beside(session, hand, "sulfur_spike", [-1, -57, 2], Direction::Down);
    sneak(session, false);
    look(session, SOUTH, LEVEL);
    place(session, hand, "pointed_dripstone", ground(-2, 2));
    place(session, hand, "chorus_plant", [0, -61, 4]);
    place(session, hand, "chorus_plant", [0, -60, 4]);
    place_beside(session, hand, "chorus_plant", [0, -59, 4], Direction::East);
    place(session, hand, "pale_moss_carpet", ground(-1, 3));
    place(session, hand, "dirt_path", ground(1, 2));
    place(session, hand, "dirt_path", ground(2, 3));
    place(session, hand, "carrot", [3, -61, 2]);
    place(session, hand, "sweet_berries", ground(1, 3));
    place(session, hand, "wither_skeleton_skull", [-1, -60, 1]);
    place(session, hand, "wither_skeleton_skull", [0, -60, 1]);
    place(session, hand, "chiseled_bookshelf", [2, -61, 4]);
    place(session, hand, "comparator", [2, -61, 5]);
    place(session, hand, "pale_oak_log", [1, -61, 5]);
    hold(session, "potato");
    session.step("eats a potato it can't plant", &[hand.place_on_top([3, -61, 5]), select(1)], STEP);
    session.step("selects the first slot", &[select(0)], STEP);
}

fn place_growing(session: &mut Session, hand: &Sequence) {
    run(session, GARDEN);
    place(session, hand, "kelp", [-2, -61, 2]);
    place(session, hand, "kelp", [-2, -60, 2]);
    place(session, hand, "kelp", ground(-3, 5));
    place(session, hand, "twisting_vines", ground(-1, 5));
    place(session, hand, "twisting_vines", [-1, -60, 5]);
    look(session, SOUTH, UP);
    place_beside(session, hand, "weeping_vines", [1, -57, 5], Direction::Down);
    place_beside(session, hand, "weeping_vines", [1, -58, 5], Direction::Down);
    place_beside(session, hand, "glow_berries", [2, -57, 5], Direction::Down);
    look(session, SOUTH, LEVEL);
    place(session, hand, "tube_coral_block", [0, -61, 2]);
    run(session, &["tick freeze"]);
    place(session, hand, "brain_coral_block", ground(0, 5));
    run(session, &[CLEAR, "tick unfreeze"]);
}

const QUIET_COMMAND_BLOCK: &str = r#"command_block[block_entity_data={id:"minecraft:command_block",Command:"say hi",UpdateLastExecution:0b}]"#;
const LOGGING_TEST_BLOCK: &str = r#"test_block[block_state={mode:"log"},block_entity_data={id:"minecraft:test_block",message:"hello"}]"#;

fn place_technical(session: &mut Session, hand: &Sequence) {
    place(session, hand, "jigsaw", ground(-2, 2));
    look(session, SOUTH, DOWN);
    place(session, hand, "jigsaw", ground(-1, 2));
    look(session, SOUTH, LEVEL);
    place(session, hand, "test_block", ground(1, 2));
    place(session, hand, LOGGING_TEST_BLOCK, ground(2, 2));
    run(session, &["setblock 2 -60 3 redstone_block", "setblock 1 -60 3 redstone_block", "setblock 2 -60 3 air", "setblock 2 -60 3 redstone_block"]);
    place(session, hand, "command_block", ground(-3, 4));
    place(session, hand, "chain_command_block", ground(-2, 4));
    place(session, hand, "repeating_command_block", ground(-1, 4));
    place(session, hand, QUIET_COMMAND_BLOCK, ground(0, 4));
    place(session, hand, "structure_block", ground(2, 4));
    place(session, hand, "structure_block[block_state={mode:\"corner\"}]", ground(3, 4));
    run(session, &["setblock 0 -60 5 redstone_block", "setblock 3 -60 5 redstone_block"]);
    hold(session, "air");
    session.step("opens the command block", &[hand.place_on_top([-3, -60, 4])], STEP);
    session.step("uses the structure block", &[hand.place_on_top([2, -60, 4])], STEP);
    session.step("uses the test block", &[hand.place_on_top([1, -60, 2])], STEP);
    session.step("uses the jigsaw", &[hand.place_on_top([-2, -60, 2])], STEP);
}
