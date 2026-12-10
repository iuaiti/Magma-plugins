use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::registry;
use calcite_protocol::{Reader, play};

use super::commands::{run, step_ticks_in_phase, synced_command};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;
use super::sight::punch;

const PHASE_TIMED_SOUNDS: [&str; 2] = ["minecraft:block.conduit.ambient", "minecraft:block.conduit.ambient.short"];
const SETTLE: Duration = Duration::from_millis(1500);
const DYING: Duration = Duration::from_millis(3500);
const AFFECTED_STEP: u64 = 60;
const AFFECTED_SETUP: usize = 2;
const AFFECTED_PIGS: usize = 2;
const SOUND_EVENTS: &str = "minecraft:sound_event";
const ENTITY_TYPES: &str = "minecraft:entity_type";
const PIG: &str = "minecraft:pig";
const AMBIENT: &str = ".ambient";
const AMBIENT_LAND: &str = ".ambient_land";
const AMBIENT_WATER: &str = ".ambient_water";
const RANDOM_MOB_SOUNDS: [&str; 1] = ["minecraft:item.wolf_armor.damage"];
const WOLF_AMBIENTS: [&str; 3] = [".pant", ".whine", ".growl"];
const PARTICLE_TYPES: &str = "minecraft:particle_type";
const SCATTERED_PARTICLES: [&str; 5] = ["minecraft:happy_villager", "minecraft:pause_mob_growth", "minecraft:reset_mob_growth", "minecraft:splash", "minecraft:bubble"];
const MOB_VOICES: [&str; 27] = [AMBIENT, AMBIENT_LAND, AMBIENT_WATER, ".hurt_water", ".death_water", ".yes", ".no", ".trade", ".hurt", ".hurt_closed", ".hurt_land", ".death", ".death_land", ".eat", ".egg", ".pant", ".whine", ".growl", ".flop", ".angry", ".blow_up", ".blow_out", ".squirt", ".dash", ".dash_land", ".dash_ready", ".dash_ready_land"];
const CUBE_MOBS: [&str; 4] = ["entity.slime", "entity.magma_cube", "entity.sulfur_cube", "entity.small_sulfur_cube"];
const CUBE_VOICES: [&str; 9] = [".hurt", ".hurt_small", ".death", ".death_small", ".squish", ".squish_small", ".jump", ".jump_small", ".attack"];
const CREAKING: &str = "entity.creaking";
const CREAKING_VOICES: [&str; 8] = [".activate", ".deactivate", ".freeze", ".unfreeze", ".spawn", ".sway", ".twitch", ".attack"];
const VOICED_MOBS: [&str; 72] = [
    "entity.warden",
    "entity.breeze",
    "entity.camel",
    "entity.camel_husk",
    "entity.hostile",
    "entity.phantom",
    "entity.zombie_villager",
    "entity.allay",
    "entity.sniffer",
    "entity.squid",
    "entity.glow_squid",
    "entity.axolotl",
    "entity.cod",
    "entity.salmon",
    "entity.tropical_fish",
    "entity.puffer_fish",
    "entity.villager",
    "entity.armadillo",
    "entity.goat",
    "entity.goat.screaming",
    "entity.frog",
    "entity.pig",
    "entity.pig_mini",
    "entity.pig_big",
    "entity.baby_pig",
    "entity.cow",
    "entity.cow_moody",
    "entity.sheep",
    "entity.chicken",
    "entity.chicken_picky",
    "entity.baby_chicken",
    "entity.rabbit",
    "entity.zombie",
    "entity.husk",
    "entity.drowned",
    "entity.wolf",
    "entity.horse",
    "entity.baby_horse",
    "entity.donkey",
    "entity.guardian",
    "entity.elder_guardian",
    "entity.bat",
    "entity.iron_golem",
    "entity.snow_golem",
    "entity.witch",
    "entity.pillager",
    "entity.vindicator",
    "entity.evoker",
    "entity.illusioner",
    "entity.vex",
    "entity.ravager",
    "entity.strider",
    "entity.blaze",
    "entity.ghast",
    "entity.zombified_piglin",
    "entity.hoglin",
    "entity.zoglin",
    "entity.shulker",
    "entity.piglin",
    "entity.piglin_brute",
    "entity.wither",
    "entity.sulfur_cube",
    "entity.small_sulfur_cube",
    "entity.copper_golem",
    "entity.copper_golem_weathered",
    "entity.copper_golem_oxidized",
    "entity.happy_ghast",
    "entity.ghastling",
    "entity.nautilus",
    "entity.baby_nautilus",
    "entity.zombie_nautilus",
    CREAKING,
];

