use std::collections::VecDeque;
use std::sync::LazyLock;

use calcite_data::game_rule_ids::MAX_BLOCK_MODIFICATIONS;
use calcite_data::{Block, BlockState};
use calcite_nbt::{Compound, Tag};

use super::super::arguments::{block_predicate, dimension};
use super::super::message::{CommandError, failure};
use super::super::{Ctx, Executor};
use super::region::{Region, offset, region_too_large};
use super::{BlockPredicate, FILTER, loaded_block_pos, unloaded};
use crate::game::Game;
use crate::game::text::Text;
use crate::world::block_entities::ComponentMap;
use crate::world::blocks::{Pos, UPDATE_ALL, UPDATE_CLIENTS, UPDATE_SKIP_ALL_SIDE_EFFECTS};

const BEGIN: &str = "begin";
const END: &str = "end";
const DESTINATION: &str = "destination";
const SOURCE_DIMENSION: &str = "sourceDimension";
const TARGET_DIMENSION: &str = "targetDimension";
const OVERLAP: &str = "commands.clone.overlap";
const TOO_BIG: &str = "commands.clone.toobig";
const FAILED: &str = "commands.clone.failed";
const SUCCESS: &str = "commands.clone.success";

const ALL: u8 = 0;
const NOT_AIR: u8 = 1;
const MATCHING: u8 = 2;
const NORMAL: u8 = 0;
const FORCE: u8 = 1;
const MOVE: u8 = 2;

static BARRIER: LazyLock<BlockState> = LazyLock::new(|| {
    Block::from_name("minecraft:barrier")
        .expect("barrier is a vanilla block")
        .default_state()
});

type List = Vec<(String, Executor)>;

pub fn executors() -> List {
    let mut list = Vec::new();
    with_strict::<false, false>(&mut list, "clone begin end destination");
    with_strict::<false, true>(&mut list, "clone begin end to targetDimension destination");
    with_strict::<true, false>(&mut list, "clone from sourceDimension begin end destination");
    with_strict::<true, true>(&mut list, "clone from sourceDimension begin end to targetDimension destination");
    list
}

fn with_strict<const SOURCE: bool, const TARGET: bool>(list: &mut List, path: &str) {
    with_filters::<SOURCE, TARGET, false>(list, path);
    with_filters::<SOURCE, TARGET, true>(list, &format!("{path} strict"));
}

fn with_filters<const SOURCE: bool, const TARGET: bool, const STRICT: bool>(list: &mut List, path: &str) {
    list.push((path.to_owned(), clone::<SOURCE, TARGET, STRICT, ALL, NORMAL>));
    with_modes::<SOURCE, TARGET, STRICT, ALL>(list, &format!("{path} replace"));
    with_modes::<SOURCE, TARGET, STRICT, NOT_AIR>(list, &format!("{path} masked"));
    with_modes::<SOURCE, TARGET, STRICT, MATCHING>(list, &format!("{path} filtered filter"));
}

fn with_modes<const SOURCE: bool, const TARGET: bool, const STRICT: bool, const FILTERED: u8>(list: &mut List, path: &str) {
    list.push((path.to_owned(), clone::<SOURCE, TARGET, STRICT, FILTERED, NORMAL>));
    list.push((format!("{path} force"), clone::<SOURCE, TARGET, STRICT, FILTERED, FORCE>));
    list.push((format!("{path} move"), clone::<SOURCE, TARGET, STRICT, FILTERED, MOVE>));
    list.push((format!("{path} normal"), clone::<SOURCE, TARGET, STRICT, FILTERED, NORMAL>));
}

struct Cloned {
    pos: Pos,
    state: BlockState,
    entity: Option<(Compound, ComponentMap)>,
    previous: BlockState,
}

struct Request<'c> {
    from_level: usize,
    to_level: usize,
    begin: Pos,
    end: Pos,
    destination: Pos,
    filter: Option<&'c BlockPredicate>,
    filtered: u8,
    mode: u8,
    strict: bool,
}

fn clone<const SOURCE: bool, const TARGET: bool, const STRICT: bool, const FILTERED: u8, const MODE: u8>(
    game: &mut Game,
    context: &Ctx,
) -> Result<i32, CommandError> {
    let source_level = |game: &Game| match SOURCE {
        true => dimension(&game.shared.world, context, SOURCE_DIMENSION),
        false => Ok(context.source.level),
    };
    let from_level = source_level(game)?;
    let begin = loaded_block_pos(game, context, from_level, BEGIN)?;
    let end = loaded_block_pos(game, context, source_level(game)?, END)?;
    let to_level = match TARGET {
        true => dimension(&game.shared.world, context, TARGET_DIMENSION)?,
        false => context.source.level,
    };
    let destination = loaded_block_pos(game, context, to_level, DESTINATION)?;
    let request = Request {
        from_level,
        to_level,
        begin,
        end,
        destination,
        filter: (FILTERED == MATCHING).then(|| block_predicate(context, FILTER)),
        filtered: FILTERED,
        mode: MODE,
        strict: STRICT,
    };
    let cloned = clone_blocks(game, &request);
    game.send_level_events(from_level);
    game.send_level_events(to_level);
    let count = cloned?;
    if count == 0 {
        return Err(failure(FAILED, Vec::new()));
    }
    let message = Text::translatable(SUCCESS, vec![Tag::Int(count)]);
    game.send_success(&context.source, || message.into_tag(), true);
    Ok(count)
}

