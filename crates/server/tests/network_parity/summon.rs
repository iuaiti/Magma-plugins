use std::net::SocketAddr;
use std::time::Duration;

use calcite_nbt::{Accounter, Compound, Tag, read_any, write_any};
use calcite_protocol::play;

use super::commands::run;
use super::join::Session;
use super::normalize::hex;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

const UUID_TEXT_LENGTH: usize = 36;
const NAMING_ENTITIES: [&str; 18] = [
    "commands.tag.add.success.single",
    "commands.tag.remove.success.single",
    "commands.ride.mount.success",
    "commands.ride.dismount.success",
    "commands.spectate.success.started",
    "commands.team.join.success.single",
    "commands.summon.success",
    "commands.data.entity.query",
    "commands.data.entity.get",
    "commands.data.entity.modified",
    "commands.teleport.success.location.single",
    "commands.damage.success",
    "commands.kill.success.single",
    "commands.effect.give.success.single",
    "commands.effect.clear.everything.success.single",
    "commands.effect.clear.specific.success.single",
    "commands.effect.give.failed.single",
    "commands.effect.clear.specific.failed.single",
];
const MASKED: &str = "masked";
const SETTLE: Duration = Duration::from_millis(1500);
const STAGGER: Duration = Duration::from_millis(500);

const MERGING: [&str; 2] = [
    r#"summon item ~3 ~ ~ {Item:{id:"minecraft:stone",count:3},Age:5940s}"#,
    r#"summon item ~3 ~ ~ {Item:{id:"minecraft:stone",count:2},Age:5960s,NoGravity:1b}"#,
];
const SETTLED: &[&str] = &[
    r#"summon item ~-3 ~ ~ {Item:{id:"minecraft:dirt"},Age:5990s}"#,
    r#"summon item ~ ~0.5 ~3 {Item:{id:"minecraft:diamond"},Age:5940s,Glowing:1b,CustomName:"Gem",Motion:[0.0,0.2,0.3]}"#,
    r#"summon minecraft:item ~-3 ~4 ~-3 {Item:{id:"minecraft:apple",count:5},NoGravity:1b,Silent:1b,Rotation:[90f,10f],UUID:[I;1,2,3,4]}"#,
    r#"summon item ~ ~ ~ {Item:{id:"minecraft:emerald",count:2}}"#,
    r#"summon experience_orb ~2 ~1 ~ {Value:7,Count:2}"#,
];
const PICKUP_SCORE: &[&str] = &["scoreboard objectives add gems minecraft.picked_up:minecraft.emerald", "scoreboard objectives setdisplay sidebar gems"];
const LIGHTNING_SETTLE: Duration = Duration::from_millis(3000);
const LIGHTNING: &[&str] = &[
    "setblock ~ ~20 ~5 minecraft:waxed_lightning_rod",
    "summon minecraft:lightning_bolt ~ ~21 ~5",
    "summon minecraft:lightning_bolt ~ ~40 ~",
];
const ANSWERED: &[&str] = &[
    r#"summon item ~-3 ~ ~-3 {Item:{id:"minecraft:apple"},UUID:[I;1,2,3,4]}"#,
    "summon item",
    "summon item ~ ~ ~ {Item:{id:\"minecraft:stone\",count:0}}",
    "summon player",
    "summon nothing",
    "summon item ~ 30000000 ~",
    "summon item ~30000000 ~ ~",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "summon", &[(OPERATOR, summon)])
}

fn summon(session: &mut Session) {
    session.mark("two stacks merge");
    for command in MERGING {
        session.send_now(&[play::chat_command(command)]);
        session.rest(STAGGER);
    }
    session.listen("two stacks merge", SETTLE);
    run(session, PICKUP_SCORE);
    for command in SETTLED {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    }
    for command in LIGHTNING {
        session.step(&format!("/{command}"), &[play::chat_command(command)], LIGHTNING_SETTLE);
    }
    run(session, ANSWERED);
}

pub fn masked_entity_title(title: &[u8]) -> Option<String> {
    let mut tag = read_any(title, &mut Accounter::unlimited()).ok()??;
    let Tag::Compound(name) = &mut tag else {
        return None;
    };
    let Some(Tag::Compound(hover)) = name.get_mut("hover_event") else {
        return None;
    };
    hover.insert("uuid".to_owned(), Tag::String(MASKED.to_owned()));
    name.insert("insertion".to_owned(), Tag::String(MASKED.to_owned()));
    let mut encoded = Vec::new();
    write_any(Some(&tag), &mut encoded);
    Some(hex(&encoded))
}

pub fn masked_summon(chat: &[u8]) -> Option<String> {
    let mut tag = read_any(chat, &mut Accounter::unlimited()).ok()??;
    let Tag::Compound(message) = &mut tag else {
        return None;
    };
    let masked = mask_naming(message)
        || match message.get_mut("extra") {
            Some(Tag::List(parts)) => parts.iter_mut().any(|part| match part {
                Tag::Compound(part) => mask_naming(part),
                _ => false,
            }),
            _ => false,
        };
    if !masked {
        return None;
    }
    let mut encoded = Vec::new();
    write_any(Some(&tag), &mut encoded);
    Some(format!("system_chat summon uuid masked {}", hex(&encoded)))
}

fn mask_naming(message: &mut Compound) -> bool {
    if !matches!(message.get("translate"), Some(Tag::String(key)) if NAMING_ENTITIES.contains(&key.as_str())) {
        return false;
    }
    let Some(Tag::List(args)) = message.get_mut("with") else {
        return false;
    };
    for arg in args.iter_mut() {
        let Tag::Compound(name) = arg else {
            continue;
        };
        name.insert("insertion".to_owned(), Tag::String(MASKED.to_owned()));
        if let Some(Tag::Compound(hover)) = name.get_mut("hover_event") {
            hover.insert("uuid".to_owned(), Tag::String(MASKED.to_owned()));
            if matches!(hover.get("value"), Some(Tag::String(value)) if value.len() == UUID_TEXT_LENGTH) {
                hover.insert("value".to_owned(), Tag::String(MASKED.to_owned()));
            }
        }
    }
    true
}
