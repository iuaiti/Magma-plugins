use calcite_data::registry;
use calcite_items::ItemStack;
use calcite_loot::empty_slot;
use calcite_loot::slot_writes::{Counters, Distribution, ItemProvider, Selector, SlotHost, modify_items, replace_slots};
use calcite_nbt::Tag;

use super::super::item_display::display_name;
use super::super::text::Text;
use super::super::Game;
use super::super::component::{Component, encode};
use super::arguments::{create_stack, entity, integer, item, loot_argument, slot_source};
use super::blocks::loaded_block_pos;
use super::give::broadcast_inventory;
use super::item_sources::{no_such_source_slot, source_slot_items};
use super::item_writes::{CommandSlots, Writable, modified, modifier_site};
use super::message::{CommandError, escaped, failure, string as string_tag};
use super::scoreboard::Tracker;
use super::Target;
use super::{Commands, Ctx, Executor};
use crate::world::blocks::Pos;

const ITEMS: &str = "minecraft:item";
const TARGET: &str = "target";
const SLOTS: &str = "slots";
const ITEM: &str = "item";
const COUNT: &str = "count";
const MODIFIER: &str = "modifier";
pub(super) const SOURCE: &str = "source";
const SOURCE_SLOTS: &str = "sourceSlots";
const VERB_NODE: usize = 1;
const FILL: &str = "fill";
const OVERRIDE: &str = "override";
const VERBS: [&str; 3] = ["replace", FILL, OVERRIDE];
const KINDS: [&str; 2] = ["entity", BLOCK];
const BLOCK: &str = "block";
const KIND_NODE: usize = 2;
const FROM: &str = "from";
const TARGET_NOT_A_CONTAINER: &str = "commands.item.target.not_a_container";
pub(super) const SOURCE_NOT_A_CONTAINER: &str = "commands.item.source.not_a_container";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    Replaced,
    Modified,
}

struct Feedback {
    block: &'static str,
    single: &'static str,
    multiple: &'static str,
}

const REPLACED: Feedback = Feedback {
    block: "commands.item.block.replace.success",
    single: "commands.item.entity.replace.success.single",
    multiple: "commands.item.entity.replace.success.multiple",
};
const MODIFIED: Feedback = Feedback {
    block: "commands.item.block.modify.success",
    single: "commands.item.entity.modify.success.single",
    multiple: "commands.item.entity.modify.success.multiple",
};

pub fn executors() -> Vec<(String, Executor)> {
    let mut list: Vec<(String, Executor)> = Vec::new();
    for kind in KINDS {
        for verb in VERBS {
            let slots = format!("item {verb} {kind} {TARGET} {SLOTS}");
            list.push((format!("{slots} with {ITEM}"), replace_with));
            list.push((format!("{slots} with {ITEM} {COUNT}"), replace_with_count));
            for source in KINDS {
                list.push((format!("{slots} from {source} {SOURCE} {SOURCE_SLOTS}"), replace_from));
                list.push((format!("{slots} from {source} {SOURCE} {SOURCE_SLOTS} {MODIFIER}"), replace_from));
            }
        }
        list.push((format!("item modify {kind} {TARGET} {SLOTS} {MODIFIER}"), modify));
    }
    list
}

fn distribution(commands: &Commands, context: &Ctx) -> Distribution {
    match commands.tree.node(context.nodes[VERB_NODE].node).name() {
        FILL => Distribution::Fill,
        OVERRIDE => Distribution::Override,
        _ => Distribution::Replace,
    }
}

fn node_name<'a>(commands: &'a Commands, context: &Ctx, index: usize) -> &'a str {
    commands.tree.node(context.nodes[index].node).name()
}

pub(super) fn container_pos(game: &Game, context: &Ctx, name: &str, error: &'static str) -> Result<Pos, CommandError> {
    let pos = loaded_block_pos(game, context, context.source.level, name)?;
    match game.shared.world.levels[context.source.level].command_container_items(pos) {
        Some(_) => Ok(pos),
        None => Err(failure(error, pos.map(Tag::Int).to_vec())),
    }
}