const PIGS: &[&str] = &[
    "summon pig ~2 ~ ~ {NoAI:1b,Silent:1b}",
    r#"summon pig ~-2 ~ ~2 {NoAI:1b,Silent:1b,Age:-24000,CustomName:"Babe",variant:"minecraft:cold",sound_variant:"minecraft:big",Health:5f,PersistenceRequired:1b,LeftHanded:1b,InLove:0,ForcedAge:7}"#,
    "summon pig ~ ~3 ~-2 {NoAI:1b,Silent:1b,Motion:[0.0,0.4,0.0],Rotation:[45f,10f]}",
    r#"summon pig ~3 ~1 ~3 {NoAI:1b,Silent:1b,attributes:[{id:"minecraft:movement_speed",base:0.4d}],home_radius:5,home_pos:[I;1,2,3],AgeLocked:1b}"#,
];
const TEMPTED: &[&str] = &["give @s minecraft:carrot_on_a_stick", "summon pig ~6 ~ ~1 {Silent:1b}"];
const WALK: Duration = Duration::from_millis(4000);
const FROZEN: &[&str] = &["tick freeze"];
const BURNING: &[&str] = &[
    "summon pig ~2 ~ ~3 {NoAI:1b,Silent:1b,Fire:20s,Health:1f}",
    r#"summon pig ~-2 ~ ~3 {NoAI:1b,Fire:20s,Health:1f,sound_variant:"minecraft:mini"}"#,
    "summon pig ~ ~ ~4 {NoAI:1b,Fire:40s,Health:10f}",
    r#"summon pig ~3 ~ ~-2 {NoAI:1b,Silent:1b,Fire:20s,Health:1f,CustomName:"Babe"}"#,
    "summon pig ~-3 ~ ~-2 {NoAI:1b,Silent:1b,Fire:20s,Health:1f,Age:-24000}",
    r#"summon pig ~4 ~ ~1 {NoAI:1b,Silent:1b,Fire:20s,Health:1f,DeathLootTable:"minecraft:entities/cow"}"#,
    "summon pig ~-4 ~ ~1 {NoAI:1b,Silent:1b,Fire:20s,Health:1f,DeathLootTableSeed:5L}",
    "summon pig ~1 ~ ~-4 {NoAI:1b,Silent:1b,Fire:20s,Invulnerable:1b}",
    "summon pig ~-1 ~ ~-4 {NoAI:1b,Silent:1b,Fire:20s,Health:1f,AbsorptionAmount:4f}",
    "gamerule mob_drops false",
    "summon pig ~-1 ~ ~5 {NoAI:1b,Silent:1b,Fire:20s,Health:1f}",
    "gamerule mob_drops true",
];
const SCOREBOARD: &[&str] = &[
    "scoreboard objectives add dealt minecraft.custom:minecraft.damage_dealt",
    "scoreboard objectives add pigs minecraft.killed:minecraft.pig",
    "scoreboard objectives add kills totalKillCount",
    "scoreboard objectives setdisplay sidebar dealt",
    "scoreboard objectives setdisplay list pigs",
    "scoreboard objectives setdisplay below_name kills",
    "gamerule mob_drops false",
];
const TARGETS: &[&str] = &[
    r#"summon pig ~2 ~ ~ {NoAI:1b,Health:2f,CustomName:"Hamlet"}"#,
    "summon pig ~-1 ~ ~2 {NoAI:1b,Silent:1b,Invulnerable:1b}",
    r#"summon pig ~1 ~ ~-2 {NoAI:1b,Silent:1b,Health:1f,Age:-24000,attributes:[{id:"minecraft:knockback_resistance",base:0.5d}]}"#,
];

