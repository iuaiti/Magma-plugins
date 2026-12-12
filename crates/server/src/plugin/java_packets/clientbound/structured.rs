#![forbid(unsafe_code)]
#![deny(clippy::all)]

use super::{v26_4, wire::*, wit};
use calcite_protocol::{PacketWriter, Reader};
#[path = "commands.rs"]
mod commands;
#[path = "opaque.rs"]
mod opaque;
pub(super) use commands::{commands_read, commands_write};

pub(super) fn resource_pack_write(w: &mut PacketWriter, p: &wit::CAddResourcePack) -> Result<()> {
    uuid(w, &p.uuid);
    text(w, &p.url)?;
    w.utf(&p.hash, 40)
        .map_err(|e| format!("invalid resource-pack hash: {e:?}"))?
        .bool(p.forced);
    optional(w, p.prompt_message.as_ref(), |w, s| component(w, s))
}
pub(super) fn resource_pack_read(r: &mut R) -> Result<wit::CAddResourcePack> {
    Ok(wit::CAddResourcePack {
        uuid: r.uuid()?,
        url: r.string()?,
        hash: r.utf(40)?,
        forced: r.boolean()?,
        prompt_message: r.optional(R::component)?,
    })
}
pub(super) fn stats_write(w: &mut PacketWriter, p: &wit::CAwardStats) -> Result<()> {
    count(w, p.stats.len())?;
    for s in &p.stats {
        ensure(
            (0..9).contains(&s.category_id) && s.statistic_id >= 0,
            "invalid statistic",
        )?;
        w.varint(s.category_id)
            .varint(s.statistic_id)
            .varint(s.value);
    }
    Ok(())
}
pub(super) fn stats_read(r: &mut R) -> Result<wit::CAwardStats> {
    Ok(wit::CAwardStats {
        stats: r.list(3, |r| {
            Ok(wit::Statistic {
                category_id: r.vi()?,
                statistic_id: r.vi()?,
                value: r.vi()?,
            })
        })?,
    })
}
fn boss_style(w: &mut PacketWriter, color: i32, division: i32) -> Result<()> {
    ensure(
        (0..7).contains(&color) && (0..5).contains(&division),
        "invalid boss style",
    )?;
    w.varint(color).varint(division);
    Ok(())
}
fn boss_flags(w: &mut PacketWriter, flags: u8) -> Result<()> {
    ensure(flags & !7 == 0, "invalid boss flags")?;
    w.u8(flags);
    Ok(())
}
pub(super) fn boss_write(w: &mut PacketWriter, p: &wit::CBossEvent) -> Result<()> {
    uuid(w, &p.uuid);
    match &p.action {
        wit::BosseventAction::Add(p) => {
            w.varint(0);
            component(w, &p.title)?;
            w.f32(p.health);
            boss_style(w, p.color, p.division)?;
            boss_flags(w, p.flags)?;
        }
        wit::BosseventAction::Remove => {
            w.varint(1);
        }
        wit::BosseventAction::UpdateHealth(v) => {
            w.varint(2).f32(*v);
        }
        wit::BosseventAction::UpdateTile(v) => {
            w.varint(3);
            component(w, v)?;
        }
        wit::BosseventAction::UpdateStyle(p) => {
            w.varint(4);
            boss_style(w, p.color, p.dividers)?;
        }
        wit::BosseventAction::UpdateFlags(v) => {
            w.varint(5);
            boss_flags(w, *v)?;
        }
    }
    Ok(())
}
pub(super) fn boss_read(r: &mut R) -> Result<wit::CBossEvent> {
    let uuid = r.uuid()?;
    let action = match r.vi()? {
        0 => wit::BosseventAction::Add(wit::BosseventActionAdd {
            title: r.component()?,
            health: r.f32()?,
            color: r.vi()?,
            division: r.vi()?,
            flags: r.u8()?,
        }),
        1 => wit::BosseventAction::Remove,
        2 => wit::BosseventAction::UpdateHealth(r.f32()?),
        3 => wit::BosseventAction::UpdateTile(r.component()?),
        4 => wit::BosseventAction::UpdateStyle(wit::BosseventActionUpdateStyle {
            color: r.vi()?,
            dividers: r.vi()?,
        }),
        5 => wit::BosseventAction::UpdateFlags(r.u8()?),
        _ => return Err("invalid boss action".to_owned()),
    };
    Ok(wit::CBossEvent { uuid, action })
}
pub(super) fn biomes_write(w: &mut PacketWriter, p: &wit::CChunksBiomes) -> Result<()> {
    count(w, p.chunks.len())?;
    for c in &p.chunks {
        w.i64(i64::from(c.chunk_x as u32) | (i64::from(c.chunk_z) << 32));
        blob(w, &c.data)?;
    }
    Ok(())
}
pub(super) fn biomes_read(r: &mut R) -> Result<wit::CChunksBiomes> {
    Ok(wit::CChunksBiomes {
        chunks: r.list(9, |r| {
            let n = r.i64()?;
            Ok(wit::ChunkBiomeEntry {
                chunk_x: n as i32,
                chunk_z: (n >> 32) as i32,
                data: r.blob()?,
            })
        })?,
    })
}
pub(super) fn suggestions_write(w: &mut PacketWriter, p: &wit::CCommandSuggestions) -> Result<()> {
    ensure(p.start >= 0 && p.length >= 0, "negative suggestion range")?;
    w.varint(p.id).varint(p.start).varint(p.length);
    count(w, p.matches.len())?;
    for p in &p.matches {
        text(w, &p.suggestion)?;
        optional(w, p.tooltip.as_ref(), |w, s| component(w, s))?;
    }
    Ok(())
}
pub(super) fn suggestions_read(r: &mut R) -> Result<wit::CCommandSuggestions> {
    Ok(wit::CCommandSuggestions {
        id: r.vi()?,
        start: r.vi()?,
        length: r.vi()?,
        matches: r.list(2, |r| {
            Ok(wit::CommandSuggestion {
                suggestion: r.string()?,
                tooltip: r.optional(R::component)?,
            })
        })?,
    })
}
pub(super) fn completions_write(
    w: &mut PacketWriter,
    p: &wit::CCustomChatCompletions,
) -> Result<()> {
    ensure((0..3).contains(&p.action), "invalid completion action")?;
    w.varint(p.action);
    count(w, p.entries.len())?;
    for s in &p.entries {
        text(w, s)?;
    }
    Ok(())
}
pub(super) fn completions_read(r: &mut R) -> Result<wit::CCustomChatCompletions> {
    Ok(wit::CCustomChatCompletions {
        action: r.vi()?,
        entries: r.list(1, R::string)?,
    })
}
pub(super) fn details_write(w: &mut PacketWriter, p: &wit::CPlayCustomReportDetails) -> Result<()> {
    count(w, p.details.len())?;
    for (k, v) in &p.details {
        w.utf(k, 128).map_err(|_| "report key too long")?;
        w.utf(v, 4096).map_err(|_| "report value too long")?;
    }
    Ok(())
}
pub(super) fn details_read(r: &mut R) -> Result<wit::CPlayCustomReportDetails> {
    Ok(wit::CPlayCustomReportDetails {
        details: r.list(2, |r| Ok((r.utf(128)?, r.utf(4096)?)))?,
    })
}
pub(super) fn damage_write(w: &mut PacketWriter, p: &wit::CDamageEvent) -> Result<()> {
    ensure(
        p.source_type_id >= 0 && p.source_cause_id >= 0 && p.source_direct_id >= 0,
        "invalid damage IDs",
    )?;
    w.varint(p.entity_id)
        .varint(p.source_type_id)
        .varint(p.source_cause_id)
        .varint(p.source_direct_id);
    optional(w, p.source_position.as_ref(), |w, v| {
        vec3(w, *v);
        Ok(())
    })
}
pub(super) fn damage_read(r: &mut R) -> Result<wit::CDamageEvent> {
    Ok(wit::CDamageEvent {
        entity_id: r.vi()?,
        source_type_id: r.vi()?,
        source_cause_id: r.vi()?,
        source_direct_id: r.vi()?,
        source_position: r.optional(R::vec3)?,
    })
}
fn debug_name_write(w: &mut PacketWriter, name: &str) -> Result<()> {
    w.varint(registry_id("minecraft:debug_subscription", name)?);
    Ok(())
}
fn debug_name_read(r: &mut R) -> Result<String> {
    let id = r.vi()?;
    registry_name("minecraft:debug_subscription", id)
}
fn debug_value_write(w: &mut PacketWriter, name: &str, value: &str) -> Result<()> {
    debug_name_write(w, name)?;
    w.bool(value != "absent");
    if value != "absent" {
        w.bytes(&raw(value)?);
    }
    Ok(())
}
fn debug_value_read(r: &mut R) -> Result<(String, String)> {
    let name = debug_name_read(r)?;
    let value = if r.boolean()? {
        raw_text(&r.rest())
    } else {
        "absent".to_owned()
    };
    Ok((name, value))
}
pub(super) fn debug_block_write(w: &mut PacketWriter, p: &wit::CDebugBlockValue) -> Result<()> {
    pos(w, p.pos)?;
    debug_value_write(w, &p.name, &p.value)
}
pub(super) fn debug_block_read(r: &mut R) -> Result<wit::CDebugBlockValue> {
    let pos = r.pos()?;
    let (name, value) = debug_value_read(r)?;
    Ok(wit::CDebugBlockValue { pos, name, value })
}
pub(super) fn debug_chunk_write(w: &mut PacketWriter, p: &wit::CDebugChunkValue) -> Result<()> {
    let (x, z) = p.chunk_pos;
    ensure(
        x.is_finite()
            && z.is_finite()
            && x.fract() == 0.0
            && z.fract() == 0.0
            && (i32::MIN as f64..=i32::MAX as f64).contains(&x)
            && (i32::MIN as f64..=i32::MAX as f64).contains(&z),
        "invalid debug chunk position",
    )?;
    w.i64(i64::from(x as i32 as u32) | (i64::from(z as i32) << 32));
    debug_value_write(w, &p.name, &p.value)
}
pub(super) fn debug_chunk_read(r: &mut R) -> Result<wit::CDebugChunkValue> {
    let n = r.i64()?;
    let (name, value) = debug_value_read(r)?;
    Ok(wit::CDebugChunkValue {
        chunk_pos: (f64::from(n as i32), f64::from((n >> 32) as i32)),
        name,
        value,
    })
}
pub(super) fn debug_entity_write(w: &mut PacketWriter, p: &wit::CDebugEntityValue) -> Result<()> {
    w.varint(p.entity_id);
    debug_value_write(w, &p.name, &p.value)
}
pub(super) fn debug_entity_read(r: &mut R) -> Result<wit::CDebugEntityValue> {
    let entity_id = r.vi()?;
    let (name, value) = debug_value_read(r)?;
    Ok(wit::CDebugEntityValue {
        entity_id,
        name,
        value,
    })
}
pub(super) fn debug_event_write(w: &mut PacketWriter, p: &wit::CDebugEvent) -> Result<()> {
    debug_name_write(w, &p.name)?;
    w.bytes(&p.data);
    Ok(())
}
pub(super) fn debug_event_read(r: &mut R) -> Result<wit::CDebugEvent> {
    Ok(wit::CDebugEvent {
        name: debug_name_read(r)?,
        data: r.rest(),
    })
}
pub(super) fn debug_sample_write(w: &mut PacketWriter, p: &wit::CDebugSample) -> Result<()> {
    ensure(p.sample_type == 0, "invalid debug sample type")?;
    count(w, p.sample.len())?;
    for n in &p.sample {
        w.i64(*n);
    }
    w.varint(p.sample_type);
    Ok(())
}
pub(super) fn debug_sample_read(r: &mut R) -> Result<wit::CDebugSample> {
    Ok(wit::CDebugSample {
        sample: r.list(8, R::i64)?,
        sample_type: r.vi()?,
    })
}
pub(super) fn metadata_write(w: &mut PacketWriter, p: &wit::CSetEntityMetadata) -> Result<()> {
    let mut r = R::new(&p.metadata);
    opaque::metadata(&mut r)?;
    r.finish()?;
    w.varint(p.entity_id).bytes(&p.metadata);
    Ok(())
}
pub(super) fn metadata_read(r: &mut R) -> Result<wit::CSetEntityMetadata> {
    let entity_id = r.vi()?;
    let start = r.bytes;
    opaque::metadata(r)?;
    let metadata = start[..start.len() - r.bytes.len()].to_vec();
    Ok(wit::CSetEntityMetadata {
        entity_id,
        metadata,
    })
}
pub(super) fn entity_sound_write(w: &mut PacketWriter, p: &wit::CEntitySoundEffect) -> Result<()> {
    ensure(
        (0..10).contains(&p.sound_category),
        "invalid sound category",
    )?;
    v26_4::sound_write(w, &p.sound_event)?;
    w.varint(p.sound_category)
        .varint(p.entity_id)
        .f32(p.volume)
        .f32(p.pitch)
        .i64(p.seed);
    Ok(())
}
pub(super) fn entity_sound_read(r: &mut R) -> Result<wit::CEntitySoundEffect> {
    Ok(wit::CEntitySoundEffect {
        sound_event: v26_4::sound_read(r)?,
        sound_category: r.vi()?,
        entity_id: r.vi()?,
        volume: r.f32()?,
        pitch: r.f32()?,
        seed: r.i64()?,
    })
}
pub(super) fn light_write(w: &mut PacketWriter, p: &wit::CLightUpdate) -> Result<()> {
    w.varint(p.chunk_x).varint(p.chunk_z);
    v26_4::light_write(w, &p.light_data)
}
pub(super) fn light_read(r: &mut R) -> Result<wit::CLightUpdate> {
    Ok(wit::CLightUpdate {
        chunk_x: r.vi()?,
        chunk_z: r.vi()?,
        light_data: v26_4::light_read(r)?,
    })
}
pub(super) fn login_write(w: &mut PacketWriter, p: &wit::CLogin) -> Result<()> {
    w.i32(p.entity_id).bool(p.is_hardcore);
    count(w, p.dimension_names.len())?;
    for d in &p.dimension_names {
        identifier(w, d)?;
    }
    w.varint(p.max_players)
        .varint(p.view_distance)
        .varint(p.simulated_distance)
        .bool(p.reduced_debug_info)
        .bool(p.enabled_respawn_screen)
        .bool(p.limited_crafting);
    v26_4::spawn_write(w, &p.spawn_data)?;
    w.bool(p.online_mode).bool(p.enforce_secure_chat);
    Ok(())
}
pub(super) fn login_read(r: &mut R) -> Result<wit::CLogin> {
    Ok(wit::CLogin {
        entity_id: r.i32()?,
        is_hardcore: r.boolean()?,
        dimension_names: r.list(1, R::id)?,
        max_players: r.vi()?,
        view_distance: r.vi()?,
        simulated_distance: r.vi()?,
        reduced_debug_info: r.boolean()?,
        enabled_respawn_screen: r.boolean()?,
        limited_crafting: r.boolean()?,
        spawn_data: v26_4::spawn_read(r)?,
        online_mode: r.boolean()?,
        enforce_secure_chat: r.boolean()?,
    })
}
pub(super) fn map_write(w: &mut PacketWriter, p: &wit::CMapItemData) -> Result<()> {
    ensure(!p.tracking_position, "26.4 omits tracking-position")?;
    ensure(p.scale <= 4, "invalid map scale")?;
    w.varint(p.map_id).u8(p.scale).bool(p.locked);
    optional(w, p.icons.as_ref(), |w, icons| {
        count(w, icons.len())?;
        for p in icons {
            ensure(
                (0..256).contains(&p.icon_type) && p.direction < 16,
                "invalid map icon",
            )?;
            w.varint(p.icon_type).u8(p.x).u8(p.z).u8(p.direction);
            optional(w, p.display_name.as_ref(), |w, s| component(w, s))?;
        }
        Ok(())
    })?;
    if let Some(p) = &p.data {
        ensure(
            p.columns > 0
                && p.rows > 0
                && usize::from(p.columns) * usize::from(p.rows) == p.data.len()
                && u16::from(p.columns) + u16::from(p.x) <= 128
                && u16::from(p.rows) + u16::from(p.z) <= 128,
            "invalid map patch",
        )?;
        w.u8(p.columns).u8(p.rows).u8(p.x).u8(p.z);
        blob(w, &p.data)?;
    } else {
        w.u8(0);
    }
    Ok(())
}
pub(super) fn map_read(r: &mut R) -> Result<wit::CMapItemData> {
    let map_id = r.vi()?;
    let scale = r.u8()?;
    let locked = r.boolean()?;
    let icons = r.optional(|r| {
        r.list(5, |r| {
            Ok(wit::MapIcon {
                icon_type: r.vi()?,
                x: r.u8()?,
                z: r.u8()?,
                direction: r.u8()?,
                display_name: r.optional(R::component)?,
            })
        })
    })?;
    let columns = r.u8()?;
    let data = if columns == 0 {
        None
    } else {
        Some(wit::MapPatch {
            columns,
            rows: r.u8()?,
            x: r.u8()?,
            z: r.u8()?,
            data: r.blob()?,
        })
    };
    Ok(wit::CMapItemData {
        map_id,
        scale,
        tracking_position: false,
        locked,
        icons,
        data,
    })
}
fn cost_write(w: &mut PacketWriter, s: &str) -> Result<()> {
    let p = stack(s)?.ok_or("item cost cannot be empty")?;
    ensure(
        p.patch.0.iter().all(|(_, v)| v.is_some()),
        "cost cannot remove components",
    )?;
    w.varint(p.item as i32).varint(p.count);
    count(w, p.patch.0.len())?;
    for (id, v) in &p.patch.0 {
        if let Some(v) = v {
            w.varint(i32::from(*id))
                .bytes(&calcite_items::wire_component_bytes(*id, v));
        }
    }
    Ok(())
}
fn cost_read(r: &mut R) -> Result<String> {
    let id = r.vi()?;
    registry_name("minecraft:item", id)?;
    let count = r.vi()?;
    ensure(count > 0, "invalid item cost count")?;
    let added = r.len(1)?;
    let mut bytes = Vec::new();
    calcite_protocol::write_varint(&mut bytes, added as i32);
    bytes.push(0);
    let start = r.bytes;
    for _ in 0..added {
        opaque::component_value(r)?;
    }
    bytes.extend_from_slice(&start[..start.len() - r.bytes.len()]);
    let p = calcite_items::ItemStack::from_wire_patch(id as u32, count, &bytes)
        .map_err(|e| format!("invalid item cost: {e:?}"))?;
    Ok(p.encode().to_string())
}
pub(super) fn merchant_write(w: &mut PacketWriter, p: &wit::CMerchantOffers) -> Result<()> {
    w.varint(p.window_id);
    count(w, p.offers.len())?;
    for o in &p.offers {
        ensure(o.reward_exp, "26.4 offer wire has no reward-exp flag")?;
        cost_write(w, &o.base_cost_a)?;
        item(w, &o.output)?;
        optional(w, o.cost_b.as_ref(), |w, s| cost_write(w, s))?;
        w.bool(o.uses >= o.max_uses)
            .i32(o.uses)
            .i32(o.max_uses)
            .i32(o.xp)
            .i32(o.special_price)
            .f32(o.price_multiplier)
            .i32(o.demand);
    }
    w.varint(p.villager_level)
        .varint(p.experience)
        .bool(p.is_regular_villager)
        .bool(p.can_restock);
    Ok(())
}
pub(super) fn merchant_read(r: &mut R) -> Result<wit::CMerchantOffers> {
    let window_id = r.vi()?;
    let offers = r.list(29, |r| {
        let base_cost_a = cost_read(r)?;
        let output = r.item()?;
        let cost_b = r.optional(cost_read)?;
        let disabled = r.boolean()?;
        let uses = r.i32()?;
        let max_uses = r.i32()?;
        ensure(
            disabled == (uses >= max_uses),
            "non-derived disabled offer flag not representable",
        )?;
        Ok(wit::MerchantOffer {
            base_cost_a,
            output,
            cost_b,
            reward_exp: true,
            uses,
            max_uses,
            xp: r.i32()?,
            special_price: r.i32()?,
            price_multiplier: r.f32()?,
            demand: r.i32()?,
        })
    })?;
    Ok(wit::CMerchantOffers {
        window_id,
        offers,
        villager_level: r.vi()?,
        experience: r.vi()?,
        is_regular_villager: r.boolean()?,
        can_restock: r.boolean()?,
    })
}
fn angle(v: f32) -> Result<u8> {
    let n = f64::from(v) * 256.0 / 360.0;
    ensure(
        n.is_finite() && n.fract() == 0.0 && (-128.0..=127.0).contains(&n),
        "minecart angle must be an exact signed byte * 360/256",
    )?;
    Ok(n as i8 as u8)
}
pub(super) fn minecart_write(w: &mut PacketWriter, p: &wit::CMoveMinecartAlongTrack) -> Result<()> {
    w.varint(p.entity_id);
    count(w, p.steps.len())?;
    for p in &p.steps {
        vec3(w, p.position);
        vec3(w, p.movement);
        w.u8(angle(p.yaw)?).u8(angle(p.pitch)?).f32(p.weight);
    }
    Ok(())
}
pub(super) fn minecart_read(r: &mut R) -> Result<wit::CMoveMinecartAlongTrack> {
    Ok(wit::CMoveMinecartAlongTrack {
        entity_id: r.vi()?,
        steps: r.list(54, |r| {
            Ok(wit::MinecartStep {
                position: r.vec3()?,
                movement: r.vec3()?,
                yaw: f32::from(r.u8()? as i8) * 360.0 / 256.0,
                pitch: f32::from(r.u8()? as i8) * 360.0 / 256.0,
                weight: r.f32()?,
            })
        })?,
    })
}
fn exact_i32(v: f64) -> Result<i32> {
    ensure(
        v.is_finite() && v.fract() == 0.0 && (i32::MIN as f64..=i32::MAX as f64).contains(&v),
        "expected exact i32 coordinate",
    )?;
    Ok(v as i32)
}
fn block_id(s: &str) -> Result<i32> {
    if let Ok(id) = s.parse::<i32>() {
        ensure(
            u16::try_from(id)
                .ok()
                .and_then(calcite_data::BlockState::from_id)
                .is_some(),
            "invalid block state",
        )?;
        Ok(id)
    } else {
        calcite_data::Block::from_name(s)
            .map(|b| i32::from(b.default_state().id()))
            .ok_or_else(|| "expected block state ID or block identifier".to_owned())
    }
}
pub(super) fn multi_block_write(w: &mut PacketWriter, p: &wit::CMultiBlockUpdate) -> Result<()> {
    ensure(
        !p.suppress_light_updates,
        "26.4 omits suppress-light-updates",
    )?;
    let (x, y, z) = p.chunk_section;
    let (x, y, z) = (exact_i32(x)?, exact_i32(y)?, exact_i32(z)?);
    ensure(
        (-2_097_152..2_097_152).contains(&x)
            && (-524_288..524_288).contains(&y)
            && (-2_097_152..2_097_152).contains(&z),
        "section out of range",
    )?;
    w.i64(
        (i64::from(x) & 0x3fffff) << 42
            | (i64::from(z) & 0x3fffff) << 20
            | (i64::from(y) & 0xfffff),
    );
    count(w, p.updates.len())?;
    for ((x, y, z), state) in &p.updates {
        ensure(
            (0..16).contains(x) && (0..16).contains(y) && (0..16).contains(z),
            "local block position out of range",
        )?;
        w.varlong((i64::from(block_id(state)?) << 12) | i64::from(x << 8 | z << 4 | y));
    }
    Ok(())
}
pub(super) fn multi_block_read(r: &mut R) -> Result<wit::CMultiBlockUpdate> {
    let p = r.i64()?;
    let chunk_section = (
        (p >> 42) as f64,
        ((p << 44) >> 44) as f64,
        ((p << 22) >> 42) as f64,
    );
    let updates = r.list(1, |r| {
        let n = r.vl()?;
        ensure(
            n >= 0 && n >> 12 <= i64::from(i32::MAX),
            "invalid block update",
        )?;
        Ok((
            ((n >> 8 & 15) as i32, (n & 15) as i32, (n >> 4 & 15) as i32),
            (n >> 12).to_string(),
        ))
    })?;
    Ok(wit::CMultiBlockUpdate {
        chunk_section,
        suppress_light_updates: false,
        updates,
    })
}
pub(super) fn particle_write(w: &mut PacketWriter, p: &wit::CParticle) -> Result<()> {
    let mut bytes = Vec::new();
    calcite_protocol::write_varint(&mut bytes, p.particle_id);
    bytes.extend_from_slice(&p.data);
    let mut r = R::new(&bytes);
    opaque::particle(&mut r)?;
    r.finish()?;
    w.bytes(&bytes).bool(p.force_spawn).bool(p.important);
    vec3(w, p.position);
    for v in [p.offset.0, p.offset.1, p.offset.2] {
        ensure(
            v.is_finite() && f64::from(v as f32) == v,
            "particle offset not exactly f32",
        )?;
        w.f32(v as f32);
    }
    w.f32(p.max_speed)
        .f32(p.max_speed)
        .f32(p.max_speed)
        .varint(p.particle_count)
        .varint(0);
    Ok(())
}
pub(super) fn particle_read(r: &mut R) -> Result<wit::CParticle> {
    let start = r.bytes;
    let particle_id = r.vi()?;
    let data_start = r.bytes;
    opaque::particle_options(r, particle_id)?;
    let data = data_start[..data_start.len() - r.bytes.len()].to_vec();
    let _ = start;
    let force_spawn = r.boolean()?;
    let important = r.boolean()?;
    let position = r.vec3()?;
    let offset = (
        f64::from(r.f32()?),
        f64::from(r.f32()?),
        f64::from(r.f32()?),
    );
    let max_speed = r.f32()?;
    ensure(
        r.f32()?.to_bits() == max_speed.to_bits() && r.f32()?.to_bits() == max_speed.to_bits(),
        "anisotropic particle speed not representable",
    )?;
    let particle_count = r.vi()?;
    ensure(r.vi()? == 0, "particle randomization not representable")?;
    Ok(wit::CParticle {
        force_spawn,
        important,
        position,
        offset,
        max_speed,
        particle_count,
        particle_id,
        data,
    })
}
pub(super) fn explosion_write(w: &mut PacketWriter, p: &wit::CExplosion) -> Result<()> {
    ensure(
        p.knockback.is_none() && p.block_particles_pool_size == 0,
        "26.4 explosion cannot represent v0.1 knockback or nonempty particle pool",
    )?;
    vec3(w, p.center);
    w.f32(p.radius).i32(p.block_count).bool(p.particle >= 0);
    if p.particle >= 0 {
        let mut b = Vec::new();
        calcite_protocol::write_varint(&mut b, p.particle);
        let mut r = R::new(&b);
        opaque::particle(&mut r)?;
        r.finish()?;
        w.bytes(&b);
    }
    w.bool(!p.sound.is_empty());
    if !p.sound.is_empty() {
        v26_4::sound_write(w, &p.sound)?;
    }
    w.varint(0);
    Ok(())
}
pub(super) fn explosion_read(r: &mut R) -> Result<wit::CExplosion> {
    let center = r.vec3()?;
    let radius = r.f32()?;
    let block_count = r.i32()?;
    let particle = if r.boolean()? {
        let id = r.vi()?;
        let before = r.bytes.len();
        opaque::particle_options(r, id)?;
        ensure(
            r.bytes.len() == before,
            "explosion particle options not representable",
        )?;
        id
    } else {
        -1
    };
    let sound = if r.boolean()? {
        v26_4::sound_read(r)?
    } else {
        String::new()
    };
    ensure(
        r.vi()? == 0,
        "explosion block particle pool not representable",
    )?;
    Ok(wit::CExplosion {
        center,
        radius,
        block_count,
        knockback: None,
        particle,
        sound,
        block_particles_pool_size: 0,
    })
}
pub(super) fn highlight_write(w: &mut PacketWriter, p: &wit::CGameTestHighlightPos) -> Result<()> {
    ensure(
        p.color == 0 && p.label.is_empty() && p.duration_ms == 0,
        "26.4 highlight omits color/label/duration",
    )?;
    pos(w, p.pos)?;
    pos(w, (0, 0, 0))
}
pub(super) fn highlight_read(r: &mut R) -> Result<wit::CGameTestHighlightPos> {
    let pos = r.pos()?;
    ensure(
        r.pos()? == (0, 0, 0),
        "relative highlight position not representable",
    )?;
    Ok(wit::CGameTestHighlightPos {
        pos,
        color: 0,
        label: String::new(),
        duration_ms: 0,
    })
}
pub(super) fn ghost_write(w: &mut PacketWriter, p: &wit::CPlaceGhostRecipe) -> Result<()> {
    let bytes = raw(&p.recipe_id)?;
    let mut r = R::new(&bytes);
    opaque::recipe_display(&mut r)?;
    r.finish()?;
    w.varint(i32::from(p.window_id)).bytes(&bytes);
    Ok(())
}
pub(super) fn ghost_read(r: &mut R) -> Result<wit::CPlaceGhostRecipe> {
    let window_id = u8::try_from(r.vi()?).map_err(|_| "invalid container ID")?;
    let start = r.bytes;
    opaque::recipe_display(r)?;
    Ok(wit::CPlaceGhostRecipe {
        window_id,
        recipe_id: raw_text(&start[..start.len() - r.bytes.len()]),
    })
}
fn signature_write(w: &mut PacketWriter, s: &[u8]) -> Result<()> {
    ensure(s.len() == 256, "signature must have 256 bytes")?;
    w.bytes(s);
    Ok(())
}
pub(super) fn chat_write(w: &mut PacketWriter, p: &wit::CPlayerChatMessage) -> Result<()> {
    w.varint(p.global_index);
    uuid(w, &p.sender);
    w.varint(p.index);
    optional(w, p.message_signature.as_ref(), |w, s| {
        signature_write(w, s)
    })?;
    w.utf(&p.message, 256)
        .map_err(|_| "chat message too long")?
        .i64(p.timestamp)
        .i64(p.salt);
    count(w, p.previous_messages.len())?;
    for p in &p.previous_messages {
        ensure(p.id >= 0, "invalid signature ID")?;
        w.varint(p.id);
        if p.id == 0 {
            signature_write(w, p.signature.as_deref().ok_or("missing signature")?)?;
        } else {
            ensure(p.signature.is_none(), "unexpected cached signature bytes")?;
        }
    }
    optional(w, p.unsigned_content.as_ref(), |w, s| component(w, s))?;
    match &p.filter_type {
        wit::FilterType::PassThrough => {
            w.varint(0);
        }
        wit::FilterType::FullyFiltered => {
            w.varint(1);
        }
        wit::FilterType::PartiallyFiltered(words) => {
            let mut bytes: Vec<u8> = words.iter().flat_map(|n| n.to_le_bytes()).collect();
            while bytes.last() == Some(&0) {
                bytes.pop();
            }
            w.varint(2);
            blob(w, &bytes)?;
        }
    }
    ensure((0..i32::MAX).contains(&p.chat_type), "invalid chat type")?;
    w.varint(p.chat_type + 1);
    component(w, &p.sender_name)?;
    optional(w, p.target_name.as_ref(), |w, s| component(w, s))
}
pub(super) fn chat_read(r: &mut R) -> Result<wit::CPlayerChatMessage> {
    let global_index = r.vi()?;
    let sender = r.uuid()?;
    let index = r.vi()?;
    let message_signature = r.optional(|r| Ok(r.take(256)?.to_vec()))?;
    let message = r.utf(256)?;
    let timestamp = r.i64()?;
    let salt = r.i64()?;
    let previous_messages = r.list(1, |r| {
        let id = r.vi()?;
        ensure(id >= 0, "invalid signature ID")?;
        Ok(wit::PreviousMessage {
            id,
            signature: if id == 0 {
                Some(r.take(256)?.to_vec())
            } else {
                None
            },
        })
    })?;
    let unsigned_content = r.optional(R::component)?;
    let filter_type = match r.vi()? {
        0 => wit::FilterType::PassThrough,
        1 => wit::FilterType::FullyFiltered,
        2 => {
            let bytes = r.blob()?;
            let words = bytes
                .chunks(8)
                .map(|chunk| {
                    let mut word = [0; 8];
                    word[..chunk.len()].copy_from_slice(chunk);
                    i64::from_le_bytes(word)
                })
                .collect();
            wit::FilterType::PartiallyFiltered(words)
        }
        _ => return Err("invalid filter type".to_owned()),
    };
    let kind = r.vi()?;
    ensure(kind > 0, "inline chat type not representable")?;
    Ok(wit::CPlayerChatMessage {
        global_index,
        sender,
        index,
        message_signature,
        message,
        timestamp,
        salt,
        previous_messages,
        unsigned_content,
        filter_type,
        chat_type: kind - 1,
        sender_name: r.component()?,
        target_name: r.optional(R::component)?,
    })
}
fn action_bit(p: &wit::PlayerAction) -> u8 {
    match p {
        wit::PlayerAction::AddPlayer(_) => 1,
        wit::PlayerAction::InitializeChat(_) => 2,
        wit::PlayerAction::UpdateGameMode(_) => 4,
        wit::PlayerAction::UpdateListed(_) => 8,
        wit::PlayerAction::UpdateLatency(_) => 16,
        wit::PlayerAction::UpdateDisplayName(_) => 32,
        wit::PlayerAction::UpdateListOrder(_) => 64,
        wit::PlayerAction::UpdateHat(_) => 128,
    }
}
pub(super) fn player_info_write(w: &mut PacketWriter, p: &wit::CPlayerInfoUpdate) -> Result<()> {
    w.u8(p.actions);
    count(w, p.players.len())?;
    for player in &p.players {
        uuid(w, &player.uuid);
        let mut seen = 0u8;
        for shift in 0..8 {
            let bit = 1 << shift;
            if p.actions & bit == 0 {
                continue;
            }
            let mut actions = player.actions.iter().filter(|p| action_bit(p) == bit);
            let action = actions.next().ok_or("missing player action")?;
            ensure(actions.next().is_none(), "duplicate player action")?;
            seen |= bit;
            match action {
                wit::PlayerAction::AddPlayer(p) => {
                    w.utf(&p.name, 16).map_err(|_| "player name too long")?;
                    ensure(
                        p.properties.is_empty(),
                        "frozen Property is an attribute, not a profile property: nonempty profile properties cannot be represented",
                    )?;
                    w.varint(0);
                }
                wit::PlayerAction::InitializeChat(p) => {
                    optional(w, p.as_ref(), |w, p| {
                        uuid(w, &p.session_id);
                        w.i64(p.expires_at);
                        blob(w, &p.public_key)?;
                        blob(w, &p.signature)
                    })?;
                }
                wit::PlayerAction::UpdateGameMode(v) => {
                    ensure((0..4).contains(v), "invalid player game mode")?;
                    w.varint(*v);
                }
                wit::PlayerAction::UpdateListed(v) | wit::PlayerAction::UpdateHat(v) => {
                    w.bool(*v);
                }
                wit::PlayerAction::UpdateLatency(v) | wit::PlayerAction::UpdateListOrder(v) => {
                    w.varint(*v);
                }
                wit::PlayerAction::UpdateDisplayName(v) => {
                    optional(w, v.as_ref(), |w, s| component(w, s))?;
                }
            }
        }
        ensure(
            seen == p.actions && player.actions.len() == seen.count_ones() as usize,
            "player actions do not match action mask",
        )?;
    }
    Ok(())
}
pub(super) fn player_info_read(r: &mut R) -> Result<wit::CPlayerInfoUpdate> {
    let actions = r.u8()?;
    let players = r.list(16, |r| {
        let uuid = r.uuid()?;
        let mut list = Vec::new();
        for shift in 0..8 {
            if actions & (1 << shift) == 0 {
                continue;
            }
            list.push(match shift {
                0 => {
                    let name = r.utf(16)?;
                    ensure(
                        r.vi()? == 0,
                        "nonempty profile properties not representable",
                    )?;
                    wit::PlayerAction::AddPlayer(wit::PlayerActionAddPlayer {
                        name,
                        properties: Vec::new(),
                    })
                }
                1 => wit::PlayerAction::InitializeChat(r.optional(|r| {
                    Ok(wit::InitChat {
                        session_id: r.uuid()?,
                        expires_at: r.i64()?,
                        public_key: r.blob()?,
                        signature: r.blob()?,
                    })
                })?),
                2 => wit::PlayerAction::UpdateGameMode(r.vi()?),
                3 => wit::PlayerAction::UpdateListed(r.boolean()?),
                4 => wit::PlayerAction::UpdateLatency(r.vi()?),
                5 => wit::PlayerAction::UpdateDisplayName(r.optional(R::component)?),
                6 => wit::PlayerAction::UpdateListOrder(r.vi()?),
                7 => wit::PlayerAction::UpdateHat(r.boolean()?),
                _ => return Err("invalid action".to_owned()),
            });
        }
        Ok(wit::Player {
            uuid,
            actions: list,
        })
    })?;
    Ok(wit::CPlayerInfoUpdate { actions, players })
}
pub(super) fn server_data_write(w: &mut PacketWriter, p: &wit::CServerData) -> Result<()> {
    component(w, &p.motd)?;
    optional(w, p.icon_base64.as_ref(), |w, s| {
        blob(w, &v26_4::base64_decode(s)?)
    })
}
pub(super) fn server_data_read(r: &mut R) -> Result<wit::CServerData> {
    Ok(wit::CServerData {
        motd: r.component()?,
        icon_base64: r.optional(|r| Ok(v26_4::base64_encode(&r.blob()?)))?,
    })
}
pub(super) fn links_write(w: &mut PacketWriter, p: &wit::CPlayServerLinks) -> Result<()> {
    count(w, p.links.len())?;
    for s in &p.links {
        let v: serde_json::Value =
            serde_json::from_str(s).map_err(|_| "link must be JSON {kind,url} or {label,url}")?;
        if let Some(kind) = v.get("kind").and_then(|v| v.as_i64()) {
            ensure(
                (0..10).contains(&kind) && v.get("label").is_none(),
                "invalid known link kind",
            )?;
            w.bool(true).varint(kind as i32);
        } else {
            w.bool(false);
            component(
                w,
                v.get("label")
                    .and_then(|v| v.as_str())
                    .ok_or("link requires SNBT label")?,
            )?;
        }
        text(
            w,
            v.get("url")
                .and_then(|v| v.as_str())
                .ok_or("link requires url")?,
        )?;
    }
    Ok(())
}
pub(super) fn links_read(r: &mut R) -> Result<wit::CPlayServerLinks> {
    Ok(wit::CPlayServerLinks {
        links: r.list(3, |r| {
            let known = r.boolean()?;
            let mut value = if known {
                let kind = r.vi()?;
                ensure((0..10).contains(&kind), "invalid link kind")?;
                serde_json::json!({"kind":kind})
            } else {
                serde_json::json!({"label":r.component()?})
            };
            value["url"] = r.string()?.into();
            Ok(value.to_string())
        })?,
    })
}
pub(super) fn equipment_write(w: &mut PacketWriter, p: &wit::CSetEquipment) -> Result<()> {
    ensure(!p.equipment.is_empty(), "equipment list cannot be empty")?;
    w.varint(p.entity_id);
    let mut seen = 0u16;
    for (i, (slot, s)) in p.equipment.iter().enumerate() {
        ensure(
            *slot < 8 && seen & (1 << slot) == 0,
            "invalid/duplicate equipment slot",
        )?;
        seen |= 1 << slot;
        w.u8(*slot | if i + 1 < p.equipment.len() { 128 } else { 0 });
        item(w, s)?;
    }
    Ok(())
}
pub(super) fn equipment_read(r: &mut R) -> Result<wit::CSetEquipment> {
    let entity_id = r.vi()?;
    let mut equipment = Vec::new();
    loop {
        let b = r.u8()?;
        equipment.push((b & 127, r.item()?));
        if b & 128 == 0 {
            break;
        }
        ensure(!r.bytes.is_empty(), "truncated equipment")?;
    }
    Ok(wit::CSetEquipment {
        entity_id,
        equipment,
    })
}
const VISIBILITY: [&str; 4] = ["always", "never", "hideForOtherTeams", "hideForOwnTeam"];
const COLLISION: [&str; 4] = ["always", "never", "pushOtherTeams", "pushOwnTeam"];
fn team_enum(s: &str, values: &[&str]) -> Result<i32> {
    values
        .iter()
        .position(|v| *v == s)
        .map(|i| i as i32)
        .ok_or_else(|| "invalid team enum".to_owned())
}
fn team_parameters_write(w: &mut PacketWriter, p: &wit::TeamParameters) -> Result<()> {
    ensure(
        p.options & !3 == 0 && (-1..16).contains(&p.color),
        "invalid team flags/color",
    )?;
    component(w, &p.display_name)?;
    component(w, &p.player_prefix)?;
    component(w, &p.player_suffix)?;
    w.varint(team_enum(&p.nametag_visibility, &VISIBILITY)?)
        .varint(team_enum(&p.collision_rule, &COLLISION)?)
        .bool(p.color >= 0);
    if p.color >= 0 {
        w.varint(p.color);
    }
    w.u8(p.options);
    Ok(())
}
fn team_parameters_read(r: &mut R) -> Result<wit::TeamParameters> {
    let display_name = r.component()?;
    let player_prefix = r.component()?;
    let player_suffix = r.component()?;
    let visibility = usize::try_from(r.vi()?)
        .ok()
        .and_then(|i| VISIBILITY.get(i))
        .ok_or("invalid team visibility")?;
    let collision = usize::try_from(r.vi()?)
        .ok()
        .and_then(|i| COLLISION.get(i))
        .ok_or("invalid team collision rule")?;
    Ok(wit::TeamParameters {
        display_name,
        player_prefix,
        player_suffix,
        nametag_visibility: (*visibility).to_owned(),
        collision_rule: (*collision).to_owned(),
        color: if r.boolean()? { r.vi()? } else { -1 },
        options: r.u8()?,
    })
}
pub(super) fn team_write(w: &mut PacketWriter, p: &wit::CSetPlayerTeam) -> Result<()> {
    let mode = match p.method {
        wit::TeamMethod::Create => 0,
        wit::TeamMethod::Remove => 1,
        wit::TeamMethod::Update => 2,
        wit::TeamMethod::AddPlayers => 3,
        wit::TeamMethod::RemovePlayers => 4,
    };
    text(w, &p.team_name)?;
    w.u8(mode);
    if mode == 0 || mode == 2 {
        team_parameters_write(w, p.parameters.as_ref().ok_or("missing team parameters")?)?;
    } else {
        ensure(p.parameters.is_none(), "unexpected team parameters")?;
    }
    if mode == 0 || mode == 3 || mode == 4 {
        count(w, p.players.len())?;
        for s in &p.players {
            text(w, s)?;
        }
    } else {
        ensure(p.players.is_empty(), "unexpected team players")?;
    }
    Ok(())
}
pub(super) fn team_read(r: &mut R) -> Result<wit::CSetPlayerTeam> {
    let team_name = r.string()?;
    let mode = r.u8()?;
    let method = match mode {
        0 => wit::TeamMethod::Create,
        1 => wit::TeamMethod::Remove,
        2 => wit::TeamMethod::Update,
        3 => wit::TeamMethod::AddPlayers,
        4 => wit::TeamMethod::RemovePlayers,
        _ => return Err("invalid team method".to_owned()),
    };
    let parameters = if mode == 0 || mode == 2 {
        Some(team_parameters_read(r)?)
    } else {
        None
    };
    let players = if mode == 0 || mode == 3 || mode == 4 {
        r.list(1, R::string)?
    } else {
        Vec::new()
    };
    Ok(wit::CSetPlayerTeam {
        team_name,
        method,
        parameters,
        players,
    })
}
pub(super) fn time_write(w: &mut PacketWriter, p: &wit::CUpdateTime) -> Result<()> {
    w.i64(p.game_time);
    count(w, p.clock_updates.len())?;
    for (id, ticks, partial, rate) in &p.clock_updates {
        ensure(*id >= 0, "invalid clock ID")?;
        w.varint(*id).varlong(*ticks).f32(*partial).f32(*rate);
    }
    Ok(())
}
pub(super) fn time_read(r: &mut R) -> Result<wit::CUpdateTime> {
    Ok(wit::CUpdateTime {
        game_time: r.i64()?,
        clock_updates: r.list(10, |r| Ok((r.vi()?, r.vl()?, r.f32()?, r.f32()?)))?,
    })
}
pub(super) fn dialog_write(w: &mut PacketWriter, p: &wit::CPlayShowDialog) -> Result<()> {
    if let Some(id) = p.dialog.strip_prefix("registry:") {
        let id = id.parse::<i32>().map_err(|_| "invalid dialog ID")?;
        ensure((0..i32::MAX).contains(&id), "invalid dialog ID")?;
        w.varint(id + 1);
    } else {
        w.varint(0);
        component(w, &p.dialog)?;
    }
    Ok(())
}
pub(super) fn dialog_read(r: &mut R) -> Result<wit::CPlayShowDialog> {
    let id = r.vi()?;
    ensure(id >= 0, "invalid dialog holder")?;
    Ok(wit::CPlayShowDialog {
        dialog: if id == 0 {
            r.component()?
        } else {
            format!("registry:{}", id - 1)
        },
    })
}
pub(super) fn sound_write(w: &mut PacketWriter, p: &wit::CSoundEffect) -> Result<()> {
    ensure(
        (0..10).contains(&p.sound_category),
        "invalid sound category",
    )?;
    v26_4::sound_write(w, &p.sound_event)?;
    w.varint(p.sound_category);
    for v in [p.position.0, p.position.1, p.position.2] {
        w.i32(exact_i32(v * 8.0)?);
    }
    w.f32(p.volume).f32(p.pitch).i64(p.seed);
    Ok(())
}
pub(super) fn sound_read(r: &mut R) -> Result<wit::CSoundEffect> {
    Ok(wit::CSoundEffect {
        sound_event: v26_4::sound_read(r)?,
        sound_category: r.vi()?,
        position: (
            f64::from(r.i32()?) / 8.0,
            f64::from(r.i32()?) / 8.0,
            f64::from(r.i32()?) / 8.0,
        ),
        volume: r.f32()?,
        pitch: r.f32()?,
        seed: r.i64()?,
    })
}
const SOUND_CATEGORIES: [&str; 10] = [
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient",
    "voice",
];
pub(super) fn stop_sound_write(w: &mut PacketWriter, p: &wit::CStopSound) -> Result<()> {
    w.u8(u8::from(p.category.is_some()) | u8::from(p.sound_id.is_some()) << 1);
    if let Some(c) = &p.category {
        w.varint(team_enum(c, &SOUND_CATEGORIES)?);
    }
    if let Some(s) = &p.sound_id {
        identifier(w, s)?;
    }
    Ok(())
}
pub(super) fn stop_sound_read(r: &mut R) -> Result<wit::CStopSound> {
    let bits = r.u8()?;
    ensure(bits & !3 == 0, "invalid stop-sound flags")?;
    let category = if bits & 1 != 0 {
        Some(
            (*SOUND_CATEGORIES
                .get(usize::try_from(r.vi()?).map_err(|_| "invalid sound category")?)
                .ok_or("invalid sound category")?)
            .to_owned(),
        )
    } else {
        None
    };
    Ok(wit::CStopSound {
        category,
        sound_id: if bits & 2 != 0 { Some(r.id()?) } else { None },
    })
}
pub(super) fn test_status_write(
    w: &mut PacketWriter,
    p: &wit::CTestInstanceBlockStatus,
) -> Result<()> {
    ensure(
        p.pos == (0, 0, 0) && p.status == 0,
        "26.4 test status omits pos/status",
    )?;
    component(
        w,
        p.message
            .as_deref()
            .ok_or("26.4 status requires an NBT status component")?,
    )?;
    w.bool(false);
    Ok(())
}
pub(super) fn test_status_read(r: &mut R) -> Result<wit::CTestInstanceBlockStatus> {
    let message = Some(r.component()?);
    ensure(!r.boolean()?, "test instance size not representable")?;
    Ok(wit::CTestInstanceBlockStatus {
        pos: (0, 0, 0),
        status: 0,
        message,
    })
}
pub(super) fn unload_write(w: &mut PacketWriter, p: &wit::CUnloadChunk) -> Result<()> {
    w.i64(i64::from(p.x as u32) | (i64::from(p.z) << 32));
    Ok(())
}
pub(super) fn unload_read(r: &mut R) -> Result<wit::CUnloadChunk> {
    let n = r.i64()?;
    Ok(wit::CUnloadChunk {
        x: n as i32,
        z: (n >> 32) as i32,
    })
}
pub(super) fn advancements_write(w: &mut PacketWriter, p: &wit::CUpdateAdvancements) -> Result<()> {
    w.bool(p.reset);
    count(w, p.added.len())?;
    for s in &p.added {
        let bytes = raw(s)?;
        let mut r = R::new(&bytes);
        opaque::advancement(&mut r)?;
        r.finish()?;
        w.bytes(&bytes);
    }
    count(w, p.removed.len())?;
    for s in &p.removed {
        identifier(w, s)?;
    }
    count(w, p.progress.len())?;
    for s in &p.progress {
        let v: serde_json::Value =
            serde_json::from_str(s).map_err(|_| "progress must be JSON {id,criteria}")?;
        identifier(
            w,
            v.get("id")
                .and_then(|v| v.as_str())
                .ok_or("progress needs id")?,
        )?;
        let criteria = v
            .get("criteria")
            .and_then(|v| v.as_object())
            .ok_or("progress needs criteria object")?;
        count(w, criteria.len())?;
        for (name, time) in criteria {
            text(w, name)?;
            w.bool(!time.is_null());
            if !time.is_null() {
                w.i64(time.as_i64().ok_or("criterion time must be i64 or null")?);
            }
        }
    }
    w.bool(p.show_advancements);
    Ok(())
}
pub(super) fn advancements_read(r: &mut R) -> Result<wit::CUpdateAdvancements> {
    let reset = r.boolean()?;
    let added = r.list(1, |r| {
        let start = r.bytes;
        opaque::advancement(r)?;
        Ok(raw_text(&start[..start.len() - r.bytes.len()]))
    })?;
    let removed = r.list(1, R::id)?;
    let progress = r.list(2, |r| {
        let id = r.id()?;
        let values = r.list(2, |r| Ok((r.string()?, r.optional(R::i64)?)))?;
        let mut criteria = serde_json::Map::new();
        for (name, time) in values {
            ensure(
                !criteria.contains_key(&name),
                "duplicate advancement criterion",
            )?;
            criteria.insert(name, serde_json::json!(time));
        }
        Ok(serde_json::json!({"id":id,"criteria":criteria}).to_string())
    })?;
    Ok(wit::CUpdateAdvancements {
        reset,
        added,
        removed,
        progress,
        show_advancements: r.boolean()?,
    })
}
pub(super) fn attributes_write(w: &mut PacketWriter, p: &wit::CUpdateAttributes) -> Result<()> {
    w.varint(p.entity_id);
    count(w, p.properties.len())?;
    for p in &p.properties {
        ensure(p.id >= 0, "invalid attribute ID")?;
        w.varint(p.id).f64(p.value);
        count(w, p.modifiers.len())?;
        for m in &p.modifiers {
            ensure(m.operation < 3, "invalid attribute modifier operation")?;
            identifier(w, &m.id)?;
            w.f64(m.amount).varint(i32::from(m.operation));
        }
    }
    Ok(())
}
pub(super) fn attributes_read(r: &mut R) -> Result<wit::CUpdateAttributes> {
    Ok(wit::CUpdateAttributes {
        entity_id: r.vi()?,
        properties: r.list(10, |r| {
            Ok(wit::Property {
                id: r.vi()?,
                value: r.f64()?,
                modifiers: r.list(10, |r| {
                    Ok(wit::AttributeModifier {
                        id: r.id()?,
                        amount: r.f64()?,
                        operation: u8::try_from(r.vi()?)
                            .map_err(|_| "invalid modifier operation")?,
                    })
                })?,
            })
        })?,
    })
}
pub(super) fn move_pos_write(w: &mut PacketWriter, p: &wit::CUpdateEntityPos) -> Result<()> {
    w.varint(p.entity_id);
    v26_4::delta_write(w, p.delta, p.on_ground)
}
pub(super) fn move_pos_read(r: &mut R) -> Result<wit::CUpdateEntityPos> {
    let entity_id = r.vi()?;
    let (delta, on_ground) = v26_4::delta_read(r)?;
    Ok(wit::CUpdateEntityPos {
        entity_id,
        delta,
        on_ground,
    })
}
pub(super) fn move_pos_rot_write(w: &mut PacketWriter, p: &wit::CUpdateEntityPosRot) -> Result<()> {
    w.varint(p.entity_id);
    v26_4::delta_write(w, p.delta, p.on_ground)?;
    w.u8(p.yaw).u8(p.pitch);
    Ok(())
}
pub(super) fn move_pos_rot_read(r: &mut R) -> Result<wit::CUpdateEntityPosRot> {
    let entity_id = r.vi()?;
    let (delta, on_ground) = v26_4::delta_read(r)?;
    Ok(wit::CUpdateEntityPosRot {
        entity_id,
        delta,
        on_ground,
        yaw: r.u8()?,
        pitch: r.u8()?,
    })
}
fn number_format_write(w: &mut PacketWriter, s: &str) -> Result<()> {
    if s == "blank" {
        w.varint(0);
    } else if let Some(style) = s.strip_prefix("styled:") {
        w.varint(1);
        component(w, style)?;
    } else if let Some(text) = s.strip_prefix("fixed:") {
        w.varint(2);
        component(w, text)?;
    } else {
        return Err("number format must be blank, styled:<SNBT>, or fixed:<SNBT>".to_owned());
    }
    Ok(())
}
fn number_format_read(r: &mut R) -> Result<String> {
    match r.vi()? {
        0 => Ok("blank".to_owned()),
        1 => Ok(format!("styled:{}", r.component()?)),
        2 => Ok(format!("fixed:{}", r.component()?)),
        _ => Err("invalid number format".to_owned()),
    }
}
pub(super) fn objective_write(w: &mut PacketWriter, p: &wit::CUpdateObjectives) -> Result<()> {
    ensure(p.mode <= 2, "invalid objective mode")?;
    text(w, &p.objective_name)?;
    w.u8(p.mode);
    if p.mode != 1 {
        ensure(
            (0..2).contains(&p.render_type),
            "invalid objective render type",
        )?;
        component(w, &p.display_name)?;
        w.varint(p.render_type);
        optional(w, p.number_format.as_ref(), |w, s| {
            number_format_write(w, s)
        })?;
    } else {
        ensure(
            p.display_name.is_empty() && p.render_type == 0 && p.number_format.is_none(),
            "remove objective has no display fields",
        )?;
    }
    Ok(())
}
pub(super) fn objective_read(r: &mut R) -> Result<wit::CUpdateObjectives> {
    let objective_name = r.string()?;
    let mode = r.u8()?;
    let (display_name, render_type, number_format) = if mode == 1 {
        (String::new(), 0, None)
    } else {
        (r.component()?, r.vi()?, r.optional(number_format_read)?)
    };
    Ok(wit::CUpdateObjectives {
        objective_name,
        mode,
        display_name,
        render_type,
        number_format,
    })
}
pub(super) fn score_write(w: &mut PacketWriter, p: &wit::CUpdateScore) -> Result<()> {
    text(w, &p.entity_name)?;
    text(w, &p.objective_name)?;
    w.varint(p.value);
    optional(w, p.display_name.as_ref(), |w, s| component(w, s))?;
    optional(w, p.number_format.as_ref(), |w, s| {
        number_format_write(w, s)
    })
}
pub(super) fn score_read(r: &mut R) -> Result<wit::CUpdateScore> {
    Ok(wit::CUpdateScore {
        entity_name: r.string()?,
        objective_name: r.string()?,
        value: r.vi()?,
        display_name: r.optional(R::component)?,
        number_format: r.optional(number_format_read)?,
    })
}
pub(super) fn waypoint_write(w: &mut PacketWriter, p: &wit::CWaypoint) -> Result<()> {
    let op = match p.operation {
        wit::WaypointOperation::Track => 0,
        wit::WaypointOperation::Untrack => 1,
        wit::WaypointOperation::Update => 2,
    };
    w.varint(op).bool(true);
    uuid(w, &p.waypoint.identifier);
    if let Some(icon) = &p.waypoint.icon {
        identifier(w, icon.style.as_deref().unwrap_or("minecraft:default"))?;
        ensure(
            (-1..=0xffffff).contains(&icon.color),
            "invalid waypoint RGB",
        )?;
        w.bool(icon.color >= 0);
        if icon.color >= 0 {
            w.u8((icon.color >> 16) as u8)
                .u8((icon.color >> 8) as u8)
                .u8(icon.color as u8);
        }
    } else {
        identifier(w, "minecraft:default")?;
        w.bool(false);
    }
    match &p.waypoint.target {
        wit::WaypointTarget::Empty => {
            w.varint(0);
        }
        wit::WaypointTarget::Position((x, y, z)) => {
            w.varint(1).varint(*x).varint(*y).varint(*z);
        }
        wit::WaypointTarget::Chunk(p) => {
            w.varint(2).varint(p.x).varint(p.z);
        }
        wit::WaypointTarget::Azimuth(v) => {
            w.varint(3).f32(*v);
        }
    }
    Ok(())
}
pub(super) fn waypoint_read(r: &mut R) -> Result<wit::CWaypoint> {
    let operation = match r.vi()? {
        0 => wit::WaypointOperation::Track,
        1 => wit::WaypointOperation::Untrack,
        2 => wit::WaypointOperation::Update,
        _ => return Err("invalid waypoint operation".to_owned()),
    };
    ensure(r.boolean()?, "string waypoint identifier not representable")?;
    let identifier = r.uuid()?;
    let style = r.id()?;
    let color = if r.boolean()? {
        i32::from(r.u8()?) << 16 | i32::from(r.u8()?) << 8 | i32::from(r.u8()?)
    } else {
        -1
    };
    let icon = if style == "minecraft:default" && color == -1 {
        None
    } else {
        Some(wit::WaypointIcon {
            style: Some(style),
            color,
        })
    };
    let target = match r.vi()? {
        0 => wit::WaypointTarget::Empty,
        1 => wit::WaypointTarget::Position((r.vi()?, r.vi()?, r.vi()?)),
        2 => wit::WaypointTarget::Chunk(wit::WaypointTargetChunk {
            x: r.vi()?,
            z: r.vi()?,
        }),
        3 => wit::WaypointTarget::Azimuth(r.f32()?),
        _ => return Err("invalid waypoint target".to_owned()),
    };
    Ok(wit::CWaypoint {
        operation,
        waypoint: wit::TrackedWaypoint {
            identifier,
            icon,
            target,
        },
    })
}
