use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play;

use super::commands::{self, step_ticks_in_phase, synced_command};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;

pub const GROUP: &str = "slimes";

const SETTLE: Duration = Duration::from_millis(1500);
const DYING: Duration = Duration::from_millis(3500);
const UNLOADING: Duration = Duration::from_millis(4000);
const PERFORM_RESPAWN: i32 = 0;
const HOME: &str = "tp @s 0.5 -60 -6.5 0 0";

const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "difficulty normal",
    "forceload add -16 -16 15 15",
    HOME,
];
const CUBES: &[&str] = &[
    r#"summon slime 3.5 -60 0.5 {NoAI:1b,Size:0,UUID:[I;7,9,1,1],Rotation:[90f,0f],DeathLootTableSeed:21L,Tags:["tiny"]}"#,
    r#"summon slime -2.5 -60 0.5 {NoAI:1b,Size:1,UUID:[I;7,9,1,2],Rotation:[0f,0f],DeathLootTableSeed:22L,Tags:["small"]}"#,
    r#"summon slime 0.5 -60 4.5 {NoAI:1b,Size:3,UUID:[I;7,9,1,3],Rotation:[180f,0f],CustomName:"Blob",PersistenceRequired:1b,DeathLootTableSeed:23L,Tags:["big"]}"#,
    r#"summon slime 0.5 -60 12.5 {NoAI:1b,Size:9,UUID:[I;7,9,1,4],Rotation:[45f,0f],Tags:["huge"]}"#,
    r#"summon slime 6.5 -60 4.5 {NoAI:1b,Size:-5,UUID:[I;7,9,1,5],Rotation:[0f,0f],DeathLootTableSeed:27L,Tags:["shrunk"]}"#,
    r#"summon magma_cube -6.5 -60 0.5 {NoAI:1b,Size:0,UUID:[I;7,9,1,6],Rotation:[0f,0f],DeathLootTableSeed:24L,Tags:["ember"]}"#,
    r#"summon magma_cube -6.5 -60 4.5 {NoAI:1b,Size:1,UUID:[I;7,9,1,7],Rotation:[0f,0f],DeathLootTableSeed:25L,Tags:["coal"]}"#,
    r#"summon magma_cube -6.5 -60 9.5 {NoAI:1b,Size:3,UUID:[I;7,9,1,8],Rotation:[270f,0f],DeathLootTableSeed:26L,Tags:["lump"]}"#,
];
const TAGS: [&str; 8] = ["tiny", "small", "big", "huge", "shrunk", "ember", "coal", "lump"];
const LOOKS: [&str; 6] = [
    "data get entity @e[tag={},limit=1] Size",
    "data get entity @e[tag={},limit=1] Health",
    "attribute @e[tag={},limit=1] minecraft:max_health get",
    "attribute @e[tag={},limit=1] minecraft:movement_speed get",
    "attribute @e[tag={},limit=1] minecraft:attack_damage get",
    "attribute @e[tag={},limit=1] minecraft:armor get",
];
const SAVED: &[&str] = &[
    "data get entity @e[tag=tiny,limit=1] wasOnGround",
    "data get entity @e[tag=big,limit=1] CustomName",
    "data get entity @e[tag=big,limit=1] PersistenceRequired",
    "data get entity @e[tag=lump,limit=1] wasOnGround",
    "execute unless entity @e[tag=huge,nbt={Age:0}]",
];
const HURTS: &[&str] = &[
    "damage @e[tag=tiny,limit=1] 0.5 minecraft:generic",
    "damage @e[tag=small,limit=1] 1 minecraft:generic",
    "damage @e[tag=big,limit=1] 1 minecraft:generic",
    "damage @e[tag=huge,limit=1] 1 minecraft:generic",
    "damage @e[tag=ember,limit=1] 0.5 minecraft:generic",
    "damage @e[tag=coal,limit=1] 1 minecraft:generic",
    "damage @e[tag=lump,limit=1] 1 minecraft:generic",
    "data get entity @e[tag=huge,limit=1] Health",
    "data get entity @e[tag=lump,limit=1] Health",
];
const LOOT: &[&str] = &[
    "loot give @s kill @e[tag=tiny,limit=1]",
    "loot give @s kill @e[tag=small,limit=1]",
    "loot give @s kill @e[tag=big,limit=1]",
    "loot give @s kill @e[tag=ember,limit=1]",
    "loot give @s kill @e[tag=coal,limit=1]",
    "loot give @s kill @e[tag=lump,limit=1]",
    "clear @s",
];
const CLAMPED: &[&str] = &[
    "forceload add 0 -400",
    r#"summon slime 0.5 -60 -399.5 {NoAI:1b,Size:200,UUID:[I;7,9,1,9],Tags:["colossal"]}"#,
    "data get entity @e[tag=colossal,limit=1] Size",
    "attribute @e[tag=colossal,limit=1] minecraft:max_health get",
    "data merge entity @e[tag=colossal,limit=1] {Size:0}",
    "data get entity @e[tag=colossal,limit=1] Size",
    "data get entity @e[tag=colossal,limit=1] Health",
    "kill @e[tag=colossal]",
];
const UNCLAMPED: &[&str] = &["forceload remove 0 -400"];
const SLAIN_NEAR: &[&str] = &[
    "gamerule mob_drops true",
    "damage @e[tag=tiny,limit=1] 100 minecraft:generic",
    "damage @e[tag=shrunk,limit=1] 100 minecraft:player_attack by @s",
    "damage @e[tag=ember,limit=1] 100 minecraft:generic",
];
const NEAR_GONE: &[&str] = &["gamerule mob_drops false", "kill @e[type=item]", "kill @e[type=experience_orb]"];
const AWAY: &[&str] = &["tp @s 0.5 -60 300.5 0 0"];
const SLAIN_FAR: &[&str] = &[
    "damage @e[tag=small,limit=1] 100 minecraft:generic",
    "damage @e[tag=big,limit=1] 100 minecraft:generic",
    "damage @e[tag=huge,limit=1] 100 minecraft:generic",
    "damage @e[tag=coal,limit=1] 100 minecraft:generic",
    "damage @e[tag=lump,limit=1] 100 minecraft:generic",
];
const OFFSPRING: &[&str] = &[
    "execute unless entity @e[tag=small]",
    "execute if entity @e[type=slime,x=-2.5,y=-59.5,z=0.5,distance=..0.6,nbt={Size:0,Health:1.0f},limit=1]",
    "execute if entity @e[type=slime,x=0.5,y=-59.5,z=4.5,distance=..0.8,nbt={Size:1,Health:4.0f,PersistenceRequired:1b,NoAI:1b},limit=1]",
    "execute if entity @e[type=slime,name=Blob,limit=1]",
    "execute unless entity @e[type=slime,name=Blob,nbt={Size:3}]",
    "execute if entity @e[type=slime,x=0.5,y=-59.5,z=12.5,distance=..1.9,nbt={Size:4,Health:25.0f},limit=1]",
    "execute if entity @e[type=magma_cube,x=-6.5,y=-59.5,z=4.5,distance=..0.6,nbt={Size:0,Health:1.0f},limit=1]",
    "execute if entity @e[type=magma_cube,x=-6.5,y=-59.5,z=9.5,distance=..0.8,nbt={Size:1,Health:4.0f},limit=1]",
    "attribute @e[type=magma_cube,x=-6.5,y=-59.5,z=9.5,distance=..0.8,limit=1] minecraft:armor get",
    "attribute @e[type=magma_cube,x=-6.5,y=-59.5,z=9.5,distance=..0.8,limit=1] minecraft:attack_damage get",
];
const HUSHED: &[&str] = &[
    "gamerule send_command_feedback false",
    "gamerule log_admin_commands false",
    "execute as @e[type=slime,name=Blob] run data remove entity @s CustomName",
];
const CULL: &[&str] = &["kill @e[type=slime]", "kill @e[type=magma_cube]"];
const CULLS: usize = 4;
const UNHUSHED: &[&str] = &["gamerule log_admin_commands true", "gamerule send_command_feedback true"];
const BACK: &[&str] = &["forceload remove -16 -16 15 15", HOME];

