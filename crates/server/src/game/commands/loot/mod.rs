mod targets;

use calcite_items::{EquipmentSlot, ItemStack, Patch};
use calcite_nbt::Tag;

use super::super::Game;
use super::super::item_display::display_name;
use super::super::text::Text;
use super::arguments::{create_stack, entity, item, loot_argument};
use super::Target;
use super::super::entities::mob::death_table;
use calcite_data::{entity_type_id, entity_types};
use crate::world::drops::center;
use calcite_data::damage_type_ids::MAGIC;
use super::blocks::loaded_block_pos;
use super::message::{CommandError, escaped, failure, string};
use super::{Ctx, Executor, View};
use calcite_loot::EntityParams;
use crate::world::block_entities::BlockEntity;
use crate::world::drops::LootBreaker;

const POS: &str = "pos";
const TOOL: &str = "tool";
const MAINHAND: &str = "mainhand";
const OFFHAND: &str = "offhand";
const TARGETS: [&str; 7] = [
    "loot replace entity entities slot",
    "loot replace entity entities slot count",
    "loot replace block targetPos slot",
    "loot replace block targetPos slot count",
    "loot insert targetPos",
    "loot give players",
    "loot spawn targetPos",
];
const TOOLS: [&str; 4] = ["", " tool", " mainhand", " offhand"];
const LOOT_TABLE: &str = "loot_table";
const KILLED: &str = "target";
const PLAYER_TYPE: &str = "minecraft:player";

pub fn executors() -> Vec<(String, Executor)> {
    TARGETS
        .iter()
        .flat_map(|target| TOOLS.iter().map(move |tool| (format!("{target} mine pos{tool}"), mine as Executor)))
        .chain(TARGETS.iter().flat_map(|target| TOOLS.iter().map(move |tool| (format!("{target} fish loot_table pos{tool}"), fish as Executor))))
        .chain(TARGETS.iter().map(|target| (format!("{target} loot loot_table"), chest as Executor)))
        .chain(TARGETS.iter().map(|target| (format!("{target} kill {KILLED}"), kill as Executor)))
        .collect()
}

#[derive(Default)]
pub struct Used {
    drops: Vec<ItemStack>,
}

impl Used {
    fn track(&mut self, drop: &ItemStack) {
        self.drops.push(drop.clone());
    }
}

fn mine(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let level = context.source.level;
    let pos = loaded_block_pos(game, context, level, POS)?;
    let tool = tool(game, context)?;
    let state = game.shared.world.levels[level].block(pos);
    let Some(table) = calcite_loot::block_loot_table(state.block()) else {
        let name = state.block().name().replacen(':', ".", 1);
        let block = Text::translatable(&format!("block.{name}"), Vec::new()).into_tag();
        return Err(failure("commands.drop.no_loot_table.block", vec![block]));
    };
    let breaker = source_params(game, context);
    let here = &mut game.shared.world.levels[level];
    let block_entity = here.block_entity(pos).map(BlockEntity::loot);
    let breaker = breaker.as_ref().map_or(LootBreaker::Nobody, LootBreaker::Known);
    let drops = here.block_loot(state, pos, &tool, breaker, block_entity.as_ref()).map_err(escaped)?;
    game.apply_cargo_unpacks(level);
    let used = targets::deliver(game, context, drops)?;
    Ok(report(game, context, &used, Some(&table.name)))
}

fn report(game: &Game, context: &Ctx, used: &Used, table: Option<&str>) -> i32 {
    let message = match (used.drops.as_slice(), table) {
        ([only], Some(table)) => Text::translatable("commands.drop.success.single_with_table", vec![Tag::Int(only.count), display_name(only), string(table)]),
        (many, Some(table)) => Text::translatable("commands.drop.success.multiple_with_table", vec![Tag::Int(many.len() as i32), string(table)]),
        ([only], None) => Text::translatable("commands.drop.success.single", vec![Tag::Int(only.count), display_name(only)]),
        (many, None) => Text::translatable("commands.drop.success.multiple", vec![Tag::Int(many.len() as i32)]),
    };
    game.send_success(&context.source, || message.into_tag(), false);
    used.drops.len() as i32
}

