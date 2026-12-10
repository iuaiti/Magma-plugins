use std::net::SocketAddr;

use calcite_data::Direction;
use calcite_protocol::play::{self, ClickInput};

use super::clicks::{Click, click, container_clicks};
use super::commands::run;
use super::interaction::{MAIN_HAND, Sequence};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::waits::STEP;
use ClickInput::{Pickup, PickupAll, QuickMove, Swap};

const TABLE: [i32; 3] = [2, -60, 0];
const SIDE: [f32; 3] = [0.0, 0.5, 0.5];

const SETUP: &[&str] = &[
    "tp @s 0.5 -60 0.5 -90 0",
    "setblock 2 -60 0 crafting_table",
    "clear",
    "item replace entity @s inventory.0 with oak_planks 64",
    "item replace entity @s inventory.1 with arrow 8",
    r#"item replace entity @s inventory.2 with lingering_potion[potion_contents={potion:"minecraft:poison"},custom_name="Fog"]"#,
    "item replace entity @s inventory.3 with brick 3",
    "item replace entity @s inventory.4 with angler_pottery_sherd",
    "item replace entity @s inventory.5 with oak_log 3",
    "item replace entity @s inventory.6 with filled_map[map_id=7]",
    "item replace entity @s inventory.7 with paper 8",
];

const CHEST_RING: &[Click] = &[
    click("pick up planks", 10, 0, Pickup, &[], ""),
    click("plank top left", 1, 1, Pickup, &[], ""),
    click("plank top", 2, 1, Pickup, &[], ""),
    click("plank top right", 3, 1, Pickup, &[], ""),
    click("plank left", 4, 1, Pickup, &[], ""),
    click("plank right", 6, 1, Pickup, &[], ""),
    click("plank bottom left", 7, 1, Pickup, &[], ""),
    click("plank bottom", 8, 1, Pickup, &[], ""),
    click("plank bottom right", 9, 1, Pickup, &[], ""),
    click("planks back", 10, 0, Pickup, &[], ""),
    click("shift a chest out", 0, 0, QuickMove, &[], ""),
];

const TIPPED_ARROWS: &[Click] = &[
    click("pick up arrows", 11, 0, Pickup, &[], ""),
    click("arrow top left", 1, 1, Pickup, &[], ""),
    click("arrow top", 2, 1, Pickup, &[], ""),
    click("arrow top right", 3, 1, Pickup, &[], ""),
    click("arrow left", 4, 1, Pickup, &[], ""),
    click("arrow right", 6, 1, Pickup, &[], ""),
    click("arrow bottom left", 7, 1, Pickup, &[], ""),
    click("arrow bottom", 8, 1, Pickup, &[], ""),
    click("arrow bottom right", 9, 1, Pickup, &[], ""),
    click("pick up potion", 12, 0, Pickup, &[], ""),
    click("potion in the middle", 5, 0, Pickup, &[], ""),
    click("take tipped arrows", 0, 0, Pickup, &[], ""),
    click("put tipped arrows away", 20, 0, Pickup, &[], ""),
    click("take back the bottle", 5, 0, Pickup, &[], ""),
    click("put the bottle away", 12, 0, Pickup, &[], ""),
];

const DECORATED_POT: &[Click] = &[
    click("pick up bricks", 13, 0, Pickup, &[], ""),
    click("brick back", 2, 1, Pickup, &[], ""),
    click("brick left", 4, 1, Pickup, &[], ""),
    click("brick right", 6, 1, Pickup, &[], ""),
    click("pick up the sherd", 14, 0, Pickup, &[], ""),
    click("sherd in front", 8, 0, Pickup, &[], ""),
    click("swap the pot to the hotbar", 0, 3, Swap, &[], ""),
];

