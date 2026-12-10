use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::Direction;
use calcite_protocol::play::{self, MovePlayer};

use super::interaction::{MAIN_HAND, Sequence};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "pours";

const STAND: [f64; 3] = [0.5, -60.0, 0.5];
const SETTLE: Duration = Duration::from_millis(1500);
const TOP: [f32; 3] = [0.5, 1.0, 0.5];
const DIRT: [i32; 3] = [0, -61, 2];
const SCENE: &[&str] = &["gamerule random_tick_speed 0", "tp @s 0.5 -60 0.5 0 60", "clear @s", "setblock 0 -61 2 dirt"];
const POURS: &[(&str, &str, &str)] = &[
    ("creative", "item replace entity @s weapon.mainhand with potion[potion_contents={potion:\"minecraft:water\"}]", "pours a water bottle in creative"),
    ("survival", "item replace entity @s weapon.mainhand with potion[potion_contents={potion:\"minecraft:water\"}]", "pours a water bottle"),
    ("survival", "item replace entity @s weapon.mainhand with potion[potion_contents={potion:\"minecraft:water\"},use_remainder={id:\"minecraft:diamond\"}]", "pours a bottle that leaves a diamond"),
    ("survival", "item replace entity @s weapon.mainhand with potion[potion_contents={potion:\"minecraft:water\"},!use_remainder]", "pours a bottle that leaves nothing"),
    ("survival", "item replace entity @s weapon.mainhand with potion[potion_contents={potion:\"minecraft:water\"},max_stack_size=4] 3", "pours one of three stacked bottles"),
];
const LOOKS: &[&str] = &["data get entity @s Inventory", "execute if block 0 -61 2 mud", "clear @s", "setblock 0 -61 2 dirt"];
const BROKEN: &[&str] = &[
    "gamemode creative @s",
    "give @s iron_sword[damage=250]",
    "give @s iron_sword[damage=251]",
    "give @s iron_sword[damage=249]",
    "give @s iron_sword[damage=300,unbreakable={}]",
    "give @s stick[damage=5]",
    "give @s stick[max_damage=3,max_stack_size=1,damage=3]",
    "item replace entity @s armor.head with diamond_helmet[damage=400]",
    "data get entity @s Inventory",
    "clear @s",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, pour), (OPERATOR, broken)])
}

fn pour(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands(session, SCENE);
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    let hand = Sequence::default();
    for (mode, item, label) in POURS {
        let mode = format!("gamemode {mode} @s");
        commands(session, &[mode.as_str(), *item]);
        session.step(label, &[hand.click(MAIN_HAND, DIRT, Direction::Up, TOP)], SETTLE);
        commands(session, LOOKS);
    }
    commands(session, &["gamemode creative @s"]);
}

fn broken(session: &mut Session) {
    commands(session, BROKEN);
}

fn commands(session: &mut Session, commands: &[&str]) {
    for command in commands {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    }
}