enum Access {
    Block(Pos),
    Entities(Vec<Writable>),
}

fn access_targets(game: &Game, context: &Ctx) -> Result<Access, CommandError> {
    if node_name(&game.shared.commands, context, KIND_NODE) == BLOCK {
        return Ok(Access::Block(loaded_block_pos(game, context, context.source.level, TARGET)?));
    }
    Ok(Access::Entities(game.get_entities(entity(context, TARGET), &context.source)?.into_iter().map(Writable::of).collect()))
}

fn targets(game: &Game, context: &Ctx, access: Access) -> Result<Vec<Writable>, CommandError> {
    match access {
        Access::Block(pos) if game.shared.world.levels[context.source.level].command_container_items(pos).is_none() => {
            Err(failure(TARGET_NOT_A_CONTAINER, pos.map(Tag::Int).to_vec()))
        }
        Access::Block(pos) => Ok(vec![Writable::Block(pos)]),
        Access::Entities(targets) => Ok(targets),
    }
}

fn write_targets(game: &mut Game, context: &Ctx, access: Access, written: Written, items: Vec<ItemStack>) -> Result<(Tracker, Option<Pos>), CommandError> {
    let targets = targets(game, context, access)?;
    let argument = slot_source(context, SLOTS);
    let modifier = (written == Written::Modified).then(|| {
        let argument = loot_argument(context, MODIFIER);
        (argument, modifier_site(game, context.source.position, context.source.entity, argument))
    });
    let mut provider = ItemProvider::new(items, distribution(&game.shared.commands, context));
    let mut counters = Counters::default();
    let selected = counters.add();
    let selector = Selector::tracking(selected);
    let mut tracker = Tracker::default();
    for &target in &targets {
        let mut slots = CommandSlots {
            game: &mut *game,
            level: context.source.level,
            container: target,
            this: context.source.entity,
            modifier: modifier.as_ref().map(|(argument, site)| (*argument, site)),
            thrown: None,
        };
        provider.restart();
        let host: &mut dyn SlotHost = &mut slots;
        let updated = argument.with_source(|source| match written {
            Written::Replaced => replace_slots(source, host, &mut provider, &selector, &mut counters),
            Written::Modified => modify_items(source, host, &selector, &mut counters),
        });
        if let Some(thrown) = slots.thrown.take() {
            return Err(escaped(thrown));
        }
        game.send_level_events(context.source.level);
        match target {
            Writable::Player(id) => {
                if updated > 0 {
                    broadcast_inventory(game, id);
                }
                if let Some(player) = game.player(id) {
                    tracker.track_with(|| player.display_component(&game.scoreboard), updated);
                }
            }
            Writable::Block(_) => tracker.track_with(Component::empty, updated),
            Writable::Entity(level, id) => {
                let target = Target::Entity(level, id);
                if let Some(view) = game.view(target) {
                    tracker.track_with(|| view.display_component(game), updated);
                }
            }
        }
    }
    if counters.value(selected) == 0 {
        return Err(match argument.name() {
            Some(name) => failure("commands.item.target.no_such_slot", vec![string_tag(name)]),
            None => failure("commands.item.target.no_such_slot.unnamed", Vec::new()),
        });
    }
    let block = targets.iter().find_map(|target| match target {
        Writable::Block(pos) => Some(*pos),
        Writable::Player(_) | Writable::Entity(..) => None,
    });
    Ok((tracker, block))
}

fn block_success(pos: Pos, key: &'static str, shown: Option<Tag>) -> impl FnOnce(Tag, i32) -> Tag {
    move |_, total| {
        let mut arguments = vec![Tag::Int(total)];
        arguments.extend(pos.map(Tag::Int));
        arguments.extend(shown);
        Text::translatable(key, arguments).into_tag()
    }
}