const FEEDING: &[&str] = &[
    "give @s minecraft:carrot 3",
    "summon pig ~5 ~ ~-1 {NoAI:1b}",
    "summon pig ~-5 ~ ~-1 {NoAI:1b,Age:-2000}",
    "summon pig ~3 ~ ~-5 {NoAI:1b,Age:-2000,AgeLocked:1b}",
];
const EQUIPPED: &[&str] = &[
    "gamerule mob_drops true",
    r#"summon pig ~-6 ~ ~6 {NoAI:1b,Silent:1b,equipment:{head:{id:"minecraft:diamond_helmet"},saddle:{id:"minecraft:saddle"},mainhand:{id:"minecraft:carrot",count:3}},drop_chances:{head:0.5f,feet:0f,legs:3f}}"#,
    r#"summon pig ~-8 ~ ~6 {NoAI:1b,Silent:1b,Fire:20s,Health:1f,equipment:{head:{id:"minecraft:iron_helmet",components:{"minecraft:damage":3}},chest:{id:"minecraft:golden_chestplate"},legs:{id:"minecraft:leather_leggings"},offhand:{id:"minecraft:stick"}},drop_chances:{head:2f,chest:0f,offhand:1f}}"#,
];
const LOOTING: &[&str] = &[
    "summon pig ~-6 ~ ~9 {NoAI:1b,CanPickUpLoot:1b}",
    r#"summon item ~-6 ~ ~9 {Item:{id:"minecraft:iron_helmet"}}"#,
    r#"summon item ~-6 ~ ~9 {Item:{id:"minecraft:diamond_helmet"}}"#,
    r#"summon item ~-6 ~ ~9 {Item:{id:"minecraft:saddle"}}"#,
    r#"summon item ~-6 ~ ~9 {Item:{id:"minecraft:golden_helmet"}}"#,
    "summon pig ~-9 ~ ~9 {NoAI:1b,Silent:1b,CanPickUpLoot:1b,Age:-24000}",
    r#"summon item ~-9 ~ ~9 {Item:{id:"minecraft:saddle"}}"#,
    r#"summon item ~-9 ~ ~9 {Item:{id:"minecraft:wheat",count:5}}"#,
    "gamerule mob_drops false",
    "kill @e[type=pig,distance=..4]",
    "gamerule mob_drops true",
    "kill @e[type=pig]",
];
const SADDLING: &[&str] = &[
    "clear",
    "give @s minecraft:saddle 2",
    "summon pig ~-6 ~ ~12 {NoAI:1b}",
    "summon pig ~-8 ~ ~12 {NoAI:1b,Age:-24000}",
];
const AFFECTED: &[&str] = &[
    "scoreboard objectives add resisted minecraft.custom:minecraft.damage_dealt_resisted",
    "scoreboard objectives setdisplay sidebar resisted",
    r#"summon pig ~7 ~ ~-7 {NoAI:1b,Silent:1b,Health:5f,Tags:["fx"]}"#,
    r#"summon pig ~13 ~ ~-7 {NoAI:1b,Silent:1b,Fire:60s,Tags:["fire"],active_effects:[{id:"minecraft:fire_resistance",duration:200,amplifier:0b,show_particles:1b,show_icon:1b,ambient:1b}]}"#,
    "effect give @e[tag=fx] minecraft:regeneration 2 1",
    "effect give @e[tag=fx] minecraft:glowing 1",
    "effect give @e[tag=fx] minecraft:invisibility 2 0 true",
    "effect give @e[tag=fx] minecraft:speed 2 2",
    "effect give @e[tag=fx] minecraft:speed 1 1",
    "effect give @e[tag=fx] minecraft:absorption 2 1",
    "effect give @e[tag=fx] minecraft:poison 2",
    "effect give @e[tag=fx] minecraft:resistance 30 1",
    "damage @e[tag=fx,limit=1] 2 minecraft:player_attack by @s",
    "effect clear @e[tag=fx] minecraft:resistance",
    "effect clear @e[tag=fx] minecraft:resistance",
    "effect give @e[tag=fx] minecraft:slowness infinite 3",
    "effect give @e[type=item] minecraft:speed",
    "effect clear @e[tag=fx]",
    "effect clear @e[tag=fx]",
    "effect give @e[tag=fx] minecraft:instant_damage",
    "effect give @e[tag=fx] minecraft:wither 3",
    "kill @e[tag=fire]",
];
const NAMING: &[&str] = &[r#"give @s minecraft:name_tag[custom_name="Wilbur"]"#, "give @s minecraft:name_tag"];
const COMMANDED: &[&str] = &[
    "damage @e[type=pig,name=Wilbur,limit=1] 2 minecraft:magic",
    "damage @e[type=pig,name=Wilbur,limit=1] 1 minecraft:magic",
    "kill @e[type=pig,name=Wilbur]",
    "kill @e[type=pig,name=Wilbur]",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "mobs", &[(OPERATOR, live)])
}

