use calcite_brigadier::{BuiltIn, StringReader};
use calcite_nbt::{Compound, Tag};

use crate::fix::{Cx, FixFn};
use crate::fixes::v3818_items::componentize;
use crate::id::namespaced;
use crate::layout::Ty;
use crate::read::{reread, typed};
use crate::tag::{compound, get, list_of, number_int, remove, rename_and_fix, rename_field, set, string, text, update};

const PATTERN_IDS: [(&str, &str); 41] = [
    ("b", "minecraft:base"),
    ("bl", "minecraft:square_bottom_left"),
    ("br", "minecraft:square_bottom_right"),
    ("tl", "minecraft:square_top_left"),
    ("tr", "minecraft:square_top_right"),
    ("bs", "minecraft:stripe_bottom"),
    ("ts", "minecraft:stripe_top"),
    ("ls", "minecraft:stripe_left"),
    ("rs", "minecraft:stripe_right"),
    ("cs", "minecraft:stripe_center"),
    ("ms", "minecraft:stripe_middle"),
    ("drs", "minecraft:stripe_downright"),
    ("dls", "minecraft:stripe_downleft"),
    ("ss", "minecraft:small_stripes"),
    ("cr", "minecraft:cross"),
    ("sc", "minecraft:straight_cross"),
    ("bt", "minecraft:triangle_bottom"),
    ("tt", "minecraft:triangle_top"),
    ("bts", "minecraft:triangles_bottom"),
    ("tts", "minecraft:triangles_top"),
    ("ld", "minecraft:diagonal_left"),
    ("rd", "minecraft:diagonal_up_right"),
    ("lud", "minecraft:diagonal_up_left"),
    ("rud", "minecraft:diagonal_right"),
    ("mc", "minecraft:circle"),
    ("mr", "minecraft:rhombus"),
    ("vh", "minecraft:half_vertical"),
    ("hh", "minecraft:half_horizontal"),
    ("vhr", "minecraft:half_vertical_right"),
    ("hhb", "minecraft:half_horizontal_bottom"),
    ("bo", "minecraft:border"),
    ("cbo", "minecraft:curly_border"),
    ("gra", "minecraft:gradient"),
    ("gru", "minecraft:gradient_up"),
    ("bri", "minecraft:bricks"),
    ("glb", "minecraft:globe"),
    ("cre", "minecraft:creeper"),
    ("sku", "minecraft:skull"),
    ("flo", "minecraft:flower"),
    ("moj", "minecraft:mojang"),
    ("pig", "minecraft:piglin"),
];

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((38180, beehive_fields));
    out.push((38180, empty_hotbar_items));
    out.push((38181, |cx| cx.block_entity("minecraft:banner", banner_patterns)));
    out.push((38182, tipped_arrow_potion));
    out.push((38183, |cx| {
        let output = cx.output();
        cx.each(Ty::DataComponents, |components| reread(output, Ty::DataComponents, components));
    }));
    out.push((38184, |cx| {
        let output = cx.output();
        cx.each(Ty::Particle, |particle| {
            if let Tag::String(description) = particle {
                *particle = unflatten_particle(description);
            }
            reread(output, Ty::Particle, particle);
        });
    }));
    out.push((38185, componentize));
    out.push((38186, |cx| cx.entity("minecraft:area_effect_cloud", cloud_potion)));
}

pub fn dye_color_name(id: i32) -> &'static str {
    match id {
        1 => "orange",
        2 => "magenta",
        3 => "light_blue",
        4 => "yellow",
        5 => "lime",
        6 => "pink",
        7 => "gray",
        8 => "light_gray",
        9 => "cyan",
        10 => "purple",
        11 => "blue",
        12 => "brown",
        13 => "green",
        14 => "red",
        15 => "black",
        _ => "white",
    }
}

fn beehive_fields(cx: &mut Cx) {
    let input = cx.input();
    cx.block_entity("minecraft:beehive", |hive| {
        if let Some(Tag::List(bees)) = remove(hive, "Bees") {
            let bees = bees
                .into_iter()
                .map(|mut bee| {
                    let data = remove(&mut bee, "EntityData").filter(|data| typed(input, Ty::EntityTree, data));
                    rename_field(&mut bee, "TicksInHive", "ticks_in_hive");
                    rename_field(&mut bee, "MinOccupationTicks", "min_ticks_in_hive");
                    if let Some(data) = data {
                        set(&mut bee, "entity_data", data);
                    }
                    bee
                })
                .collect();
            set(hive, "bees", Tag::List(bees));
        }
    });
}