fn replace_with(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    replace_with_item(game, context, 1)
}

fn replace_with_count(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    replace_with_item(game, context, integer(context, COUNT))
}

fn replace_with_item(game: &mut Game, context: &Ctx, count: i32) -> Result<i32, CommandError> {
    let access = access_targets(game, context)?;
    let stack = create_stack(item(context, ITEM), count)?;
    let (tracker, block) = write_targets(game, context, access, Written::Replaced, vec![stack.clone()])?;
    if tracker.nonzero_count() == 0 {
        let name = registry(ITEMS).and_then(|items| items.name_of(stack.item as usize)).unwrap_or_default();
        return Err(failure("commands.item.target.failed.known_item", vec![string_tag(&format!("{} {name}", stack.count))]));
    }
    let shown = display_name(&stack);
    if let Some(pos) = block {
        let single = block_success(pos, "commands.item.block.replace.success.known_item", Some(shown));
        return Ok(tracker.feedback(game, context, false, single, |_, _| encode(&Component::empty())));
    }
    Ok(tracker.feedback(
        game,
        context,
        false,
        |target, total| Text::translatable("commands.item.entity.replace.success.single.known_item", vec![Tag::Int(total), target, shown.clone()]).into_tag(),
        |targets, _| Text::translatable("commands.item.entity.replace.success.multiple.known_item", vec![Tag::Int(targets), shown.clone()]).into_tag(),
    ))
}

fn replace_from(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let access = access_targets(game, context)?;
    let items = source_items(game, context)?;
    let (tracker, block) = write_targets(game, context, access, Written::Replaced, items)?;
    report(game, context, &tracker, block, &REPLACED)
}

fn modify(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let access = access_targets(game, context)?;
    let (tracker, block) = write_targets(game, context, access, Written::Modified, Vec::new())?;
    report(game, context, &tracker, block, &MODIFIED)
}

fn report(game: &Game, context: &Ctx, tracker: &Tracker, block: Option<Pos>, keys: &Feedback) -> Result<i32, CommandError> {
    if tracker.nonzero_count() == 0 {
        return Err(failure("commands.item.target.failed", Vec::new()));
    }
    if let Some(pos) = block {
        return Ok(tracker.feedback(game, context, false, block_success(pos, keys.block, None), |_, _| encode(&Component::empty())));
    }
    Ok(tracker.feedback(
        game,
        context,
        false,
        |target, total| Text::translatable(keys.single, vec![Tag::Int(total), target]).into_tag(),
        |targets, _| Text::translatable(keys.multiple, vec![Tag::Int(targets)]).into_tag(),
    ))
}

fn source_kind<'a>(commands: &'a Commands, context: &Ctx) -> &'a str {
    let from = (0..context.nodes.len()).find(|&index| node_name(commands, context, index) == FROM).expect("a source follows from");
    node_name(commands, context, from + 1)
}

fn source_items(game: &mut Game, context: &Ctx) -> Result<Vec<ItemStack>, CommandError> {
    let slots = slot_source(context, SOURCE_SLOTS);
    let from_block = source_kind(&game.shared.commands, context) == BLOCK;
    let items = source_slot_items(game, context, from_block, slots)?;
    if items.is_empty() && !matches!(distribution(&game.shared.commands, context), Distribution::Override) {
        return Err(no_such_source_slot(slots));
    }
    let items = items.into_iter().map(|stack| stack.unwrap_or_else(empty_slot));
    if context.argument(MODIFIER).is_none() {
        return Ok(items.collect());
    }
    let argument = loot_argument(context, MODIFIER);
    let site = modifier_site(game, context.source.position, context.source.entity, argument);
    let level = &mut game.shared.world.levels[context.source.level];
    items.map(|stack| modified(level, argument, &site, stack).map_err(escaped)).collect()
}
