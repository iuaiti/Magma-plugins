use calcite_nbt::{Compound, Tag};

use crate::fix::{Cx, FixFn};
use crate::fixes::shared::{fix_component_ids, remove_block_entities, rename_attributes};
use crate::id::namespaced;
use crate::layout::Ty;
use crate::read::reread;
use crate::tag::{number_byte, as_double, as_string, boolean, compound, get, get_mut, plain_translation_key, remove, rename_field, set, stream, string, text, update};

const SIDES: [&str; 4] = ["back", "left", "right", "front"];

const EXPLORER_MAPS: [(&str, &str, &str); 11] = [
    ("minecraft:mansion", "minecraft:woodland_explorer_map", "filled_map.mansion"),
    ("minecraft:monument", "minecraft:ocean_explorer_map", "filled_map.monument"),
    ("minecraft:trial_chambers", "minecraft:trial_explorer_map", "filled_map.trial_chambers"),
    ("minecraft:jungle_temple", "minecraft:jungle_explorer_map", "filled_map.explorer_jungle"),
    ("minecraft:swamp_hut", "minecraft:swamp_explorer_map", "filled_map.explorer_swamp"),
    ("minecraft:village_desert", "minecraft:desert_village_map", "filled_map.village_desert"),
    ("minecraft:village_plains", "minecraft:plains_village_map", "filled_map.village_plains"),
    ("minecraft:village_savanna", "minecraft:savanna_village_map", "filled_map.village_savanna"),
    ("minecraft:village_snowy", "minecraft:snowy_village_map", "filled_map.village_snowy"),
    ("minecraft:village_taiga", "minecraft:taiga_village_map", "filled_map.village_taiga"),
    ("minecraft:red_x", "minecraft:buried_treasure_map", "filled_map.buried_treasure"),
];

const EXPLORER_MAP_RENAMES: [(&str, &str); 5] = [
    ("minecraft:ocean_explorer_map", "minecraft:ocean_monument_map"),
    ("minecraft:swamp_explorer_map", "minecraft:swamp_hut_map"),
    ("minecraft:trial_explorer_map", "minecraft:buried_trial_chambers_map"),
    ("minecraft:woodland_explorer_map", "minecraft:woodland_mansion_map"),
    ("minecraft:jungle_explorer_map", "minecraft:jungle_pyramid_map"),
];

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((48850, |cx| remove_block_entities(cx, &["minecraft:bed"])));
    out.push((48880, |cx| rename_attributes(cx, false, |id| if id == "minecraft:nameplate_distance" { "minecraft:name_tag_distance".to_owned() } else { id.to_owned() })));
    out.push((49960, |cx| {
        let output = cx.output();
        cx.each(Ty::DataComponents, |components| {
            update(components, "minecraft:pot_decorations", unpack_decorations);
            reread(output, Ty::DataComponents, components);
        });
    }));
    out.push((49961, |cx| {
        let output = cx.output();
        cx.block_entity("minecraft:decorated_pot", |pot| {
            let sherds = get(pot, "sherds").cloned().unwrap_or(Tag::List(Vec::new()));
            set(pot, "sherds", unpack_decorations(sherds));
            reread(output, Ty::BlockEntity, pot);
        });
    }));
    out.push((50020, |cx| {
        for sign in ["minecraft:sign", "minecraft:hanging_sign"] {
            cx.block_entity(sign, |block_entity| set(block_entity, "allow_op_features", boolean(true)));
        }
    }));
    out.push((50060, |cx| {
        cx.each(Ty::BlockState, |state| {
            rename_field(state, "Name", "id");
            rename_field(state, "Properties", "properties");
        });
    }));
    out.push((50070, |cx| {
        cx.each(Ty::DataComponents, |components| fix_component_ids(components, &split_swing_animation, true));
    }));
    out.push((50080, explorer_map_items));
    out.push((50080, |cx| {
        cx.each(Ty::DataComponents, |components| fix_component_ids(components, &|id| if id == "minecraft:map_color" { Vec::new() } else { vec![id.to_owned()] }, true));
    }));
    out.push((50090, |cx| {
        cx.each(Ty::Chunk, |chunk| {
            if let Some(blending) = get_mut(chunk, "blending_data") {
                update(blending, "heights", |heights| Tag::List(stream(&heights).unwrap_or_default().iter().map(height_value).collect()));
            }
        });
    }));
    out.push((50120, |cx| cx.rename(Ty::ItemName, |id| EXPLORER_MAP_RENAMES.iter().find(|(old, _)| *old == id).map(|(_, new)| *new))));
    out.push((50130, |cx| cx.each(Ty::Chunk, merge_terrain_status)));
    out.push((50140, |cx| {
        cx.each(Ty::DataComponents, |components| {
            remove(components, "minecraft:block_transformer");
        });
    }));
    out.push((50160, |cx| {
        cx.items("minecraft:map", |stack| {
            if let Some(components) = get_mut(stack, "components")
                && let Some(name) = get_mut(components, "minecraft:item_name")
                && plain_translation_key(name) == Some("filled_map.buried_treasure")
            {
                set(name, "translate", string("item.minecraft.buried_treasure_map"));
            }
        });
    }));
}