pub fn compare_gear(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "mobs-gear", &[(OPERATOR, geared)])
}

pub fn scattered_particles(packet: &[u8]) -> Option<String> {
    let mut reader = Reader::new(packet);
    reader.varint().ok()?;
    let particle = reader.varint().ok()?;
    let name = registry(PARTICLE_TYPES)?.name_of(usize::try_from(particle).ok()?)?;
    if !SCATTERED_PARTICLES.contains(&name) {
        return None;
    }
    reader.bytes(2 + 3 * 8).ok()?;
    Some(format!("level_particles {name} position masked {}", super::normalize::hex(reader.rest())))
}

pub fn ambient_mob_sound(packet: &[u8]) -> bool {
    voice_of(packet).is_some_and(|event| event.ends_with(AMBIENT) || event.ends_with(AMBIENT_LAND) || event.ends_with(AMBIENT_WATER) || WOLF_AMBIENTS.iter().any(|voice| event.ends_with(voice)))
}

pub fn mob_voice(event: &str) -> bool {
    RANDOM_MOB_SOUNDS.contains(&event)
        || CUBE_MOBS.iter().any(|mob| CUBE_VOICES.iter().any(|voice| event == format!("minecraft:{mob}{voice}")))
        || CREAKING_VOICES.iter().any(|voice| event == format!("minecraft:{CREAKING}{voice}"))
        || VOICED_MOBS
        .iter()
        .any(|mob| MOB_VOICES.iter().any(|voice| event == format!("minecraft:{mob}{voice}")))
}

pub fn phase_timed_sound(packet: &[u8]) -> bool {
    sound_name(packet).is_some_and(|event| PHASE_TIMED_SOUNDS.contains(&event))
}

fn sound_name(packet: &[u8]) -> Option<&'static str> {
    let mut reader = Reader::new(packet);
    reader.varint().ok()?;
    let holder = reader.varint().ok()?;
    registry(SOUND_EVENTS)?.name_of(usize::try_from(holder - 1).ok()?)
}

fn voice_of(packet: &[u8]) -> Option<&'static str> {
    let mut reader = Reader::new(packet);
    reader.varint().ok()?;
    let holder = reader.varint().ok()?;
    let event = registry(SOUND_EVENTS)?.name_of(usize::try_from(holder - 1).ok()?)?;
    mob_voice(event).then_some(event)
}

fn pig_type() -> i32 {
    registry(ENTITY_TYPES).and_then(|types| types.id_of(PIG)).expect("vanilla has pigs") as i32
}

