use calcite_nbt::Tag;

use crate::fix::FixFn;
use crate::fixes::shared::{field_shape, typed_value};
use crate::id::namespaced;
use crate::layout::{Schema, Shape, Ty};
use crate::read::reread;
use crate::tag::{as_string, boolean, compound, get, get_mut, number_bool, remove, rename_and_fix, rename_field, set, string, text};

const STATUSES: [&str; 11] = [
    "minecraft:empty",
    "minecraft:structure_starts",
    "minecraft:structure_references",
    "minecraft:noise_biomes",
    "minecraft:biomes",
    "minecraft:terrain",
    "minecraft:features",
    "minecraft:initialize_light",
    "minecraft:light",
    "minecraft:spawn",
    "minecraft:full",
];
const WITHOUT_BIOMES: [&str; 4] = ["minecraft:empty", "minecraft:structure_starts", "minecraft:structure_references", "minecraft:noise_biomes"];
const SKIP_BLENDING: [&str; 5] = ["minecraft:empty", "minecraft:structure_starts", "minecraft:structure_references", "minecraft:noise_biomes", "minecraft:biomes"];
const FLOWING: [(&str, &str); 2] = [("minecraft:flowing_water", "minecraft:water"), ("minecraft:flowing_lava", "minecraft:lava")];

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((51160, |cx| {
        let input = cx.input();
        cx.each(Ty::Chunk, |chunk| {
            move_noise_biomes(input, chunk);
            status_and_retrogen(chunk);
        });
    }));
    out.push((51220, |cx| cx.each_out(Ty::Chunk, blending_data)));
    out.push((51230, |cx| {
        let output = cx.output();
        cx.each(Ty::Chunk, |chunk| reread(output, Ty::Chunk, chunk));
    }));
    out.push((51230, |cx| cx.rename_out(Ty::FluidName, |id| FLOWING.iter().find(|(old, _)| *old == namespaced(id)).map(|(_, new)| *new))));
    out.push((51250, |cx| {
        let input = cx.input();
        cx.each(Ty::DataComponents, |components| default_sounds(input, components));
    }));
}

fn move_noise_biomes(input: &Schema, chunk: &mut Tag) {
    let chunk_shape = input.ty(Ty::Chunk);
    if typed_value(input, chunk_shape, chunk, "sections").is_none() {
        return;
    }
    let Some(Shape::List(section_shape)) = field_shape(input, chunk_shape, "sections") else { return };
    let Some(Tag::List(sections)) = get_mut(chunk, "sections") else { return };
    for section in sections {
        let biomes = typed_value(input, section_shape, section, "biomes").is_some();
        let moved = remove(section, "biomes");
        if let Some(moved) = moved.filter(|_| biomes) {
            set(section, "noise_biomes", moved);
        }
    }
}

fn status_and_retrogen(chunk: &mut Tag) {
    rename_and_fix(chunk, "Status", "status", |status| match text(Some(&status)) {
        Some(name) if namespaced(name) == "minecraft:biomes" => string("minecraft:noise_biomes"),
        _ => status,
    });
    rename_field(chunk, "below_zero_retrogen", "retrogen");
    let status = namespaced(&as_string(get(chunk, "status"), "minecraft:empty"));
    let fix_biomes = !WITHOUT_BIOMES.contains(&status.as_str());
    if let Some(mut retrogen) = remove(chunk, "retrogen") {
        let target = namespaced(&as_string(get(&retrogen, "target_status"), "minecraft:empty"));
        let rerun = statuses_to_rerun(&status, &target, fix_biomes);
        if fix_biomes {
            set(chunk, "status", string("minecraft:noise_biomes"));
        }
        set(&mut retrogen, "statuses_to_rerun", Tag::List(rerun.into_iter().map(string).collect()));
        set(&mut retrogen, "has_below_zero_retrogen", boolean(true));
        set(chunk, "retrogen", retrogen);
    } else if fix_biomes {
        set(chunk, "status", string("minecraft:noise_biomes"));
        set(chunk, "retrogen", compound([("statuses_to_rerun", Tag::List(vec![string("minecraft:biomes")])), ("target_status", string(&status))]));
    }
}

fn statuses_to_rerun(status: &str, target: &str, with_biomes: bool) -> Vec<&'static str> {
    let mut rerun = Vec::new();
    let mut collect = false;
    for candidate in STATUSES {
        if collect || with_biomes && candidate == "minecraft:biomes" {
            rerun.push(candidate);
        }
        if candidate == target {
            break;
        }
        if candidate == status {
            collect = true;
        }
    }
    rerun
}

fn blending_data(chunk: &mut Tag) {
    remove(chunk, "blending_data");
    let overworld = get(chunk, "__context").and_then(|context| text(get(context, "dimension"))) == Some("minecraft:overworld");
    let Some(status) = get(chunk, "status").filter(|_| overworld) else { return };
    let skipped = |status: &str| SKIP_BLENDING.contains(&namespaced(status).as_str());
    let range = if !skipped(&as_string(Some(status), "empty")) {
        Some((-64, 384))
    } else {
        get(chunk, "retrogen")
            .filter(|retrogen| !skipped(&as_string(get(retrogen, "target_status"), "empty")))
            .map(|retrogen| if number_bool(get(retrogen, "has_below_zero_retrogen"), false) { (0, 256) } else { (-64, 384) })
    };
    if let Some((min_y, height)) = range {
        set(chunk, "blending_data", compound([("min_section", Tag::Int(min_y >> 4)), ("max_section", Tag::Int((min_y + height) >> 4))]));
    }
}

fn default_sounds(input: &Schema, components: &mut Tag) {
    let typed = typed_value(input, input.ty(Ty::DataComponents), components, "minecraft:equippable").is_some();
    if typed && let Some(equippable) = get_mut(components, "minecraft:equippable") {
        default_field(equippable, "equip_sound", "minecraft:item.armor.equip_generic");
        default_field(equippable, "shearing_sound", "minecraft:item.shears.snip");
    }
    if let Some(consumable) = get_mut(components, "minecraft:consumable") {
        default_field(consumable, "sound", "minecraft:entity.generic.eat");
    }
}

fn default_field(tag: &mut Tag, key: &str, value: &str) {
    if get(tag, key).is_none() {
        set(tag, key, string(value));
    }
}