const STOW: &[&str] = &[
    r#"summon slime -4.5 -60 4.5 {NoAI:1b,Size:2,UUID:[I;7,9,4,1],Rotation:[30f,0f],CustomName:"Kept",Health:5.0f,wasOnGround:1b,Tags:["kept"]}"#,
    r#"summon magma_cube -2.5 -60 4.5 {NoAI:1b,Size:1,UUID:[I;7,9,4,2],Rotation:[60f,0f],Tags:["kept"]}"#,
    "tp @s 0.5 -60 300.5 0 0",
];
const STOWED: &[&str] = &["execute unless entity @e[tag=kept]"];
const FETCH: &[&str] = &[HOME];
const FETCHED: &[&str] = &[
    "data get entity @e[type=slime,tag=kept,limit=1] Size",
    "data get entity @e[type=slime,tag=kept,limit=1] Health",
    "data get entity @e[type=slime,tag=kept,limit=1] wasOnGround",
    "data get entity @e[type=slime,tag=kept,limit=1] CustomName",
    "attribute @e[type=slime,tag=kept,limit=1] minecraft:max_health get",
    "data get entity @e[type=magma_cube,tag=kept,limit=1] Size",
    "data get entity @e[type=magma_cube,tag=kept,limit=1] Health",
    "attribute @e[type=magma_cube,tag=kept,limit=1] minecraft:armor get",
    "data merge entity @e[type=slime,tag=kept,limit=1] {Size:0}",
    "kill @e[tag=kept]",
];

