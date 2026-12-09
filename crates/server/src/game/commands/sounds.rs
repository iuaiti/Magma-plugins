use calcite_brigadier::Suggestions;
use calcite_data::registry;
use calcite_nbt::Tag;
use calcite_protocol::play::{self, Sound};
use calcite_random::RandomSource;

use super::super::sounds::{SOUND_EVENTS, range};
use super::super::text::Text;
use super::super::{Game, send};
use super::arguments::{entity, float, identifier, position};
use super::message::{CommandError, Message, failure};
use super::suggestions::{Builder, Suggester, suggest_resources};
use super::{Commands, Ctx, Executor};

const SOURCES: [&str; 11] = [
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient", "voice", "ui",
];
const MASTER: i32 = 0;
const ANY_SOURCE: &str = "*";
const SOURCE_NODE: usize = 2;
const SOUND: &str = "sound";
const TARGETS: &str = "targets";
const POS: &str = "pos";
const VOLUME: &str = "volume";
const PITCH: &str = "pitch";
const MIN_VOLUME: &str = "minVolume";
const PLAY_ARGUMENTS: [&str; 5] = [TARGETS, POS, VOLUME, PITCH, MIN_VOLUME];
const DEFAULT_VOLUME: f32 = 1.0;
const DEFAULT_PITCH: f32 = 1.0;
const DEFAULT_MIN_VOLUME: f32 = 0.0;
const NEARBY_DISTANCE: f64 = 2.0;

pub fn executors() -> Vec<(String, Executor)> {
    let mut list: Vec<(String, Executor)> = vec![
        ("playsound sound".to_owned(), play_sound),
        ("stopsound targets".to_owned(), stop_sound),
        (format!("stopsound targets {ANY_SOURCE} sound"), stop_sound),
    ];
    for source in SOURCES {
        let mut path = format!("playsound sound {source}");
        list.push((path.clone(), play_sound));
        for argument in PLAY_ARGUMENTS {
            path = format!("{path} {argument}");
            list.push((path.clone(), play_sound));
        }
        list.push((format!("stopsound targets {source}"), stop_sound));
        list.push((format!("stopsound targets {source} sound"), stop_sound));
    }
    list
}

pub fn suggesters() -> Vec<(String, Suggester)> {
    let mut list: Vec<(String, Suggester)> = vec![
        ("playsound sound".to_owned(), suggest_sounds),
        (format!("stopsound targets {ANY_SOURCE} sound"), suggest_sounds),
    ];
    for source in SOURCES {
        list.push((format!("stopsound targets {source} sound"), suggest_sounds));
    }
    list
}

fn suggest_sounds(_: &Game, _: &Ctx, mut builder: Builder) -> Suggestions<Message> {
    let sounds = registry(SOUND_EVENTS).map_or(&[][..], |sounds| sounds.entries);
    suggest_resources(sounds.iter().copied(), &mut builder, "");
    builder.build()
}

fn source_of(commands: &Commands, context: &Ctx) -> Option<i32> {
    let literal = commands.tree.node(context.nodes.get(SOURCE_NODE)?.node).name();
    SOURCES.iter().position(|source| *source == literal).map(|index| index as i32)
}

fn float_or(context: &Ctx, name: &str, default: f32) -> f32 {
    context.argument(name).map_or(default, |_| float(context, name))
}

fn play_sound(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let targets = match context.argument(TARGETS) {
        Some(_) => game.get_players(entity(context, TARGETS), &context.source)?,
        None => game.source_player(&context.source).into_iter().collect(),
    };
    let name = identifier(context, SOUND);
    let source = source_of(&game.shared.commands, context).unwrap_or(MASTER);
    let origin = match context.argument(POS) {
        Some(_) => position(context, POS).position(&context.source),
        None => context.source.position,
    };
    let volume = float_or(context, VOLUME, DEFAULT_VOLUME);
    let pitch = float_or(context, PITCH, DEFAULT_PITCH);
    let min_volume = float_or(context, MIN_VOLUME, DEFAULT_MIN_VOLUME);
    let reach = range(volume);
    let max_distance_squared = f64::from(reach * reach);
    let level = context.source.level;
    let seed = game.shared.world.levels[level].random.next_long();
    let mut heard = Vec::new();
    for target in targets {
        let Some(player) = game.player(target).filter(|player| player.level_index() == level) else {
            continue;
        };
        let at = player.position();
        let delta = [origin[0] - at[0], origin[1] - at[1], origin[2] - at[2]];
        let distance_squared = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
        let (place, loudness) = if distance_squared > max_distance_squared {
            if min_volume <= 0.0 {
                continue;
            }
            let distance = distance_squared.sqrt();
            let nearby = [0, 1, 2].map(|axis| at[axis] + delta[axis] / distance * NEARBY_DISTANCE);
            (nearby, min_volume)
        } else {
            (origin, volume)
        };
        let sound = Sound {
            source,
            position: place,
            volume: loudness,
            pitch,
            seed,
        };
        let packet = play::direct_sound(name, None, &sound).expect("a command argument fits in a protocol string");
        send(&game.peers[&target].commands, packet);
        heard.push(target);
    }
    if heard.is_empty() {
        return Err(failure("commands.playsound.failed", Vec::new()));
    }
    Ok(game.send_tracked(
        &context.source,
        &heard,
        |player| Text::translatable("commands.playsound.success.single", vec![literal(name), player]).into_tag(),
        |count| Text::translatable("commands.playsound.success.multiple", vec![literal(name), Tag::Int(count)]).into_tag(),
    ))
}

fn stop_sound(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let targets = game.get_players(entity(context, TARGETS), &context.source)?;
    let source = source_of(&game.shared.commands, context);
    let sound = context.argument(SOUND).map(|_| identifier(context, SOUND));
    let packet = play::stop_sound(sound, source).expect("a command argument fits in a protocol string");
    for target in &targets {
        send(&game.peers[target].commands, packet.clone());
    }
    let source_name = |index: i32| Tag::String(SOURCES[index as usize].to_owned());
    let (key, arguments) = match (source, sound) {
        (Some(source), Some(sound)) => ("commands.stopsound.success.source.sound", vec![literal(sound), source_name(source)]),
        (Some(source), None) => ("commands.stopsound.success.source.any", vec![source_name(source)]),
        (None, Some(sound)) => ("commands.stopsound.success.sourceless.sound", vec![literal(sound)]),
        (None, None) => ("commands.stopsound.success.sourceless.any", Vec::new()),
    };
    game.send_success(&context.source, || Text::translatable(key, arguments).into_tag(), true);
    Ok(targets.len() as i32)
}

fn literal(id: &str) -> Tag {
    Text::literal(id).into_tag()
}
