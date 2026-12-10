use calcite_java::json::{JsonElement, parse_lenient};
use calcite_nbt::{Compound, Tag};

use crate::fix::{Cx, FixFn, has_id};
use crate::fixes::shared::fix_component;
use crate::id::namespaced;
use crate::layout::Ty;
use crate::read::{reread, typed};
use crate::tag::{compound, get, get_mut, list_of, number_int, remove, rename_field, set, string, text};

const MAP_NAMES: [&str; 11] = [
    "filled_map.buried_treasure",
    "filled_map.explorer_jungle",
    "filled_map.explorer_swamp",
    "filled_map.mansion",
    "filled_map.monument",
    "filled_map.trial_chambers",
    "filled_map.village_desert",
    "filled_map.village_plains",
    "filled_map.village_savanna",
    "filled_map.village_snowy",
    "filled_map.village_taiga",
];

const TRIAL_SPAWNER_CONFIG_KEYS: [&str; 9] = [
    "spawn_range",
    "total_mobs",
    "simultaneous_mobs",
    "total_mobs_added_per_player",
    "simultaneous_mobs_added_per_player",
    "ticks_between_spawn",
    "spawn_potentials",
    "loot_tables_to_eject",
    "items_to_drop_when_ominous",
];

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((38200, |cx| cx.block_entity("minecraft:skull", skull_profile)));
    out.push((38200, |cx| fix_component(cx, "minecraft:lodestone_target", "minecraft:lodestone_tracker", lodestone_tracker)));
    out.push((38250, item_custom_names));
    out.push((38250, banner_custom_name));
    out.push((38250, |cx| {
        let output = cx.output();
        cx.block_entity("minecraft:trial_spawner", |spawner| {
            let mut config = Compound::new();
            for key in TRIAL_SPAWNER_CONFIG_KEYS {
                if let Some(value) = remove(spawner, key) {
                    config.insert(key.to_owned(), value);
                }
            }
            if !config.is_empty() {
                set(spawner, "normal_config", Tag::Compound(config));
            }
            reread(output, Ty::BlockEntity, spawner);
        });
    }));
    out.push((38280, |cx| {
        let input = cx.input();
        cx.each(Ty::VillagerTrade, |trade| {
            let buy = get(trade, "buyB");
            if empty_stack(buy.and_then(|buy| get(buy, "id")), buy.and_then(|buy| get(buy, "count"))) {
                remove(trade, "buyB");
            }
            reread(input, Ty::VillagerTrade, trade);
        });
    }));
    out.push((38330, |cx| {
        let output = cx.output();
        cx.block_entity("minecraft:brushable_block", |block| {
            if get(block, "item").is_some_and(|item| empty_stack(get(item, "id"), get(item, "count"))) {
                remove(block, "item");
            }
            reread(output, Ty::BlockEntity, block);
        });
    }));
}

fn empty_stack(id: Option<&Tag>, count: Option<&Tag>) -> bool {
    namespaced(text(id).unwrap_or("minecraft:air")) == "minecraft:air" || number_int(count, 0) == 0
}

fn skull_profile(skull: &mut Tag) {
    let Some(profile) = get(skull, "SkullOwner").or_else(|| get(skull, "ExtraType")).cloned() else { return };
    remove(skull, "SkullOwner");
    remove(skull, "ExtraType");
    set(skull, "profile", fix_profile(&profile));
}

fn valid_player_name(name: &str) -> bool {
    name.len() <= 16 && name.bytes().all(|byte| byte > 32 && byte < 127)
}

fn fix_profile(profile: &Tag) -> Tag {
    if let Tag::String(name) = profile {
        return if valid_player_name(name) { compound([("name", string(name))]) } else { Tag::Compound(Compound::new()) };
    }
    let mut fixed = Tag::Compound(Compound::new());
    let name = text(get(profile, "Name")).unwrap_or("");
    if valid_player_name(name) {
        set(&mut fixed, "name", string(name));
    }
    if let Some(id) = get(profile, "Id") {
        set(&mut fixed, "id", id.clone());
    }
    if let Some(properties) = profile_properties(get(profile, "Properties")) {
        set(&mut fixed, "properties", properties);
    }
    fixed
}

fn profile_properties(properties: Option<&Tag>) -> Option<Tag> {
    let Some(Tag::Compound(properties)) = properties else { return None };
    if properties.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for (name, values) in properties.iter_java_order() {
        for property in list_of(Some(values)) {
            let mut entry = compound([("name", string(name)), ("value", string(text(get(&property, "Value")).unwrap_or("")))]);
            if let Some(signature) = text(get(&property, "Signature")) {
                set(&mut entry, "signature", string(signature));
            }
            out.push(entry);
        }
    }
    Some(Tag::List(out))
}

fn lodestone_tracker(mut tracker: Tag) -> Option<Tag> {
    let pos = remove(&mut tracker, "pos");
    let dimension = remove(&mut tracker, "dimension");
    if let (Some(pos), Some(dimension)) = (pos, dimension) {
        set(&mut tracker, "target", compound([("pos", pos), ("dimension", dimension)]));
    }
    Some(tracker)
}

fn translation_key(component: &str) -> Option<String> {
    let json = parse_lenient(component).ok()?;
    if !matches!(json, JsonElement::Object(_)) {
        return None;
    }
    match json.get("translate")? {
        JsonElement::String(key) | JsonElement::Number(key) => Some(key.clone()),
        JsonElement::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn item_custom_names(cx: &mut Cx) {
    let output = cx.output();
    cx.each_out(Ty::ItemStack, |stack| {
        let expected: fn(&str) -> bool = match text(get(stack, "id")) {
            Some("minecraft:white_banner") => |key| key == "block.minecraft.ominous_banner",
            Some("minecraft:filled_map") => |key| MAP_NAMES.contains(&key),
            _ => return,
        };
        let Some(components) = get_mut(stack, "components") else { return };
        if !typed(output, Ty::DataComponents, components) {
            return;
        }
        if text(get(components, "minecraft:custom_name")).and_then(translation_key).is_some_and(|key| expected(&key)) {
            rename_field(components, "minecraft:custom_name", "minecraft:item_name");
        }
        reread(output, Ty::DataComponents, components);
    });
}

fn banner_custom_name(cx: &mut Cx) {
    let output = cx.output();
    cx.each_out(Ty::BlockEntity, |banner| {
        if !has_id(banner, "minecraft:banner") {
            return;
        }
        let Some(name) = text(get(banner, "CustomName")).map(str::to_owned) else { return };
        if translation_key(&name).as_deref() != Some("block.minecraft.ominous_banner") {
            return;
        }
        let components = compound([("minecraft:item_name", Tag::String(name)), ("minecraft:hide_additional_tooltip", Tag::Compound(Compound::new()))]);
        set(banner, "components", components);
        remove(banner, "CustomName");
        reread(output, Ty::BlockEntity, banner);
    });
}
