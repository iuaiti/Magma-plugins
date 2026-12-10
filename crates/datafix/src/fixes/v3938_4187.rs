use std::sync::OnceLock;

use calcite_nbt::Tag;

use crate::fix::{Cx, FixFn, has_id};
use crate::fixes::shared::{fix_component, remove_feature_flags, rename_attributes};
use crate::id::namespaced;
use crate::layout::Ty;
use crate::read::reread;
use crate::tables::{ATTRIBUTE_MODIFIER_NAMES, ATTRIBUTE_MODIFIER_UUIDS, TRIAL_SPAWNER_CONFIGS};
use crate::tag::{
    as_double, compound, get, get_mut, ints, is_number, list_of, number_float, number_int, number_long, remove, rename_and_fix, rename_field, set, stream, string,
    text, update,
};

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((39380, |cx| {
        let output = cx.output();
        cx.each(Ty::Entity, |entity| {
            if has_id(entity, "minecraft:arrow") || has_id(entity, "minecraft:spectral_arrow") {
                reread(output, Ty::Entity, entity);
            }
        });
    }));
    out.push((39390, |cx| remove_feature_flags(cx, &["minecraft:update_1_21"])));
    out.push((39450, |cx| {
        cx.each(Ty::ItemStack, |stack| {
            if let Some(components) = get_mut(stack, "components")
                && let Some(attributes) = get_mut(components, "minecraft:attribute_modifiers")
            {
                update(attributes, "modifiers", |modifiers| match stream(&modifiers) {
                    Some(items) => Tag::List(merge_modifiers(items)),
                    None => modifiers,
                });
            }
        });
    }));
    out.push((39450, |cx| cx.each(Ty::Entity, entity_attributes)));
    out.push((39450, |cx| cx.each(Ty::Player, entity_attributes)));
    out.push((39450, |cx| {
        cx.block_entity("minecraft:jukebox", |jukebox| {
            let ticks = number_long(get(jukebox, "TickCount"), 0).wrapping_sub(number_long(get(jukebox, "RecordStartTick"), 0));
            for key in ["IsPlaying", "TickCount", "RecordStartTick"] {
                remove(jukebox, key);
            }
            if ticks > 0 {
                set(jukebox, "ticks_since_song_started", Tag::Long(ticks));
            }
        });
    }));
    out.push((40540, |cx| {
        cx.block_entity("minecraft:banner", ominous_banner);
        cx.items("minecraft:white_banner", ominous_banner);
    }));
    out.push((40550, |cx| rename_attributes(cx, true, attribute_without_prefix)));
    out.push((40590, |cx| {
        let output = cx.output();
        cx.each(Ty::DataComponents, |components| {
            if food_to_consumable(components) {
                reread(output, Ty::DataComponents, components);
            }
        });
    }));
    out.push((40610, |cx| cx.block_entity("minecraft:trial_spawner", trial_spawner_configs)));
    out.push((40640, |cx| {
        fix_component(cx, "minecraft:fire_resistant", "minecraft:damage_resistant", |_| Some(compound([("types", string("#minecraft:is_fire"))])));
    }));
    out.push((40670, |cx| cx.each(Ty::Entity, split_boat)));
    out.push((40670, |cx| remove_feature_flags(cx, &["minecraft:bundle"])));
    out.push((40680, |cx| fix_component(cx, "minecraft:lock", "minecraft:lock", lock_predicate)));
    out.push((40680, |cx| {
        cx.each(Ty::BlockEntity, |block_entity| {
            if let Some(lock) = remove(block_entity, "Lock")
                && let Some(lock) = lock_predicate(lock)
            {
                set(block_entity, "lock", lock);
            }
        });
    }));
    out.push((40810, |cx| {
        cx.entity("minecraft:salmon", |salmon| {
            if text(get(salmon, "type")) != Some("large") {
                set(salmon, "type", string("medium"));
            }
        });
    }));
    out.push((41730, |cx| cx.entity("minecraft:tnt_minecart", |minecart| rename_field(minecart, "TNTFuse", "fuse"))));
    out.push((41750, |cx| {
        cx.each(Ty::DataComponents, |components| {
            if let Some(equippable) = get_mut(components, "minecraft:equippable") {
                rename_field(equippable, "model", "asset_id");
            }
        });
    }));
    out.push((41750, |cx| {
        cx.each(Ty::DataComponents, |components| {
            update(components, "minecraft:custom_model_data", |data| {
                let value = if is_number(&data) { number_float(Some(&data), 0.0) } else { 0.0 };
                compound([("floats", Tag::List(vec![Tag::Float(value)]))])
            });
        });
    }));
    out.push((41760, |cx| {
        cx.each(Ty::BlockEntity, |block_entity| {
            if get(block_entity, "lock").is_some_and(broken_lock) {
                remove(block_entity, "lock");
            }
        });
    }));
    out.push((41760, |cx| fix_component(cx, "minecraft:lock", "minecraft:lock", |lock| (!broken_lock(&lock)).then_some(lock))));
    out.push((41800, |cx| remove_feature_flags(cx, &["minecraft:winter_drop"])));
    out.push((41810, |cx| furnace_burn_time(cx, "minecraft:furnace")));
    out.push((41810, |cx| furnace_burn_time(cx, "minecraft:smoker")));
    out.push((41810, |cx| furnace_burn_time(cx, "minecraft:blast_furnace")));
    out.push((41870, |cx| base_value(cx, "minecraft:villager", 48.0, 16.0)));
    out.push((41870, |cx| base_value(cx, "minecraft:bee", 48.0, 16.0)));
    out.push((41870, |cx| base_value(cx, "minecraft:allay", 48.0, 16.0)));
    out.push((41870, |cx| base_value(cx, "minecraft:llama", 40.0, 16.0)));
    out.push((41870, |cx| base_value(cx, "minecraft:piglin_brute", 16.0, 12.0)));
    out.push((41870, |cx| base_value(cx, "minecraft:warden", 16.0, 24.0)));
}