const ARENA: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamerule natural_health_regeneration false",
    "difficulty normal",
    "forceload add 0 192 31 223",
    "gamemode creative",
    "tp @s 8.5 -60 200.5 0 0",
    "tick freeze",
];
const TOUCHER: &[&str] = &[
    r#"summon slime 8.5 -60 201.0 {Size:1,UUID:[I;7,9,2,1],Rotation:[0f,0f],Tags:["toucher"],attributes:[{id:"minecraft:attack_damage",base:100.0d}]}"#,
];
const EXPOSED: &[&str] = &["gamemode survival"];
const RECOVER: &[&str] = &["gamemode creative", "tick unfreeze"];
const TOUCHERS_GONE: &[&str] = &["data merge entity @e[tag=toucher,limit=1] {Size:0}", "kill @e[type=slime]", "kill @e[type=magma_cube]"];
const SECOND_ARENA: &[&str] = &["tp @s 24.5 -60 216.5 0 0", "tick freeze"];
const BURNER: &[&str] = &[
    r#"summon magma_cube 24.5 -60 216.8 {Size:0,UUID:[I;7,9,2,2],Rotation:[0f,0f],Tags:["burner"],attributes:[{id:"minecraft:attack_damage",base:100.0d}]}"#,
];
const THIRD_ARENA: &[&str] = &["tp @s 8.5 -60 216.5 0 0", "tick freeze"];
const KEPT_AWAY: &[&str] = &[
    r#"summon slime 8.5 -60 217.0 {Motion:[0.0d,-0.1d,0.0d],Size:1,UUID:[I;7,9,2,3],Rotation:[0f,0f],Tags:["toucher"],attributes:[{id:"minecraft:attack_damage",base:100.0d}],equipment:{mainhand:{id:"minecraft:stick",count:1,components:{"minecraft:attack_range":{min_reach:8.0f,max_reach:9.0f}}}},drop_chances:{mainhand:0.0f}}"#,
];
const UNTOUCHED: &[&str] = &["data get entity @s Health"];
const RIDDEN: &[&str] = &[
    r#"summon slime 12.5 -60 216.5 {NoAI:1b,Size:3,UUID:[I;7,9,5,1],Rotation:[0f,0f],Tags:["mount"],attributes:[{id:"minecraft:scale",base:1.5d}],Passengers:[{id:"minecraft:armor_stand",NoGravity:1b,UUID:[I;7,9,5,2],Tags:["rider"]}]}"#,
    "tick step 2",
    "data get entity @e[tag=rider,limit=1] Pos",
    "kill @e[tag=rider]",
    "data merge entity @e[tag=mount,limit=1] {Size:0}",
    "kill @e[tag=mount]",
];
const ARENA_GONE: &[&str] = &["forceload remove 0 192 31 223", "gamerule natural_health_regeneration true", HOME];

const FORGE: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "difficulty normal",
    HOME,
    "fill 8 -60 -2 12 -60 2 minecraft:glass",
    "fill 9 -60 -1 11 -60 1 minecraft:lava",
    "tick freeze",
];
const MOLTEN: &str = r#"summon magma_cube 10.5 -60 0.5 {NoAI:1b,Size:0,UUID:[I;7,9,3,1],Rotation:[0f,0f],Tags:["molten"]}"#;
const KINDLED: &[&str] = &[
    r#"summon magma_cube 0.5 -60 6.5 {NoAI:1b,Size:1,UUID:[I;7,9,3,2],Rotation:[0f,0f],Fire:100s,Tags:["kindled"]}"#,
    r#"summon slime 10.5 -60 -0.5 {NoAI:1b,Size:0,UUID:[I;7,9,3,3],Rotation:[0f,0f],Tags:["dipped"]}"#,
    r#"summon slime -3.5 -60 6.5 {NoAI:1b,Size:0,UUID:[I;7,9,3,4],Rotation:[0f,0f],Fire:30s,Tags:["singed"]}"#,
];
const SOAK_TICKS: u64 = 25;
const SOAKED: &[&str] = &[
    "data get entity @e[tag=molten,limit=1] Health",
    "data get entity @e[tag=molten,limit=1] Fire",
    "data get entity @e[tag=molten,limit=1] HasVisualFire",
    "data get entity @e[tag=kindled,limit=1] Fire",
    "data get entity @e[tag=kindled,limit=1] Health",
    "execute unless entity @e[tag=dipped]",
    "execute unless entity @e[tag=singed]",
    "damage @e[tag=molten,limit=1] 4 minecraft:lava",
    "damage @e[tag=kindled,limit=1] 4 minecraft:in_fire",
    "damage @e[tag=kindled,limit=1] 4 minecraft:on_fire",
    "data get entity @e[tag=kindled,limit=1] Health",
];
const QUENCH: &[&str] = &["fill 8 -60 -2 12 -60 2 minecraft:air", "data merge entity @e[tag=kindled,limit=1] {Size:0}", "kill @e[type=magma_cube]"];
const DYING_TICKS: u64 = 35;
const FORGE_GONE: &[&str] = &["tick unfreeze"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios(
        (vanilla, None),
        (ours, None),
        GROUP,
        &[(OPERATOR, stowed), (OPERATOR, touch), (OPERATOR, forge), (OPERATOR, sizes)],
    )
}