fn empty_hotbar_items(cx: &mut Cx) {
    cx.each(Ty::Hotbar, |hotbar| {
        let Tag::Compound(rows) = hotbar else { return };
        for row in rows.values_mut() {
            let Tag::List(stacks) = row else { continue };
            for stack in stacks {
                let air = text(get(stack, "id")).is_none_or(|id| id == "minecraft:air");
                if air || number_int(get(stack, "Count"), 0) <= 0 {
                    *stack = Tag::Compound(Compound::new());
                }
            }
        }
    });
}

fn banner_patterns(banner: &mut Tag) {
    rename_and_fix(banner, "Patterns", "patterns", |patterns| Tag::List(list_of(Some(&patterns)).into_iter().map(banner_layer).collect()));
}

fn banner_layer(mut layer: Tag) -> Tag {
    rename_and_fix(&mut layer, "Pattern", "pattern", |pattern| match &pattern {
        Tag::String(id) => string(PATTERN_IDS.iter().find(|(short, _)| short == id).map_or(id.as_str(), |(_, full)| full)),
        _ => pattern,
    });
    let color = dye_color_name(number_int(get(&layer, "Color"), 0));
    set(&mut layer, "color", string(color));
    remove(&mut layer, "Color");
    layer
}

fn tipped_arrow_potion(cx: &mut Cx) {
    let output = cx.output();
    cx.entity("minecraft:arrow", |arrow| {
        let moved = [("Potion", "Potion"), ("custom_potion_effects", "custom_potion_effects"), ("Color", "CustomPotionColor")];
        let values: Vec<(&str, Tag)> = moved.iter().filter_map(|&(from, to)| remove(arrow, from).map(|value| (to, value))).collect();
        if !values.is_empty() {
            update(arrow, "item", |mut stack| {
                let mut tag = get(&stack, "tag").cloned().unwrap_or_else(|| Tag::Compound(Compound::new()));
                for (key, value) in values {
                    set(&mut tag, key, value);
                }
                set(&mut stack, "tag", tag);
                stack
            });
        }
        reread(output, Ty::Entity, arrow);
    });
}

fn cloud_potion(cloud: &mut Tag) {
    let color = remove(cloud, "Color");
    let effects = remove(cloud, "effects");
    let potion = remove(cloud, "Potion");
    if color.is_none() && effects.is_none() && potion.is_none() {
        return;
    }
    let mut contents = Tag::Compound(Compound::new());
    for (key, value) in [("custom_color", color), ("custom_effects", effects), ("potion", potion)] {
        if let Some(value) = value {
            set(&mut contents, key, value);
        }
    }
    set(cloud, "potion_contents", contents);
}

fn unflatten_particle(description: &str) -> Tag {
    let (head, options) = match description.split_once(' ') {
        Some((head, options)) => (head, Some(options)),
        None => (description, None),
    };
    let id = namespaced(head);
    let mut result = compound([("type", string(&id))]);
    let Some(options) = options else { return result };
    match id.as_str() {
        "minecraft:item" => set(&mut result, "item", particle_item(options)),
        "minecraft:block" | "minecraft:block_marker" | "minecraft:falling_dust" | "minecraft:dust_pillar" => set(&mut result, "block_state", particle_block(options)),
        "minecraft:dust" => {
            if let Some(fields) = dust(options) {
                set_all(&mut result, fields);
            }
        }
        "minecraft:dust_color_transition" => {
            if let Some(fields) = dust_transition(options) {
                set_all(&mut result, fields);
            }
        }
        "minecraft:sculk_charge" => {
            if let Ok(roll) = StringReader::new(options).read_float::<BuiltIn>() {
                set(&mut result, "roll", Tag::from_float(roll));
            }
        }
        "minecraft:vibration" => {
            if let Some(fields) = vibration(options) {
                set_all(&mut result, fields);
            }
        }
        "minecraft:shriek" => {
            if let Ok(delay) = StringReader::new(options).read_int::<BuiltIn>() {
                set(&mut result, "delay", Tag::Int(delay));
            }
        }
        _ => {}
    }
    result
}