fn modifier_uuid(modifier: &Tag) -> Option<u128> {
    match ints(get(modifier, "uuid"))[..] {
        [a, b, c, d] => {
            let most = (i64::from(a) << 32 | i64::from(b) & 0xffff_ffff) as u64;
            let least = (i64::from(c) << 32 | i64::from(d) & 0xffff_ffff) as u64;
            Some(u128::from(most) << 64 | u128::from(least))
        }
        _ => None,
    }
}

fn put(merged: &mut Vec<(String, Tag)>, id: String, value: Tag) {
    match merged.iter_mut().find(|(known, _)| *known == id) {
        Some((_, slot)) => *slot = value,
        None => merged.push((id, value)),
    }
}

fn merge_modifiers(modifiers: Vec<Tag>) -> Vec<Tag> {
    let mut merged: Vec<(String, Tag)> = Vec::new();
    for mut modifier in modifiers {
        let uuid = modifier_uuid(&modifier);
        let name = text(get(&modifier, "name")).unwrap_or("").to_owned();
        let by_uuid = uuid.and_then(|uuid| ATTRIBUTE_MODIFIER_UUIDS.iter().find(|(known, _)| *known == uuid)).map(|(_, id)| *id);
        let by_name = ATTRIBUTE_MODIFIER_NAMES.iter().find(|(known, _)| *known == name).map(|(_, id)| *id);
        let id = match (by_uuid, by_name) {
            (Some(id), _) => id.to_owned(),
            (None, Some(id)) => {
                if let Some((_, earlier)) = merged.iter_mut().find(|(known, _)| known == id) {
                    let total = as_double(get(earlier, "amount"), 0.0) + as_double(get(&modifier, "amount"), 0.0);
                    set(earlier, "amount", Tag::Double(total));
                    continue;
                }
                id.to_owned()
            }
            (None, None) => format!("minecraft:{}", uuid.map_or("unknown".to_owned(), calcite_java::uuid::uuid_to_string)),
        };
        set(&mut modifier, "id", string(&id));
        remove(&mut modifier, "uuid");
        remove(&mut modifier, "name");
        put(&mut merged, id, modifier);
    }
    merged.into_iter().map(|(_, modifier)| modifier).collect()
}

fn entity_attributes(entity: &mut Tag) {
    rename_and_fix(entity, "Attributes", "attributes", |attributes| match stream(&attributes) {
        Some(items) => Tag::List(items.into_iter().map(attribute).collect()),
        None => attributes,
    });
}