fn clone_blocks(game: &mut Game, request: &Request) -> Result<i32, CommandError> {
    let from = Region::from_corners(request.begin, request.end);
    let destination_end = offset(request.destination, from.length());
    let to = Region::from_corners(request.destination, destination_end);
    if request.mode == NORMAL && request.from_level == request.to_level && to.intersects(&from) {
        return Err(failure(OVERLAP, Vec::new()));
    }
    let limit = game.shared.world.rules.int(MAX_BLOCK_MODIFICATIONS);
    let area = from.area();
    if area > i64::from(limit) {
        return Err(region_too_large(TOO_BIG, limit, area));
    }
    let levels = &mut game.shared.world.levels;
    if !levels[request.from_level].has_chunks_at(request.begin, request.end)
        || !levels[request.to_level].has_chunks_at(request.destination, destination_end)
    {
        return Err(unloaded());
    }
    let shift: Pos = [0, 1, 2].map(|axis| to.min[axis].wrapping_sub(from.min[axis]));
    let mut solid = Vec::new();
    let mut with_entities = Vec::new();
    let mut other = Vec::new();
    let mut cleared = VecDeque::new();
    for pos in from.positions() {
        let source = &levels[request.from_level];
        let state = source.block(pos);
        let selected = match (request.filtered, request.filter) {
            (MATCHING, Some(filter)) => filter.test(source, pos),
            (NOT_AIR, _) => !state.is_air(),
            _ => true,
        };
        if !selected {
            continue;
        }
        let pos_to = offset(pos, shift);
        let previous = levels[request.to_level].block(pos_to);
        if let Some(entity) = source.block_entity(pos) {
            let saved = (entity.save_custom_only(), entity.components.clone());
            with_entities.push(Cloned {
                pos: pos_to,
                state,
                entity: Some(saved),
                previous,
            });
            cleared.push_back(pos);
        } else if !state.is_solid_render() && !state.is_collision_shape_full_block() {
            other.push(Cloned {
                pos: pos_to,
                state,
                entity: None,
                previous,
            });
            cleared.push_front(pos);
        } else {
            solid.push(Cloned {
                pos: pos_to,
                state,
                entity: None,
                previous,
            });
            cleared.push_back(pos);
        }
    }
    let flags = UPDATE_CLIENTS | if request.strict { UPDATE_SKIP_ALL_SIDE_EFFECTS } else { 0 };
    if request.mode == MOVE {
        let source = &mut levels[request.from_level];
        for &pos in &cleared {
            source.set_block(pos, *BARRIER, flags | UPDATE_SKIP_ALL_SIDE_EFFECTS);
        }
        let clearing = if request.strict { flags } else { UPDATE_ALL };
        for &pos in &cleared {
            source.set_block(pos, BlockState::AIR, clearing);
        }
    }
    let entities = solid.len()..solid.len() + with_entities.len();
    let mut all = solid;
    all.append(&mut with_entities);
    all.append(&mut other);
    let target = &mut levels[request.to_level];
    for cloned in all.iter().rev() {
        target.set_block(cloned.pos, *BARRIER, flags | UPDATE_SKIP_ALL_SIDE_EFFECTS);
    }
    let count = all
        .iter()
        .filter(|cloned| target.set_block(cloned.pos, cloned.state, flags))
        .count() as i32;
    for cloned in &all[entities] {
        if let Some((tag, components)) = &cloned.entity
            && let Some(entity) = target.block_entity_mut(cloned.pos)
        {
            entity.load_custom_only(tag);
            entity.components = components.clone();
            target.loaded_in_level(cloned.pos);
            target.block_entity_changed(cloned.pos);
        }
        target.set_block(cloned.pos, cloned.state, flags);
    }
    if !request.strict {
        for cloned in all.iter().rev() {
            target.update_neighbours_on_block_set(cloned.pos, cloned.previous);
        }
    }
    let ticks = levels[request.from_level].block_ticks_in(from.min, from.max);
    levels[request.to_level].schedule_copied_ticks(ticks, shift);
    Ok(count)
}