fn split_swing_animation(id: &str) -> Vec<String> {
    if id == "minecraft:swing_animation" { vec!["minecraft:attack_animation".to_owned(), "minecraft:interact_animation".to_owned()] } else { vec![id.to_owned()] }
}

fn unpack_decorations(original: Tag) -> Tag {
    let Some(ids) = stream(&original) else { return original };
    let mut sides = Compound::new();
    for (index, side) in SIDES.iter().enumerate() {
        let id = ids.get(index).map_or("minecraft:brick", |id| text(Some(id)).unwrap_or("minecraft:brick"));
        if id.is_empty() {
            return original;
        }
        sides.insert((*side).to_owned(), compound([("id", string(id))]));
    }
    Tag::Compound(sides)
}

fn height_value(height: &Tag) -> Tag {
    let value = as_double(Some(height), f64::MAX);
    Tag::Float(if value == f64::MAX { f32::MAX } else { value as f32 })
}

fn explorer_map_items(cx: &mut Cx) {
    cx.items("minecraft:filled_map", |stack| {
        let Some(components) = get(stack, "components") else { return };
        let Some(decoration) = get(components, "minecraft:map_decorations").and_then(|decorations| get(decorations, "+")) else { return };
        let kind = namespaced(&as_string(get(decoration, "type"), ""));
        let Some((_, item, legacy_name)) = EXPLORER_MAPS.iter().find(|(decoration, _, _)| *decoration == kind) else { return };
        set(stack, "id", string(item));
        if let Some(components) = get_mut(stack, "components")
            && get(components, "minecraft:item_name").and_then(plain_translation_key) == Some(legacy_name)
        {
            remove(components, "minecraft:item_name");
        }
    });
}

fn merge_terrain_status(chunk: &mut Tag) {
    let intermediate = |status: &str| matches!(status, "minecraft:noise" | "minecraft:surface");
    let fixed = |status: &str| match status {
        "minecraft:carvers" => "minecraft:terrain".to_owned(),
        status if intermediate(status) => "minecraft:biomes".to_owned(),
        status => status.to_owned(),
    };
    let old_status = namespaced(&as_string(get(chunk, "Status"), "minecraft:empty"));
    set(chunk, "Status", string(&fixed(&old_status)));
    let mut old_target = None;
    if let Some(retrogen) = get_mut(chunk, "below_zero_retrogen") {
        let target = namespaced(&as_string(get(retrogen, "target_status"), "minecraft:empty"));
        set(retrogen, "target_status", string(&fixed(&target)));
        old_target = Some(target);
    }
    let target_intermediate = old_target.as_deref().is_some_and(intermediate);
    if !intermediate(&old_status) && !target_intermediate {
        return;
    }
    let only_below_zero = old_target.is_some() && !target_intermediate;
    remove(chunk, "Heightmaps");
    remove(chunk, "blending_data");
    if let Some(Tag::List(sections)) = get_mut(chunk, "sections") {
        for section in sections {
            let y = number_byte(get(section, "Y"), 0);
            if !(y >= 0 && only_below_zero) {
                remove(section, "block_states");
            }
        }
    }
}