fn attribute(mut attribute: Tag) -> Tag {
    rename_field(&mut attribute, "Name", "id");
    rename_field(&mut attribute, "Base", "base");
    rename_and_fix(&mut attribute, "Modifiers", "modifiers", |modifiers| match stream(&modifiers) {
        Some(items) => Tag::List(merge_modifiers(items.into_iter().map(entity_modifier).collect())),
        None => modifiers,
    });
    attribute
}

fn entity_modifier(mut modifier: Tag) -> Tag {
    rename_field(&mut modifier, "UUID", "uuid");
    rename_field(&mut modifier, "Name", "name");
    rename_field(&mut modifier, "Amount", "amount");
    rename_and_fix(&mut modifier, "Operation", "operation", |operation| {
        string(match number_int(Some(&operation), 0) {
            0 => "add_value",
            1 => "add_multiplied_base",
            2 => "add_multiplied_total",
            _ => "invalid",
        })
    });
    modifier
}

fn ominous_banner(holder: &mut Tag) {
    let Some(components) = get_mut(holder, "components") else { return };
    let ominous = text(get(components, "minecraft:item_name")).is_some_and(|name| {
        let translation = calcite_java::json::parse_lenient(name).ok();
        translation.as_ref().and_then(|json| json.get("translate")).and_then(|key| key.as_str()) == Some("block.minecraft.ominous_banner")
    });
    if ominous {
        set(components, "minecraft:item_name", string(r#"{"translate":"block.minecraft.ominous_banner"}"#));
        set(components, "minecraft:rarity", string("uncommon"));
    }
}

fn attribute_without_prefix(id: &str) -> String {
    let full = namespaced(id);
    for prefix in ["generic.", "horse.", "player.", "zombie."] {
        if let Some(rest) = full.strip_prefix(&namespaced(prefix)) {
            return format!("minecraft:{rest}");
        }
    }
    id.to_owned()
}

fn food_to_consumable(components: &mut Tag) -> bool {
    let Some(mut food) = get(components, "minecraft:food").cloned() else { return false };
    let seconds = number_float(get(&food, "eat_seconds"), 1.6);
    let effects = list_of(get(&food, "effects"))
        .into_iter()
        .map(|effect| {
            compound([
                ("type", string("minecraft:apply_effects")),
                ("effects", Tag::List(get(&effect, "effect").cloned().into_iter().collect())),
                ("probability", Tag::Float(number_float(get(&effect, "probability"), 1.0))),
            ])
        })
        .collect();
    if let Some(remainder) = get(&food, "using_converts_to").cloned() {
        set(components, "minecraft:use_remainder", remainder);
    }
    for key in ["eat_seconds", "effects", "using_converts_to"] {
        remove(&mut food, key);
    }
    set(components, "minecraft:food", food);
    set(components, "minecraft:consumable", compound([("consume_seconds", Tag::Float(seconds)), ("on_consume_effects", Tag::List(effects))]));
    true
}

fn trial_spawner_configs(spawner: &mut Tag) {
    let (Some(normal), Some(ominous)) = (get(spawner, "normal_config"), get(spawner, "ominous_config")) else { return };
    let Some((name, _, _)) = trial_configs().iter().rev().find(|(_, known, variants)| known == normal && variants.contains(ominous)) else { return };
    let name = format!("minecraft:{name}");
    set(spawner, "normal_config", Tag::String(format!("{name}/normal")));
    set(spawner, "ominous_config", Tag::String(format!("{name}/ominous")));
}

fn trial_configs() -> &'static [(&'static str, Tag, [Tag; 3])] {
    static CONFIGS: OnceLock<Vec<(&'static str, Tag, [Tag; 3])>> = OnceLock::new();
    CONFIGS.get_or_init(|| {
        TRIAL_SPAWNER_CONFIGS
            .iter()
            .map(|&(name, normal, ominous)| {
                let normal = snbt(normal);
                let ominous = snbt(ominous);
                let mut merged = normal.clone();
                merge(&mut merged, &ominous);
                let mut trimmed = merged.clone();
                remove_spawner_defaults(&mut trimmed);
                (name, normal, [ominous, merged, trimmed])
            })
            .collect()
    })
}

fn snbt(text: &str) -> Tag {
    let mut reader = calcite_brigadier::StringReader::new(text);
    calcite_snbt::parse::<calcite_snbt::Problem>(&mut reader).unwrap_or_else(|_| panic!("vanilla's trial spawner config parses: {text}"))
}

fn merge(into: &mut Tag, from: &Tag) {
    let (Tag::Compound(into), Tag::Compound(from)) = (into, from) else { return };
    for (key, value) in from.iter() {
        into.insert(key.to_owned(), value.clone());
    }
}

fn remove_spawner_defaults(config: &mut Tag) {
    let int = |config: &Tag, key: &str| get(config, key).filter(|value| is_number(value)).map_or(0, |value| number_int(Some(value), 0));
    let float = |config: &Tag, key: &str| get(config, key).filter(|value| is_number(value)).map_or(0.0, |value| number_float(Some(value), 0.0));
    let defaults: [(&str, bool, f32); 6] = [
        ("spawn_range", true, 4.0),
        ("total_mobs", false, 6.0),
        ("simultaneous_mobs", false, 2.0),
        ("total_mobs_added_per_player", false, 2.0),
        ("simultaneous_mobs_added_per_player", false, 1.0),
        ("ticks_between_spawn", true, 40.0),
    ];
    for (key, whole, default) in defaults {
        let at_default = if whole { int(config, key) as f32 == default } else { float(config, key) == default };
        if at_default {
            remove(config, key);
        }
    }
}

fn lock_predicate(lock: Tag) -> Option<Tag> {
    let name = text(Some(&lock)).filter(|name| !name.is_empty())?;
    let quoted = format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""));
    Some(compound([("components", compound([("minecraft:custom_name", Tag::String(quoted))]))]))
}