fn fish(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let table = loot_argument(context, LOOT_TABLE);
    let level = context.source.level;
    let pos = loaded_block_pos(game, context, level, POS)?;
    let tool = tool(game, context)?;
    let mut fisher = source_params(game, context).unwrap_or(EntityParams { this_absent: true, ..EntityParams::default() });
    game.resolve_texts_from(&mut fisher, table.inline_texts());
    let drops = game.roll_entity_table(level, table.table(), 0, center(pos), Some(&tool), &fisher).map_err(escaped)?;
    let used = targets::deliver(game, context, drops)?;
    Ok(report(game, context, &used, None))
}

fn kill(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let target = game.get_entity(entity(context, KILLED), &context.source)?;
    let table_name = match target {
        Target::Player(_) => entity_type_id(PLAYER_TYPE).and_then(|kind| entity_types()[kind].loot_table).map(str::to_owned),
        Target::Entity(level, id) => game.entities[level].get(id).and_then(death_table),
    };
    let Some(table_name) = table_name else {
        return Err(failure("commands.drop.no_loot_table.entity", vec![game.display_name_of(target)]));
    };
    let killer = context.source.entity.and_then(|source| game.loot_facts(source));
    let killer_player = matches!(context.source.entity, Some(Target::Player(_)));
    let params = EntityParams {
        this: game.loot_facts(target).unwrap_or_default(),
        attacker: killer.clone(),
        direct_attacker: killer.clone(),
        attacking_player: killer.filter(|_| killer_player),
        damage_type: Some(MAGIC.get()),
        ..EntityParams::default()
    };
    let table = calcite_loot::loot_table_or_empty(&table_name);
    let drops = game.roll_entity_table(context.source.level, &table, 0, context.source.position, None, &params).map_err(escaped)?;
    let used = targets::deliver(game, context, drops)?;
    Ok(report(game, context, &used, Some(&table_name)))
}

fn chest(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let table = loot_argument(context, LOOT_TABLE);
    let mut opener = source_params(game, context);
    if let Some(opener) = opener.as_mut() {
        game.resolve_texts_from(opener, table.inline_texts());
    }
    let level = &mut game.shared.world.levels[context.source.level];
    let drops = level.chest_loot(table.table(), context.source.position, opener.as_ref()).map_err(escaped)?;
    game.apply_cargo_unpacks(context.source.level);
    let used = targets::deliver(game, context, drops)?;
    Ok(report(game, context, &used, None))
}

fn source_params(game: &Game, context: &Ctx) -> Option<EntityParams> {
    let mut params = EntityParams { this: game.loot_facts(context.source.entity?)?, ..EntityParams::default() };
    game.resolve_loot_texts(&mut params);
    Some(params)
}

fn tool(game: &Game, context: &Ctx) -> Result<ItemStack, CommandError> {
    if context.argument(TOOL).is_some() {
        return create_stack(item(context, TOOL), 1);
    }
    let last = context.nodes.last().map(|node| game.shared.commands.tree.node(node.node).name());
    let slot = match last {
        Some(MAINHAND) => EquipmentSlot::MainHand,
        Some(OFFHAND) => EquipmentSlot::OffHand,
        _ => return Ok(ItemStack::new(0, 0, Patch::default())),
    };
    let holder = game.entity_or_error(&context.source)?;
    if !game.view(holder).is_some_and(View::is_living) {
        return Err(failure("commands.drop.no_held_items", vec![game.display_name_of(holder)]));
    }
    Ok(game.held(holder, slot).cloned().unwrap_or_else(|| ItemStack::new(0, 0, Patch::default())))
}
