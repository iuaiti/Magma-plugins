use calcite_data::game_rule_ids::MAX_BLOCK_MODIFICATIONS;
use calcite_nbt::Tag;
use calcite_protocol::play;
use calcite_world::biome_registry;

use super::super::text::Text;
use super::super::{Game, send};
use super::arguments::{ResourceOrTag, identifier, resource_or_tag};
use super::blocks::{loaded_block_pos, unloaded};
use super::message::{CommandError, failure};
use super::{Ctx, Executor};
use crate::messages::ConnectionId;

const FROM: &str = "from";
const TO: &str = "to";
const BIOME: &str = "biome";
const FILTER: &str = "filter";
const BIOMES: &str = "minecraft:worldgen/biome";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("fillbiome from to biome", |game, context| fill(game, context, None)),
    ("fillbiome from to biome replace filter", |game, context| {
        let filter = resource_or_tag(context, FILTER).clone();
        fill(game, context, Some(filter))
    }),
];

fn fill(game: &mut Game, context: &Ctx, filter: Option<ResourceOrTag>) -> Result<i32, CommandError> {
    let level = context.source.level;
    let from = loaded_block_pos(game, context, level, FROM)?;
    let to = loaded_block_pos(game, context, level, TO)?;
    let entries = biome_registry();
    let key = identifier(context, BIOME);
    let biome = entries
        .iter()
        .position(|entry| *entry == key)
        .unwrap_or_else(|| panic!("{key} is a parsed biome")) as u32;
    let min: [i32; 3] = std::array::from_fn(|axis| from[axis].min(to[axis]));
    let max: [i32; 3] = std::array::from_fn(|axis| from[axis].max(to[axis]));
    let volume: i64 = (0..3).map(|axis| i64::from(max[axis] - min[axis] + 1)).product();
    let limit = game.shared.world.rules.int(MAX_BLOCK_MODIFICATIONS);
    if volume > i64::from(limit) {
        return Err(failure("commands.fillbiome.toobig", vec![Tag::Int(limit), Tag::Long(volume)]));
    }
    let world = &mut game.shared.world;
    let mut chunks = Vec::new();
    for chunk_z in (min[2] >> 4)..=(max[2] >> 4) {
        for chunk_x in (min[0] >> 4)..=(max[0] >> 4) {
            if !world.levels[level].has_chunk(chunk_x, chunk_z) {
                return Err(unloaded());
            }
            chunks.push((chunk_x, chunk_z));
        }
    }
    let inside = |[x, y, z]: [i32; 3]| (0..3).all(|axis| (min[axis]..=max[axis]).contains(&[x, y, z][axis]));
    let mut changed = 0;
    let mut resent = Vec::new();
    for &chunk in &chunks {
        let before = changed;
        world.levels[level].fill_biomes(chunk, |block, current| {
            if inside(block) && filter.as_ref().is_none_or(|filter| filter.contains(BIOMES, entries, current)) {
                if current != biome {
                    changed += 1;
                }
                biome
            } else {
                current
            }
        });
        if changed != before {
            world.levels[level].mark_unsaved(chunk);
            resent.push(chunk);
        }
    }
    if changed == 0 {
        return Err(failure("commands.fillbiome.no_changes", Vec::new()));
    }
    resend_biomes(game, level, &resent);
    let mut arguments = vec![Tag::Int(changed)];
    arguments.extend(min.into_iter().chain(max).map(Tag::Int));
    game.send_success(
        &context.source,
        || Text::translatable("commands.fillbiome.success.count", arguments).into_tag(),
        true,
    );
    Ok(changed)
}

fn resend_biomes(game: &Game, level: usize, chunks: &[(i32, i32)]) {
    let world = &game.shared.world;
    let viewers: Vec<ConnectionId> = game
        .in_game()
        .filter(|(_, player)| player.level_index() == level)
        .map(|(id, _)| id)
        .collect();
    for id in viewers {
        let Some(player) = game.player(id) else {
            continue;
        };
        let seen: Vec<((i32, i32), Vec<u8>)> = chunks
            .iter()
            .filter(|&&chunk| player.tracks_chunk(chunk))
            .filter_map(|&chunk| Some((chunk, world.levels[level].biome_data(chunk)?)))
            .collect();
        if seen.is_empty() {
            continue;
        }
        if let Some(peer) = game.peers.get(&id) {
            send(&peer.commands, play::chunks_biomes(&seen));
        }
    }
}
