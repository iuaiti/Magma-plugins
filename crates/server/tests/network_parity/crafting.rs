use std::net::SocketAddr;

use calcite_protocol::play::ClickInput;

use super::clicks::{click, clicks, creative_slot};
use super::commands::run;
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use ClickInput::{Pickup, QuickMove, Swap};

enum Step {
    Click(&'static str, i16, i8, ClickInput),
    Command(&'static str),
    Creative(&'static str, i16, &'static str),
    Place(&'static str, &'static str, bool),
    PlaceRaw(&'static str, i32, i32),
}

use Step::{Click, Command, Creative, Place, PlaceRaw};

const SETUP: &[&str] = &[
    "clear",
    "item replace entity @s inventory.0 with oak_log 3",
    "item replace entity @s inventory.1 with oak_planks 5",
    "item replace entity @s inventory.2 with iron_ingot 4",
    "item replace entity @s inventory.3 with red_dye 2",
    "item replace entity @s inventory.4 with yellow_dye 2",
    "item replace entity @s inventory.5 with honey_bottle 5",
    r#"item replace entity @s inventory.6 with shulker_box[custom_name="Box"]"#,
    "item replace entity @s inventory.7 with blue_dye 2",
    "item replace entity @s inventory.8 with leather_helmet",
    "item replace entity @s inventory.9 with leather_helmet[dyed_color=255]",
    "scoreboard objectives add planks minecraft.crafted:minecraft.oak_planks",
    "scoreboard objectives add sticks minecraft.crafted:minecraft.stick",
    "scoreboard objectives setdisplay sidebar planks",
    "scoreboard objectives setdisplay list sticks",
];

const STEPS: &[Step] = &[
    Click("pick up logs", 9, 0, Pickup),
    Click("log into grid", 1, 1, Pickup),
    Click("logs back", 9, 0, Pickup),
    Click("shift craft once", 0, 0, QuickMove),
    Click("pick up two logs", 9, 0, Pickup),
    Click("two logs into grid", 1, 0, Pickup),
    Click("shift craft all", 0, 0, QuickMove),
    Click("pick up planks", 10, 0, Pickup),
    Click("plank top left", 1, 1, Pickup),
    Click("plank bottom left", 3, 1, Pickup),
    Click("planks back", 10, 0, Pickup),
    Click("take sticks", 0, 0, Pickup),
    Click("put sticks away", 19, 0, Pickup),
    Click("pick up planks again", 10, 0, Pickup),
    Click("plank one", 1, 1, Pickup),
    Click("plank two", 3, 1, Pickup),
    Click("planks back again", 10, 0, Pickup),
    Click("right click sticks", 0, 1, Pickup),
    Click("merge sticks", 19, 0, Pickup),
    Click("pick up iron", 11, 0, Pickup),
    Click("iron top right", 2, 1, Pickup),
    Click("iron bottom left", 3, 1, Pickup),
    Click("iron back", 11, 0, Pickup),
    Click("shift shears", 0, 0, QuickMove),
    Click("pick up iron for mirror", 11, 0, Pickup),
    Click("iron top left", 1, 1, Pickup),
    Click("iron bottom right", 4, 1, Pickup),
    Click("take mirrored shears", 0, 0, Pickup),
    Click("put shears away", 20, 0, Pickup),
    Click("pick up red", 12, 0, Pickup),
    Click("red top right", 2, 1, Pickup),
    Click("red back", 12, 0, Pickup),
    Click("pick up yellow", 13, 0, Pickup),
    Click("yellow bottom left", 3, 1, Pickup),
    Click("yellow back", 13, 0, Pickup),
    Click("shift orange", 0, 0, QuickMove),
    Click("pick up honey", 14, 0, Pickup),
    Click("honey into grid", 1, 1, Pickup),
    Click("honey back", 14, 0, Pickup),
    Click("take sugar", 0, 0, Pickup),
    Click("put sugar away", 21, 0, Pickup),
    Click("pick up bottle", 1, 0, Pickup),
    Click("put bottle away", 22, 0, Pickup),
    Click("pick up more honey", 14, 0, Pickup),
    Click("honey one", 1, 1, Pickup),
    Click("honey two", 1, 1, Pickup),
    Click("honey back again", 14, 0, Pickup),
    Click("take sugar with remainder", 0, 0, Pickup),
    Click("merge sugar", 21, 0, Pickup),
    Click("shift honey out", 1, 0, QuickMove),
    Click("pick up box", 15, 0, Pickup),
    Click("box into grid", 1, 0, Pickup),
    Click("pick up blue", 16, 0, Pickup),
    Click("blue into grid", 2, 1, Pickup),
    Click("blue back", 16, 0, Pickup),
    Click("take blue box", 0, 0, Pickup),
    Click("put box away", 15, 0, Pickup),
    Click("pick up helmet", 17, 0, Pickup),
    Click("helmet into grid", 1, 0, Pickup),
    Click("pick up last red", 12, 0, Pickup),
    Click("red with helmet", 2, 0, Pickup),
    Click("shift dyed helmet", 0, 0, QuickMove),
    Click("pick up blue helmet", 18, 0, Pickup),
    Click("blue helmet into grid", 1, 0, Pickup),
    Click("pick up last yellow", 13, 0, Pickup),
    Click("yellow with blue helmet", 3, 0, Pickup),
    Click("take mixed helmet", 0, 0, Pickup),
    Click("put mixed helmet away", 18, 0, Pickup),
    Command("gamerule limited_crafting true"),
    Command("recipe take @s minecraft:stick"),
    Click("planks for limited", 10, 0, Pickup),
    Click("limited top", 1, 1, Pickup),
    Click("limited bottom", 3, 1, Pickup),
    Command("recipe give @s minecraft:stick"),
    Click("limited bottom again", 3, 1, Pickup),
    Click("planks back after limited", 10, 0, Pickup),
    Command("gamerule limited_crafting false"),
    Click("swap result to hotbar", 0, 5, Swap),
    Click("swap sticks into grid", 1, 5, Swap),
    Click("shift sticks out of grid", 1, 0, QuickMove),
    Command("gamemode creative"),
    Creative("creative log into grid", 2, "oak_log 1"),
    Creative("creative planks into grid", 4, "oak_planks 1"),
    Command("gamemode survival"),
    Command("item replace entity @s player.crafting.0 with oak_log"),
    Command("item replace entity @s player.crafting.0 with air"),
    Command("clear @s oak_planks"),
    Click("pick up the log", 2, 0, Pickup),
];

const PLACING: &[Step] = &[
    Command("clear"),
    Command("item replace entity @s inventory.20 with iron_sword[damage=100,enchantments={vanishing_curse:1}]"),
    Command("item replace entity @s inventory.21 with iron_sword[damage=200,enchantments={sharpness:3}]"),
    Command("item replace entity @s inventory.22 with golden_sword[damage=5]"),
    Click("pick up cursed sword", 29, 0, Pickup),
    Click("cursed sword into grid", 1, 0, Pickup),
    Click("pick up sharp sword", 30, 0, Pickup),
    Click("sharp sword into grid", 4, 0, Pickup),
    Click("pick up golden sword", 31, 0, Pickup),
    Click("golden sword over sharp sword", 4, 0, Pickup),
    Click("sharp sword back", 30, 0, Pickup),
    Click("golden sword out", 4, 0, Pickup),
    Click("golden sword back", 31, 0, Pickup),
    Click("sharp sword again", 30, 0, Pickup),
    Click("sharp sword beside", 2, 0, Pickup),
    Click("take repaired sword", 0, 0, Pickup),
    Click("put repaired sword away", 32, 0, Pickup),
    Command("item replace entity @s inventory.0 with oak_planks 10"),
    Command("item replace entity @s inventory.1 with oak_planks 3"),
    Command("item replace entity @s inventory.2 with iron_ingot 3"),
    Command("item replace entity @s inventory.3 with oak_log 2"),
    Command("item replace entity @s inventory.4 with oak_planks[custom_name=\"Named\"] 5"),
    Command("recipe give @s *"),
    Place("place sticks", "minecraft:stick", false),
    Place("place sticks again", "minecraft:stick", false),
    Place("place all sticks", "minecraft:stick", true),
    Place("place sticks over a full grid", "minecraft:stick", false),
    Place("place shears", "minecraft:shears", false),
    Place("place planks from logs", "minecraft:oak_planks", true),
    Place("place without materials", "minecraft:honey_block", false),
    Command("recipe take @s minecraft:shears"),
    Place("place unknown recipe", "minecraft:shears", false),
    PlaceRaw("place missing display", 99999, 0),
    PlaceRaw("place negative display", -1, 0),
    PlaceRaw("place in another container", 0, 1),
    Command("gamemode creative"),
    Place("place in creative", "minecraft:stick", true),
    Command("gamemode spectator"),
    Place("place as spectator", "minecraft:stick", false),
    Command("gamemode survival"),
    Click("take placed result", 0, 0, QuickMove),
    Command("item replace entity @s inventory.5 with oak_log 2"),
    Place("place a smelting recipe without its input", "minecraft:cooked_beef", false),
    Command("item replace entity @s inventory.6 with oak_planks 16"),
    Place("place a 3x3 recipe", "minecraft:chest", false),
];

fn display(name: &str) -> i32 {
    let recipes = super::normalize::vanilla_recipes();
    let id = recipes.id_of(name).expect("the test names vanilla recipes");
    recipes.recipe(id).displays.start as i32
}

fn crafting(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, SETUP);
    for step in STEPS.iter().chain(PLACING) {
        match step {
            Click(label, slot, button, input) => clicks(session, &[click(label, *slot, *button, *input, &[], "")]),
            Command(command) => run(session, &[command]),
            Creative(label, slot, item) => creative_slot(session, label, *slot, item),
            Place(label, recipe, all) => place(session, label, display(recipe), 0, *all),
            PlaceRaw(label, display, container) => place(session, label, *display, *container, false),
        }
    }
    session.step("close with grid", &[calcite_protocol::play::container_close(0)], super::waits::STEP);
    place(session, "place a smelting recipe, whose crash disconnects", display("minecraft:charcoal"), 0, false);
}

fn place(session: &mut Session, label: &str, display: i32, container: i32, all: bool) {
    session.step(label, &[calcite_protocol::play::place_recipe(container, display, all)], super::waits::STEP);
}

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "inventory crafting", &[(OPERATOR, crafting)])
}
