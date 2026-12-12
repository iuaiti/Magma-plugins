#![forbid(unsafe_code)]
#![deny(clippy::all)]
//! Parsers for frozen byte/string fields. Every boundary is checked; no opaque
//! string is accepted as a stand-in for an entire named scalar packet.
use super::super::wire::*;
use calcite_protocol::Reader;

pub(super) fn component_value(r: &mut R) -> Result<()> {
    let start = r.bytes;
    let id = r.vi()?;
    registry_name("minecraft:data_component_type", id)?;
    let mut bytes = vec![1, 0];
    bytes.extend_from_slice(start);
    let mut reader = Reader::new(&bytes);
    let patch = calcite_items::ItemStack::read_wire_patch(&mut reader)
        .map_err(|e| format!("invalid component: {e:?}"))?;
    let used = bytes.len() - reader.remaining() - 2;
    ensure(patch.0.len() == 1, "invalid component patch")?;
    let canonical = calcite_items::wire_patch_bytes(&patch);
    ensure(
        canonical.get(2..) == start.get(..used),
        "noncanonical component",
    )?;
    r.take(used - (start.len() - r.bytes.len()))?;
    Ok(())
}
fn template(r: &mut R) -> Result<()> {
    let id = r.vi()?;
    registry_name("minecraft:item", id)?;
    ensure(r.vi()? > 0, "invalid template count")?;
    let start = r.bytes;
    let mut reader = Reader::new(start);
    let patch = calcite_items::ItemStack::read_wire_patch(&mut reader)
        .map_err(|e| format!("invalid item template: {e:?}"))?;
    let used = start.len() - reader.remaining();
    ensure(
        calcite_items::wire_patch_bytes(&patch) == start[..used],
        "noncanonical item template",
    )?;
    r.take(used)?;
    Ok(())
}
fn holder_set(r: &mut R, registry: &str) -> Result<()> {
    let count = r.vi()?;
    ensure(count >= 0, "negative holder set")?;
    if count == 0 {
        r.id()?;
    } else {
        ensure(
            (count - 1) as usize <= r.bytes.len(),
            "holder count exceeds bytes",
        )?;
        for _ in 1..count {
            let id = r.vi()?;
            registry_name(registry, id)?;
        }
    }
    Ok(())
}
fn slot(r: &mut R, depth: usize) -> Result<()> {
    ensure(depth <= 64, "recipe display nesting exceeds 64")?;
    let id = r.vi()?;
    let name = registry_name("minecraft:slot_display", id)?;
    match name.as_str() {
        "minecraft:empty" | "minecraft:any_fuel" => {}
        "minecraft:with_any_potion" => slot(r, depth + 1)?,
        "minecraft:only_with_component" => {
            slot(r, depth + 1)?;
            let id = r.vi()?;
            registry_name("minecraft:data_component_type", id)?;
        }
        "minecraft:item" => {
            let id = r.vi()?;
            registry_name("minecraft:item", id)?;
        }
        "minecraft:item_stack" => template(r)?,
        "minecraft:tag" => holder_set(r, "minecraft:item")?,
        "minecraft:dyed" => {
            slot(r, depth + 1)?;
            slot(r, depth + 1)?;
        }
        "minecraft:smithing_trim" => {
            slot(r, depth + 1)?;
            slot(r, depth + 1)?;
            let start = r.bytes;
            let mut reader = Reader::new(start);
            let value = calcite_items::read_trim_pattern(&mut reader)
                .map_err(|_| "invalid trim pattern")?;
            let used = start.len() - reader.remaining();
            let mut canonical = Vec::new();
            calcite_items::write_trim_pattern(&value, &mut canonical);
            ensure(canonical == start[..used], "noncanonical trim pattern")?;
            r.take(used)?;
        }
        "minecraft:composite" => {
            let n = r.len(1)?;
            for _ in 0..n {
                slot(r, depth + 1)?;
            }
        }
        _ => return Err("unknown slot display".to_owned()),
    }
    Ok(())
}
fn slots(r: &mut R) -> Result<usize> {
    let n = r.len(1)?;
    for _ in 0..n {
        slot(r, 0)?;
    }
    Ok(n)
}
pub(super) fn recipe_display(r: &mut R) -> Result<()> {
    let id = r.vi()?;
    let name = registry_name("minecraft:recipe_display", id)?;
    match name.as_str() {
        "minecraft:crafting_shapeless" => {
            slots(r)?;
            slot(r, 0)?;
            slot(r, 0)?;
        }
        "minecraft:crafting_shaped" => {
            let w = r.vi()?;
            let h = r.vi()?;
            ensure(
                (1..=3).contains(&w) && (1..=3).contains(&h),
                "invalid crafting shape",
            )?;
            ensure(
                slots(r)? == (w * h) as usize,
                "wrong shaped ingredient count",
            )?;
            slot(r, 0)?;
            slot(r, 0)?;
        }
        "minecraft:furnace" => {
            for _ in 0..4 {
                slot(r, 0)?;
            }
            r.vi()?;
            r.f32()?;
        }
        "minecraft:stonecutter" => {
            for _ in 0..3 {
                slot(r, 0)?;
            }
        }
        "minecraft:smithing" => {
            for _ in 0..5 {
                slot(r, 0)?;
            }
        }
        _ => return Err("unknown recipe display".to_owned()),
    }
    Ok(())
}
pub(super) fn recipes(r: &mut R) -> Result<()> {
    let n = r.len(2)?;
    for _ in 0..n {
        r.id()?;
        let n = r.len(1)?;
        for _ in 0..n {
            let id = r.vi()?;
            registry_name("minecraft:item", id)?;
        }
    }
    let n = r.len(2)?;
    for _ in 0..n {
        holder_set(r, "minecraft:item")?;
        slot(r, 0)?;
    }
    Ok(())
}
pub(super) fn advancement(r: &mut R) -> Result<()> {
    r.id()?;
    r.optional(R::id)?;
    if r.boolean()? {
        r.component()?;
        r.component()?;
        template(r)?;
        ensure((0..3).contains(&r.vi()?), "invalid advancement frame")?;
        let flags = r.i32()?;
        ensure(flags & !7 == 0, "invalid advancement display flags")?;
        if flags & 1 != 0 {
            r.id()?;
        }
    }
    let n = r.len(1)?;
    for _ in 0..n {
        let n = r.len(1)?;
        for _ in 0..n {
            r.string()?;
        }
    }
    r.boolean()?;
    r.f32()?;
    r.f32()?;
    Ok(())
}
pub(super) fn particle(r: &mut R) -> Result<()> {
    let id = r.vi()?;
    particle_options(r, id)
}
pub(super) fn particle_options(r: &mut R, id: i32) -> Result<()> {
    let name = registry_name("minecraft:particle_type", id)?;
    match name.as_str() {
        "minecraft:block"
        | "minecraft:block_marker"
        | "minecraft:falling_dust"
        | "minecraft:dust_pillar"
        | "minecraft:block_crumble" => {
            let id = r.vi()?;
            ensure(
                u16::try_from(id)
                    .ok()
                    .and_then(calcite_data::BlockState::from_id)
                    .is_some(),
                "invalid particle block state",
            )?;
        }
        "minecraft:dust" => {
            r.i32()?;
            let scale = r.f32()?;
            ensure((0.01..=4.0).contains(&scale), "invalid dust scale")?;
        }
        "minecraft:dust_color_transition" => {
            r.i32()?;
            r.i32()?;
            let scale = r.f32()?;
            ensure((0.01..=4.0).contains(&scale), "invalid dust scale")?;
        }
        "minecraft:effect" | "minecraft:instant_effect" => {
            r.i32()?;
            r.f32()?;
        }
        "minecraft:entity_effect" | "minecraft:tinted_leaves" | "minecraft:flash" => {
            r.i32()?;
        }
        "minecraft:dragon_breath" | "minecraft:sculk_charge" => {
            r.f32()?;
        }
        "minecraft:shriek" => {
            r.vi()?;
        }
        "minecraft:geyser" | "minecraft:geyser_plume" => {
            ensure(r.i32()? > 0, "invalid geyser height")?;
        }
        "minecraft:geyser_base" | "minecraft:geyser_poof" => {
            ensure(r.i32()? > 0, "invalid geyser height")?;
            r.f32()?;
        }
        "minecraft:bubble_column_up" => {
            ensure((0.0..=1.0).contains(&r.f32()?), "invalid bubble chance")?;
        }
        "minecraft:current_down" => {
            ensure(r.f32()? >= 0.0, "invalid current radius")?;
        }
        "minecraft:item" => template(r)?,
        "minecraft:trail" => {
            r.vec3()?;
            r.i32()?;
            ensure(r.vi()? > 0, "invalid trail duration")?;
        }
        "minecraft:vibration" => {
            let id = r.vi()?;
            let kind = registry_name("minecraft:position_source_type", id)?;
            match kind.as_str() {
                "minecraft:block" => {
                    r.pos()?;
                }
                "minecraft:entity" => {
                    r.uuid()?;
                    r.f32()?;
                }
                _ => return Err("invalid vibration position source".to_owned()),
            };
            r.vi()?;
        }
        _ => {}
    }
    Ok(())
}
fn checked_enum(r: &mut R, max: i32) -> Result<()> {
    ensure((0..max).contains(&r.vi()?), "invalid metadata enum")
}
fn profile(r: &mut R) -> Result<()> {
    if r.boolean()? {
        r.uuid()?;
        r.utf(16)?;
    } else {
        r.optional(|r| r.utf(16))?;
        r.optional(R::uuid)?;
    }
    let n = r.len(3)?;
    for _ in 0..n {
        r.utf(64)?;
        r.string()?;
        r.optional(R::string)?;
    }
    for _ in 0..3 {
        r.optional(R::id)?;
    }
    r.optional(R::boolean)?;
    Ok(())
}
pub(super) fn metadata(r: &mut R) -> Result<()> {
    let mut seen = [false; 255];
    loop {
        let index = r.u8()?;
        if index == 255 {
            return Ok(());
        }
        ensure(!seen[index as usize], "duplicate metadata index")?;
        seen[index as usize] = true;
        // 26.4 registration order, verified against EntityDataSerializers.
        match r.vi()? {
            0 => {
                r.u8()?;
            }
            1 => {
                r.vi()?;
            }
            2 => {
                r.vl()?;
            }
            3 => {
                r.f32()?;
            }
            4 => {
                r.string()?;
            }
            5 => {
                r.component()?;
            }
            6 => {
                r.optional(R::component)?;
            }
            7 => {
                r.item()?;
            }
            8 => {
                r.boolean()?;
            }
            9 | 40 => {
                for _ in 0..3 {
                    r.f32()?;
                }
            }
            10 => {
                r.pos()?;
            }
            11 => {
                r.optional(R::pos)?;
            }
            12 => checked_enum(r, 6)?,
            13 => {
                r.optional(R::uuid)?;
            }
            14 => {
                let id = r.vi()?;
                ensure(
                    u16::try_from(id)
                        .ok()
                        .and_then(calcite_data::BlockState::from_id)
                        .is_some(),
                    "invalid metadata block state",
                )?;
            }
            15 => {
                let id = r.vi()?;
                ensure(
                    id >= 0
                        && (id == 0
                            || u16::try_from(id - 1)
                                .ok()
                                .and_then(calcite_data::BlockState::from_id)
                                .is_some()),
                    "invalid optional block state",
                )?;
            }
            16 => particle(r)?,
            17 => {
                let n = r.len(1)?;
                for _ in 0..n {
                    particle(r)?;
                }
            }
            18 => {
                for registry in ["minecraft:villager_type", "minecraft:villager_profession"] {
                    let id = r.vi()?;
                    registry_name(registry, id)?;
                }
                ensure((1..=5).contains(&r.vi()?), "invalid villager level")?;
            }
            19 => {
                ensure(r.vi()? >= 0, "invalid optional unsigned int")?;
            }
            20 => checked_enum(r, 19)?,
            21..=33 => {
                let id = r.vi()?;
                ensure(id >= 0, "negative metadata variant")?;
            }
            34 => {
                r.optional(|r| {
                    r.id()?;
                    r.pos()?;
                    Ok(())
                })?;
            }
            35 => {
                let holder = r.vi()?;
                ensure(
                    holder > 0,
                    "inline painting variant requires unsupported network holder codec",
                )?;
            }
            36 => checked_enum(r, 7)?,
            37 => checked_enum(r, 3)?,
            38 => checked_enum(r, 3)?,
            39 => checked_enum(r, 4)?,
            41 => {
                for _ in 0..4 {
                    r.f32()?;
                }
            }
            42 => profile(r)?,
            43 => checked_enum(r, 2)?,
            44 => checked_enum(r, 16)?,
            _ => return Err("unknown metadata serializer".to_owned()),
        }
    }
}
fn optional_pos(r: &mut R) -> Result<()> {
    r.optional(R::pos)?;
    Ok(())
}
fn positions(r: &mut R) -> Result<()> {
    let n = r.len(8)?;
    for _ in 0..n {
        r.pos()?;
    }
    Ok(())
}
fn strings(r: &mut R) -> Result<()> {
    let n = r.len(1)?;
    for _ in 0..n {
        r.string()?;
    }
    Ok(())
}
fn debug_node(r: &mut R) -> Result<()> {
    for _ in 0..3 {
        r.i32()?;
    }
    r.f32()?;
    r.f32()?;
    r.boolean()?;
    r.vi()?;
    r.f32()?;
    Ok(())
}
pub(super) fn debug(r: &mut R, name: &str) -> Result<()> {
    match name {
        "minecraft:dedicated_server_tick_time" => {
            r.vi()?;
        }
        "minecraft:bee_hives" => {
            for _ in 0..3 {
                r.vi()?;
            }
            r.boolean()?;
        }
        "minecraft:bees" => {
            optional_pos(r)?;
            optional_pos(r)?;
            r.vi()?;
            positions(r)?;
        }
        "minecraft:brains" => {
            r.string()?;
            r.string()?;
            r.i32()?;
            r.f32()?;
            r.f32()?;
            r.string()?;
            r.boolean()?;
            r.i32()?;
            for _ in 0..4 {
                strings(r)?;
            }
            positions(r)?;
            positions(r)?;
        }
        "minecraft:breezes" => {
            r.optional(R::vi)?;
            optional_pos(r)?;
        }
        "minecraft:goal_selectors" => {
            let n = r.len(3)?;
            for _ in 0..n {
                r.vi()?;
                r.boolean()?;
                r.string()?;
            }
        }
        "minecraft:entity_paths" => {
            r.boolean()?;
            r.i32()?;
            r.pos()?;
            for _ in 0..4 {
                let n = r.len(26)?;
                for _ in 0..n {
                    debug_node(r)?;
                }
            }
            r.f32()?;
            r.vi()?;
        }
        "minecraft:entity_block_intersections"
        | "minecraft:raids"
        | "minecraft:village_sections" => positions(r)?,
        "minecraft:pois" => {
            r.pos()?;
            r.vi()?;
            r.vi()?;
        }
        "minecraft:redstone_wire_orientations" => {
            r.vi()?;
        }
        "minecraft:structures" => {
            let n = r.len(17)?;
            for _ in 0..n {
                r.pos()?;
                r.pos()?;
                let n = r.len(17)?;
                for _ in 0..n {
                    r.pos()?;
                    r.pos()?;
                    r.boolean()?;
                }
            }
        }
        "minecraft:game_event_listeners" => {
            r.pos()?;
            r.vi()?;
        }
        "minecraft:neighbor_updates" => {
            r.pos()?;
        }
        "minecraft:game_events" => {
            r.vi()?;
            r.vec3()?;
        }
        _ => return Err("unknown debug subscription".to_owned()),
    }
    r.finish()
}