fn set_all(target: &mut Tag, fields: Vec<(&str, Tag)>) {
    for (key, value) in fields {
        set(target, key, value);
    }
}

fn particle_item(options: &str) -> Tag {
    let mut stack = compound([("Count", Tag::Int(1))]);
    let id = options.find('{').map_or(options, |at| &options[..at]);
    set(&mut stack, "id", string(id));
    stack
}

fn particle_block(options: &str) -> Tag {
    let mut state = Tag::Compound(Compound::new());
    match options.find('[') {
        None => set(&mut state, "Name", string(&namespaced(options))),
        Some(at) => {
            set(&mut state, "Name", string(&namespaced(&options[..at])));
            let properties = block_properties(&options[at..]).unwrap_or_default();
            if !properties.is_empty() {
                set(&mut state, "Properties", Tag::Compound(properties));
            }
        }
    }
    state
}

fn block_properties(text: &str) -> Option<Compound> {
    let mut properties = Compound::new();
    let mut reader = StringReader::new(text);
    reader.expect::<BuiltIn>('[').ok()?;
    reader.skip_whitespace();
    while reader.can_read() && reader.peek() != Some(']') {
        reader.skip_whitespace();
        let key = reader.read_string::<BuiltIn>().ok()?;
        reader.skip_whitespace();
        reader.expect::<BuiltIn>('=').ok()?;
        reader.skip_whitespace();
        let value = reader.read_string::<BuiltIn>().ok()?;
        reader.skip_whitespace();
        properties.insert(key, Tag::String(value));
        if reader.can_read() {
            if reader.peek() != Some(',') {
                break;
            }
            reader.skip();
        }
    }
    reader.expect::<BuiltIn>(']').ok()?;
    Some(properties)
}

fn vector(reader: &mut StringReader) -> Option<Tag> {
    let x = reader.read_float::<BuiltIn>().ok()?;
    reader.expect::<BuiltIn>(' ').ok()?;
    let y = reader.read_float::<BuiltIn>().ok()?;
    reader.expect::<BuiltIn>(' ').ok()?;
    let z = reader.read_float::<BuiltIn>().ok()?;
    Some(Tag::List(vec![Tag::from_float(x), Tag::from_float(y), Tag::from_float(z)]))
}

fn dust(options: &str) -> Option<Vec<(&'static str, Tag)>> {
    let mut reader = StringReader::new(options);
    let color = vector(&mut reader)?;
    reader.expect::<BuiltIn>(' ').ok()?;
    let scale = reader.read_float::<BuiltIn>().ok()?;
    Some(vec![("color", color), ("scale", Tag::from_float(scale))])
}

fn dust_transition(options: &str) -> Option<Vec<(&'static str, Tag)>> {
    let mut reader = StringReader::new(options);
    let from = vector(&mut reader)?;
    reader.expect::<BuiltIn>(' ').ok()?;
    let scale = reader.read_float::<BuiltIn>().ok()?;
    reader.expect::<BuiltIn>(' ').ok()?;
    let to = vector(&mut reader)?;
    Some(vec![("from_color", from), ("to_color", to), ("scale", Tag::from_float(scale))])
}

fn vibration(options: &str) -> Option<Vec<(&'static str, Tag)>> {
    let mut reader = StringReader::new(options);
    let mut position = [0.0f32; 3];
    for (index, axis) in position.iter_mut().enumerate() {
        if index > 0 {
            reader.expect::<BuiltIn>(' ').ok()?;
        }
        *axis = reader.read_double::<BuiltIn>().ok()? as f32;
    }
    reader.expect::<BuiltIn>(' ').ok()?;
    let ticks = reader.read_int::<BuiltIn>().ok()?;
    let pos = Tag::IntArray(position.iter().map(|&axis| calcite_java::mth::floor(f64::from(axis))).collect());
    let destination = compound([("type", string("minecraft:block")), ("pos", pos)]);
    Some(vec![("destination", destination), ("arrival_in_ticks", Tag::Int(ticks))])
}
