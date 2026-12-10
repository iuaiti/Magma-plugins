use calcite_nbt::{Compound, Tag};

use super::block_states::{get_tag, upgrade_id, upgrade_name, upgrade_state};
use super::{flatten_item, palette, update_each};
use crate::fix::{Cx, has_id};
use crate::id::namespaced;
use crate::layout::Ty;
use crate::raw::restore;
use crate::read::{reread, typed};
use crate::tables::{BLOCK_IDS, ITEM_DAMAGE_IDS, ITEM_IDS, SPAWN_EGGS};
use crate::tag::{get, get_mut, is_number, number_byte, number_int, remove, set, string, text, update};

const THROWABLES: [&str; 8] = [
    "minecraft:egg",
    "minecraft:ender_pearl",
    "minecraft:fireball",
    "minecraft:potion",
    "minecraft:small_fireball",
    "minecraft:snowball",
    "minecraft:wither_skull",
    "minecraft:xp_bottle",
];
const MINECARTS: [&str; 7] = [
    "minecraft:commandblock_minecart",
    "minecraft:minecart",
    "minecraft:chest_minecart",
    "minecraft:furnace_minecart",
    "minecraft:tnt_minecart",
    "minecraft:hopper_minecart",
    "minecraft:spawner_minecart",
];

pub fn block_id(name: &str) -> i32 {
    BLOCK_IDS.iter().find(|(block, _)| *block == name).map_or(0, |(_, id)| *id)
}

fn legacy_block(tag: Option<&Tag>) -> Option<i32> {
    match tag? {
        Tag::String(name) => Some(block_id(name)),
        number if is_number(number) => Some(number_int(Some(number), 0)),
        _ => None,
    }
}

pub fn legacy_item(id: i32) -> &'static str {
    ITEM_IDS.iter().find(|(item, _)| *item == id).map_or("minecraft:air", |(_, name)| *name)
}

pub fn block_states(cx: &mut Cx) {
    cx.each(Ty::BlockState, |state| {
        if let Some(new) = upgrade_state(state) {
            *state = new;
        }
    });
}

pub fn chunk_palettes(cx: &mut Cx) {
    let output = cx.output();
    cx.each(Ty::Chunk, |chunk| {
        palette::fix(chunk);
        reread(output, Ty::Chunk, chunk);
    });
}

pub fn pistons(cx: &mut Cx) {
    let output = cx.output();
    cx.block_entity("minecraft:piston", |piston| {
        let block = number_int(get(piston, "blockId"), 0);
        remove(piston, "blockId");
        let data = number_int(get(piston, "blockData"), 0) & 15;
        remove(piston, "blockData");
        set(piston, "blockState", get_tag(block << 4 | data).clone());
        reread(output, Ty::BlockEntity, piston);
    });
}

fn block_to_state(entity: &mut Tag, old: &str, data: &str, new: &str) {
    let block = legacy_block(get(entity, old));
    let value = number_int(get(entity, data), 0) & 15;
    remove(entity, data);
    if let Some(block) = block {
        set(entity, new, get_tag(block << 4 | value).clone());
        restore(entity, old);
    }
}

fn falling_block(entity: &mut Tag) {
    let block = legacy_block(get(entity, "Block")).unwrap_or_else(|| match get(entity, "TileID") {
        Some(id) if is_number(id) => number_int(Some(id), 0),
        _ => i32::from(number_byte(get(entity, "Tile"), 0)) & 0xFF,
    });
    let data = number_int(get(entity, "Data"), 0) & 15;
    set(entity, "BlockState", get_tag(block << 4 | data).clone());
    for key in ["Data", "TileID", "Tile"] {
        remove(entity, key);
    }
    restore(entity, "Block");
}

pub fn entity_block_states(cx: &mut Cx) {
    cx.each(Ty::Entity, |entity| {
        let Some(id) = text(get(entity, "id")).map(namespaced) else { return };
        match id.as_str() {
            "minecraft:falling_block" => falling_block(entity),
            "minecraft:enderman" => block_to_state(entity, "carried", "carriedData", "carriedBlockState"),
            "minecraft:arrow" | "minecraft:spectral_arrow" => block_to_state(entity, "inTile", "inData", "inBlockState"),
            id if THROWABLES.contains(&id) => restore(entity, "inTile"),
            id if MINECARTS.contains(&id) => block_to_state(entity, "DisplayTile", "DisplayData", "DisplayState"),
            _ => {}
        }
    });
}

fn item_tag(stack: &mut Tag) -> &mut Tag {
    if get(stack, "tag").is_none() {
        set(stack, "tag", Tag::Compound(Compound::new()));
    }
    get_mut(stack, "tag").expect("the tag was just made")
}