const MAP_AND_LOGS: &[Click] = &[
    click("pick up paper", 17, 0, Pickup, &[], ""),
    click("paper top left", 1, 1, Pickup, &[], ""),
    click("paper top", 2, 1, Pickup, &[], ""),
    click("paper top right", 3, 1, Pickup, &[], ""),
    click("paper left", 4, 1, Pickup, &[], ""),
    click("paper right", 6, 1, Pickup, &[], ""),
    click("paper bottom left", 7, 1, Pickup, &[], ""),
    click("paper bottom", 8, 1, Pickup, &[], ""),
    click("paper bottom right", 9, 1, Pickup, &[], ""),
    click("pick up the map", 16, 0, Pickup, &[], ""),
    click("map in the middle", 5, 0, Pickup, &[], ""),
    click("shift the map out", 5, 0, QuickMove, &[], ""),
    click("pick up a paper", 1, 0, Pickup, &[], ""),
    click("gather the paper", 1, 0, PickupAll, &[], ""),
    click("paper back", 17, 0, Pickup, &[], ""),
    click("shift logs into the grid", 15, 0, QuickMove, &[], ""),
    click("shift planks out", 0, 0, QuickMove, &[], ""),
];

const SHERDS: &[&str] = &[
    "item replace entity @s inventory.9 with archer_pottery_sherd",
    "item replace entity @s inventory.10 with arms_up_pottery_sherd",
    "item replace entity @s inventory.11 with blade_pottery_sherd",
    "item replace entity @s inventory.12 with brewer_pottery_sherd",
];

const SHERD_POT: &[Click] = &[
    click("pick up the archer sherd", 19, 0, Pickup, &[], ""),
    click("archer sherd at the back", 2, 0, Pickup, &[], ""),
    click("pick up the arms up sherd", 20, 0, Pickup, &[], ""),
    click("arms up sherd on the left", 4, 0, Pickup, &[], ""),
    click("pick up the blade sherd", 21, 0, Pickup, &[], ""),
    click("blade sherd on the right", 6, 0, Pickup, &[], ""),
    click("pick up the brewer sherd", 22, 0, Pickup, &[], ""),
    click("brewer sherd in front", 8, 0, Pickup, &[], ""),
    click("shift the sherd pot out", 0, 0, QuickMove, &[], ""),
];

fn display(name: &str) -> i32 {
    let recipes = super::normalize::vanilla_recipes();
    let id = recipes.id_of(name).expect("the test names vanilla recipes");
    recipes.recipe(id).displays.start as i32
}

fn place(session: &mut Session, label: &str, recipe: &str, all: bool) {
    let container = session.transcript.container;
    session.step(label, &[play::place_recipe(container, display(recipe), all)], STEP);
}

fn table(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, SETUP);
    let hand = Sequence::default();
    let open = |hand: &Sequence| hand.click(MAIN_HAND, TABLE, Direction::West, SIDE);
    session.step("opens the table", &[open(&hand)], STEP);
    container_clicks(session, CHEST_RING);
    container_clicks(session, TIPPED_ARROWS);
    container_clicks(session, DECORATED_POT);
    container_clicks(session, MAP_AND_LOGS);
    run(session, SHERDS);
    container_clicks(session, SHERD_POT);
    run(session, &["recipe give @s *", "item replace entity @s inventory.8 with oak_planks 20"]);
    place(session, "places a crafting table", "minecraft:crafting_table", false);
    place(session, "places a chest", "minecraft:chest", false);
    place(session, "places all chests", "minecraft:chest", true);
    let container = session.transcript.container;
    session.step("closes with a full grid", &[play::container_close(container)], STEP);
    session.step("opens the table again", &[open(&hand)], STEP);
    place(session, "places tipped arrows", "minecraft:tipped_arrow", false);
    run(session, &["setblock 2 -60 0 air", "setblock 2 -60 0 crafting_table"]);
    session.step("opens the new table", &[open(&hand)], STEP);
    run(session, &["tp @s 12.5 -60 0.5"]);
    run(session, &["tp @s 0.5 -60 0.5", "gamemode spectator"]);
    session.step("opens it as a spectator", &[open(&hand)], STEP);
    let container = session.transcript.container;
    session.step("closes as a spectator", &[play::container_close(container)], STEP);
    run(session, &["gamemode survival"]);
    session.step("opens the table for a smelting recipe", &[open(&hand)], STEP);
    place(session, "places charcoal, whose crash disconnects", "minecraft:charcoal", false);
}

fn smithing(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    let hand = Sequence::default();
    session.step("opens the table", &[hand.click(MAIN_HAND, TABLE, Direction::West, SIDE)], STEP);
    place(session, "places a netherite sword", "minecraft:netherite_sword_smithing", false);
}

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "crafting table", &[(OPERATOR, table), (OPERATOR, smithing)])
}