fn looks() -> Vec<String> {
    TAGS.iter().flat_map(|tag| LOOKS.iter().map(move |look| look.replace("{}", tag))).collect()
}

fn run_owned(session: &mut Session, commands: &[String]) {
    let borrowed: Vec<&str> = commands.iter().map(String::as_str).collect();
    commands::run(session, &borrowed);
}

fn commands_settled(session: &mut Session, commands: &[&str], quiet: Duration) {
    for command in commands {
        session.step(&format!("/{command}"), &[play::chat_command(command)], quiet);
    }
}

fn sizes(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.scattered_drops = true;
    commands::run(session, SETUP);
    commands::run(session, CUBES);
    run_owned(session, &looks());
    commands::run(session, SAVED);
    commands::run(session, HURTS);
    commands::run(session, LOOT);
    commands::run(session, CLAMPED);
    session.step("waits for the colossal slime to die", &[], DYING);
    commands::run(session, UNCLAMPED);
    commands::run(session, SLAIN_NEAR);
    session.step("waits for the tiny cubes to die", &[], DYING);
    commands::run(session, NEAR_GONE);
    session.defer_teleports();
    commands_settled(session, AWAY, SETTLE);
    session.confirm_teleport();
    session.transcript.confirm_teleports = true;
    commands::run(session, SLAIN_FAR);
    session.step("waits for the cubes to split", &[], DYING);
    commands::run(session, OFFSPRING);
    commands::run(session, HUSHED);
    for _ in 0..CULLS {
        commands_settled(session, CULL, SETTLE);
        session.step("waits for the offspring to split", &[], DYING);
    }
    commands::run(session, UNHUSHED);
    commands::run(session, BACK);
}

fn stowed(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands::run(session, &["gamerule random_tick_speed 0", "gamerule mob_drops false", "difficulty normal", HOME]);
    commands::run(session, &STOW[..STOW.len() - 1]);
    commands_settled(session, &STOW[STOW.len() - 1..], SETTLE);
    session.step("waits for the chunk to unload", &[], UNLOADING);
    commands::run(session, STOWED);
    commands_settled(session, FETCH, SETTLE);
    session.step("waits for the chunk to load", &[], UNLOADING);
    commands::run(session, FETCHED);
    session.step("waits for the cubes to die", &[], DYING);
}

fn touch(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands::run(session, ARENA);
    commands_settled(session, EXPOSED, SETTLE);
    commands_settled(session, TOUCHER, SETTLE);
    session.step("respawns after the slime's blow", &[play::client_command(PERFORM_RESPAWN)], SETTLE);
    commands::run(session, RECOVER);
    session.transcript.hide_system_chat = true;
    commands_settled(session, TOUCHERS_GONE, SETTLE);
    session.step("waits for the slime to die", &[], DYING);
    session.transcript.hide_system_chat = false;
    commands::run(session, SECOND_ARENA);
    commands_settled(session, EXPOSED, SETTLE);
    commands_settled(session, BURNER, SETTLE);
    session.step("respawns after the magma cube's blow", &[play::client_command(PERFORM_RESPAWN)], SETTLE);
    commands::run(session, RECOVER);
    session.transcript.hide_system_chat = true;
    commands_settled(session, TOUCHERS_GONE, SETTLE);
    session.step("waits for the magma cube to die", &[], DYING);
    session.transcript.hide_system_chat = false;
    commands::run(session, THIRD_ARENA);
    commands::run(session, RIDDEN);
    commands::run(session, KEPT_AWAY);
    commands_settled(session, EXPOSED, SETTLE);
    commands::run(session, UNTOUCHED);
    session.transcript.hide_system_chat = true;
    commands_settled(session, TOUCHERS_GONE, SETTLE);
    session.transcript.hide_system_chat = false;
    commands::run(session, RECOVER);
    session.step("waits for the far-reaching slime to die", &[], DYING);
    commands::run(session, ARENA_GONE);
}

fn forge(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    commands::run(session, FORGE);
    let summoned = synced_command(session, MOLTEN, SETTLE);
    commands::run(session, KINDLED);
    step_ticks_in_phase(session, summoned, SOAK_TICKS);
    commands::run(session, SOAKED);
    commands::run(session, QUENCH);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
    commands::run(session, FORGE_GONE);
}