pub fn map_ids(cx: &mut Cx) {
    cx.items("minecraft:filled_map", |stack| {
        let damage = number_int(get(stack, "Damage"), 0);
        set(item_tag(stack), "map", Tag::Int(damage));
    });
}

pub fn block_names(cx: &mut Cx) {
    cx.each(Ty::BlockName, |name| {
        let new = match &*name {
            Tag::String(id) => upgrade_name(&namespaced(id)),
            number => upgrade_id(number_int(Some(number), 0)),
        };
        *name = Tag::String(new);
    });
}

pub fn item_flattening(cx: &mut Cx) {
    cx.each(Ty::ItemStack, |stack| {
        let Some(id) = text(get(stack, "id")).map(str::to_owned) else { return };
        let data = number_int(get(stack, "Damage"), 0);
        if let Some(new) = flatten_item(&id, data) {
            set(stack, "id", string(new));
        }
        if ITEM_DAMAGE_IDS.contains(&id.as_str()) {
            set(item_tag(stack), "Damage", Tag::Int(data));
        }
        remove(stack, "Damage");
    });
}

fn dropped_block_entity(input: &crate::layout::Schema, tag: &Tag) -> bool {
    typed(input, Ty::BlockEntity, tag) && (has_id(tag, "minecraft:noteblock") || has_id(tag, "minecraft:flower_pot"))
}

pub fn remove_block_entity_tags(cx: &mut Cx) {
    let input = cx.input();
    cx.each(Ty::ItemStack, |stack| {
        if let Some(tag) = get_mut(stack, "tag")
            && get(tag, "BlockEntityTag").is_some_and(|block_entity| dropped_block_entity(input, block_entity))
        {
            remove(tag, "BlockEntityTag");
            reread(input, Ty::ItemStack, stack);
        }
    });
    cx.entity("minecraft:falling_block", |entity| {
        if get(entity, "TileEntityData").is_some_and(|block_entity| dropped_block_entity(input, block_entity)) {
            remove(entity, "TileEntityData");
            reread(input, Ty::Entity, entity);
        }
    });
    cx.each(Ty::Structure, |structure| {
        if let Some(Tag::List(blocks)) = get_mut(structure, "blocks") {
            for block in blocks {
                if get(block, "nbt").is_some_and(|block_entity| dropped_block_entity(input, block_entity)) {
                    remove(block, "nbt");
                }
            }
        }
    });
}

pub fn spawn_eggs(cx: &mut Cx) {
    let input = cx.input();
    cx.items("minecraft:spawn_egg", |stack| {
        let entity = get(stack, "tag").and_then(|tag| get(tag, "EntityTag")).filter(|entity| typed(input, Ty::EntityTree, entity));
        let id = entity.and_then(|entity| text(get(entity, "id"))).map_or_else(|| "minecraft:wither".to_owned(), namespaced);
        let egg = SPAWN_EGGS.iter().find(|(entity, _)| *entity == id).map_or("minecraft:pig_spawn_egg", |(_, egg)| *egg);
        set(stack, "id", string(egg));
    });
}

pub fn wolf_colors(cx: &mut Cx) {
    cx.entity("minecraft:wolf", |wolf| {
        update(wolf, "CollarColor", |color| Tag::Byte(15i32.wrapping_sub(number_int(Some(&color), 0)) as i8));
    });
}

pub fn banner_colors(cx: &mut Cx) {
    cx.block_entity("minecraft:banner", |banner| {
        update(banner, "Base", |base| Tag::Int(15i32.wrapping_sub(number_int(Some(&base), 0))));
        if let Some(patterns) = get_mut(banner, "Patterns") {
            update_each(patterns, |pattern| update(pattern, "Color", |color| Tag::Int(15i32.wrapping_sub(number_int(Some(&color), 0)))));
        }
    });
}

pub fn jukeboxes(cx: &mut Cx) {
    cx.block_entity("minecraft:jukebox", |jukebox| {
        let record = number_int(get(jukebox, "Record"), 0);
        if record > 0
            && let Some(id) = flatten_item(legacy_item(record), 0)
        {
            let mut item = Compound::new();
            item.insert("id".to_owned(), string(id));
            item.insert("Count".to_owned(), Tag::Byte(1));
            set(jukebox, "RecordItem", Tag::Compound(item));
            remove(jukebox, "Record");
        }
    });
}

pub fn villager_trades(cx: &mut Cx) {
    cx.each(Ty::VillagerTrade, |trade| {
        for key in ["buy", "buyB", "sell"] {
            if let Some(stack) = get_mut(trade, key)
                && let Some(Tag::String(id)) = get_mut(stack, "id")
                && id == "minecraft:carved_pumpkin"
            {
                *id = "minecraft:pumpkin".to_owned();
            }
        }
    });
}