fn single<'a>(tag: &'a Tag, key: &str) -> Option<&'a Tag> {
    match tag {
        Tag::Compound(fields) if fields.len() == 1 => fields.get(key),
        _ => None,
    }
}

fn broken_lock(lock: &Tag) -> bool {
    single(lock, "components").and_then(|components| single(components, "minecraft:custom_name")).is_some_and(|name| text(Some(name)) == Some("\"\""))
}

fn split_boat(entity: &mut Tag) {
    let chest = has_id(entity, "minecraft:chest_boat");
    if !chest && !has_id(entity, "minecraft:boat") {
        return;
    }
    let wood = text(get(entity, "Type")).map(str::to_owned);
    let id = match (wood.as_deref(), chest) {
        (Some("bamboo"), false) => "minecraft:bamboo_raft".to_owned(),
        (Some("bamboo"), true) => "minecraft:bamboo_chest_raft".to_owned(),
        (Some(wood @ ("spruce" | "birch" | "jungle" | "acacia" | "cherry" | "dark_oak" | "mangrove")), chest) => boat_id(wood, chest),
        (_, chest) => boat_id("oak", chest),
    };
    remove(entity, "Type");
    set(entity, "id", Tag::String(id));
}

fn boat_id(wood: &str, chest: bool) -> String {
    if chest { format!("minecraft:{wood}_chest_boat") } else { format!("minecraft:{wood}_boat") }
}

fn furnace_burn_time(cx: &mut Cx, id: &str) {
    cx.block_entity(id, |furnace| {
        rename_field(furnace, "CookTime", "cooking_time_spent");
        rename_field(furnace, "CookTimeTotal", "cooking_total_time");
        rename_field(furnace, "BurnTime", "lit_time_remaining");
        if let Some(remaining) = get(furnace, "lit_time_remaining").cloned() {
            set(furnace, "lit_total_time", remaining);
        }
    });
}

fn base_value(cx: &mut Cx, id: &str, from: f64, to: f64) {
    cx.entity(id, |entity| {
        update(entity, "attributes", |attributes| {
            let fixed = list_of(Some(&attributes))
                .into_iter()
                .map(|mut attribute| {
                    if namespaced(text(get(&attribute, "id")).unwrap_or("")) == "minecraft:follow_range" {
                        let base = as_double(get(&attribute, "base"), 0.0);
                        set(&mut attribute, "base", Tag::Double(if base == from { to } else { base }));
                    }
                    attribute
                })
                .collect();
            Tag::List(fixed)
        });
    });
}

