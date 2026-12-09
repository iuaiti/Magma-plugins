use calcite_items::{ItemStack, Patch};
use calcite_nbt::Tag;

use super::super::super::play::SlotWrite;
use super::super::super::{Game, Listener};
use super::super::arguments::{entity, integer, position};
use super::super::blocks::loaded_block_pos;
use super::super::give::broadcast_inventory;
use super::super::message::{CommandError, failure, runtime_exception};
use super::super::{Ctx, Target};
use crate::game::entities::SlotWritten;
use super::Used;
use crate::world::blocks::Pos;
use crate::world::containers::PastEnd;

const ARRAY_INDEX_OUT_OF_BOUNDS: &str = "java.lang.ArrayIndexOutOfBoundsException";
const ENTITIES: &str = "entities";
const PLAYERS: &str = "players";
const SLOT: &str = "slot";
const COUNT: &str = "count";
const TARGET_POS: &str = "targetPos";
const VERB_NODE: usize = 1;
const KIND_NODE: usize = 2;

pub fn deliver(game: &mut Game, context: &Ctx, drops: Vec<ItemStack>) -> Result<Used, CommandError> {
    let mut used = Used::default();
    let verb = context.nodes.get(VERB_NODE).map(|node| game.shared.commands.tree.node(node.node).name());
    let kind = context.nodes.get(KIND_NODE).map(|node| game.shared.commands.tree.node(node.node).name());
    match (verb, kind) {
        (Some("replace"), Some("entity")) => replace_entity(game, context, &drops, &mut used)?,
        (Some("replace"), _) => replace_block(game, context, &drops, &mut used)?,
        (Some("insert"), _) => insert(game, context, &drops, &mut used)?,
        (Some("give"), _) => give(game, context, &drops, &mut used)?,
        _ => spawn(game, context, &drops, &mut used),
    }
    game.send_level_events(context.source.level);
    Ok(used)
}

fn slot_count(context: &Ctx, drops: &[ItemStack]) -> i32 {
    context.argument(COUNT).map_or(drops.len() as i32, |_| integer(context, COUNT))
}

fn give(game: &mut Game, context: &Ctx, drops: &[ItemStack], used: &mut Used) -> Result<(), CommandError> {
    let players = game.get_players(entity(context, PLAYERS), &context.source)?;
    for drop in drops {
        for &player in &players {
            let mut copy = drop.clone();
            if game.player_mut(player).is_some_and(|player| player.add_item(&mut copy)) {
                used.track(drop);
            }
        }
    }
    Ok(())
}

fn replace_entity(game: &mut Game, context: &Ctx, drops: &[ItemStack], used: &mut Used) -> Result<(), CommandError> {
    let targets = game.get_entities(entity(context, ENTITIES), &context.source)?;
    let start = integer(context, SLOT);
    let count = slot_count(context, drops);
    for target in targets {
        for index in 0..count {
            let item = drops.get(index as usize).cloned().unwrap_or_else(empty);
            if set_slot(game, target, start + index, item.clone()) {
                used.track(&item);
            }
        }
        if let Target::Player(id) = target {
            broadcast_inventory(game, id);
        }
    }
    Ok(())
}

fn set_slot(game: &mut Game, target: Target, slot: i32, item: ItemStack) -> bool {
    let id = match target {
        Target::Player(id) => id,
        Target::Entity(level, id) => return matches!(game.set_entity_slot(level, id, slot, item), SlotWritten::Written(_)),
    };
    let shared = &game.shared;
    let Some(peer) = game.peers.get_mut(&id) else {
        return false;
    };
    let Listener::Play(player) = &mut peer.listener else {
        return false;
    };
    if player.slot_item(slot).is_none() {
        return false;
    }
    let SlotWrite::Written(sound) = player.set_slot_item(slot, (!item.is_empty()).then_some(item), &peer.commands, shared) else {
        return false;
    };
    if let Some(sound) = sound {
        game.send_sound(&sound, None);
    }
    true
}

fn empty() -> ItemStack {
    ItemStack::new(0, 0, Patch::default())
}

fn container_at(game: &Game, context: &Ctx) -> Result<(Pos, usize), CommandError> {
    let level = context.source.level;
    let pos = loaded_block_pos(game, context, level, TARGET_POS)?;
    match game.shared.world.levels[level].command_container_items(pos) {
        Some(items) => Ok((pos, items.len())),
        None => Err(failure("commands.item.target.not_a_container", pos.map(Tag::Int).to_vec())),
    }
}

fn replace_block(game: &mut Game, context: &Ctx, drops: &[ItemStack], used: &mut Used) -> Result<(), CommandError> {
    let (pos, size) = container_at(game, context)?;
    let start = integer(context, SLOT);
    let count = slot_count(context, drops);
    if start < 0 || start as usize >= size {
        return Err(failure("commands.item.target.no_such_slot", vec![Tag::Int(start)]));
    }
    let level = &mut game.shared.world.levels[context.source.level];
    if count > 0 {
        level.unpack_loot(pos, None);
    }
    for index in 0..count {
        let slot = (start + index) as usize;
        let item = drops.get(index as usize).cloned().unwrap_or_else(empty);
        match level.command_place(pos, slot, item.clone()) {
            Ok(true) => used.track(&item),
            Ok(false) => {}
            Err(PastEnd { index, length }) => return Err(runtime_exception(ARRAY_INDEX_OUT_OF_BOUNDS, format!("Index {index} out of bounds for length {length}"))),
        }
    }
    Ok(())
}

fn insert(game: &mut Game, context: &Ctx, drops: &[ItemStack], used: &mut Used) -> Result<(), CommandError> {
    let (pos, _) = container_at(game, context)?;
    let level = &mut game.shared.world.levels[context.source.level];
    if !drops.is_empty() {
        level.unpack_loot(pos, None);
    }
    for drop in drops {
        if level.has_jukebox(pos) {
            if level.accepts_record(pos, drop) {
                level.set_record(pos, Some(drop.clone()));
                used.track(drop);
            }
            continue;
        }
        if !level.command_insert(pos, drop.clone()) {
            continue;
        }
        level.block_entity_changed(pos);
        used.track(drop);
    }
    Ok(())
}

fn spawn(game: &mut Game, context: &Ctx, drops: &[ItemStack], used: &mut Used) {
    let at = position(context, TARGET_POS).position(&context.source);
    for drop in drops {
        game.spawn_at_location(context.source.level, drop.clone(), at);
        used.track(drop);
    }
}