fn commands(session: &mut Session, commands: &[&str], wait: Duration) {
    for command in commands {
        session.step(&format!("/{command}"), &[play::chat_command(command)], wait);
    }
}

fn live(session: &mut Session) {
    burn(session);
    attack(session);
    feed(session);
}

fn geared(session: &mut Session) {
    equip(session);
    affect(session);
    summon(session);
    commands(session, FROZEN, SETTLE);
}

fn affect(session: &mut Session) {
    let (setup, rest) = AFFECTED.split_at(AFFECTED_SETUP);
    let (pigs, timed) = rest.split_at(AFFECTED_PIGS);
    commands(session, setup, SETTLE);
    run(session, &["tick freeze"]);
    let summoned = synced_command(session, pigs[0], SETTLE);
    for pig in &pigs[1..] {
        synced_command(session, pig, SETTLE);
    }
    for command in timed {
        run(session, &[command]);
        step_ticks_in_phase(session, summoned, AFFECTED_STEP);
    }
    run(session, &["tick unfreeze"]);
}

fn equip(session: &mut Session) {
    commands(session, EQUIPPED, DYING);
    commands(session, LOOTING, DYING);
    let pig = pig_type();
    let mut targets = Vec::new();
    for command in SADDLING {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
        if command.starts_with("summon") {
            let spawned = session.transcript.spawned.iter().rev().find(|(_, kind)| *kind == pig);
            targets.extend(spawned.map(|(id, _)| *id));
        }
    }
    for (index, target) in targets.iter().enumerate() {
        session.step(&format!("saddles pig {index}"), &[use_on(*target)], SETTLE);
    }
    session.step("/clear", &[play::chat_command("clear")], SETTLE);
}

fn summon(session: &mut Session) {
    commands(session, PIGS, SETTLE);
    commands(session, TEMPTED, WALK);
}

fn burn(session: &mut Session) {
    commands(session, BURNING, DYING);
}

fn attack(session: &mut Session) {
    commands(session, SCOREBOARD, SETTLE);
    let pig = pig_type();
    let mut targets = Vec::new();
    for command in TARGETS {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
        let spawned = session.transcript.spawned.iter().rev().find(|(_, kind)| *kind == pig);
        targets.extend(spawned.map(|(id, _)| *id));
    }
    for (index, target) in targets.iter().enumerate() {
        for hit in 0..2 {
            session.step(&format!("punches pig {index} ({hit})"), &[play::attack(*target), punch()], DYING);
        }
    }
    session.step("attacks twice at once", &[play::attack(targets[1]), play::attack(targets[1]), punch()], SETTLE);
}

pub fn use_on(target: i32) -> Vec<u8> {
    play::interact(&play::InteractRequest {
        entity: target,
        hand: 0,
        location: [0.0, 0.5, 0.0],
        secondary: false,
    })
}

pub fn sneak_on(target: i32) -> Vec<u8> {
    play::interact(&play::InteractRequest { entity: target, hand: 0, location: [0.0, 0.5, 0.0], secondary: true })
}

fn feed(session: &mut Session) {
    let pig = pig_type();
    let mut targets = Vec::new();
    for command in FEEDING {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
        if command.starts_with("summon") {
            let spawned = session.transcript.spawned.iter().rev().find(|(_, kind)| *kind == pig);
            targets.extend(spawned.map(|(id, _)| *id));
        }
    }
    for (index, target) in targets.iter().enumerate() {
        session.step(&format!("feeds pig {index}"), &[use_on(*target)], SETTLE);
    }
    session.step("feeds the pig in love again", &[use_on(targets[0])], SETTLE);
    for command in NAMING.iter().rev() {
        session.step("/clear", &[play::chat_command("clear")], SETTLE);
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
        session.step("names a pig", &[use_on(targets[1])], SETTLE);
    }
    commands(session, COMMANDED, DYING);
}
