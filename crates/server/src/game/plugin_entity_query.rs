use std::net::IpAddr;

use calcite_data::attribute_ids::MAX_HEALTH;
use calcite_data::damage_type_ids::GENERIC;
use calcite_data::data_serializers::{QUATERNION, VECTOR3};
use calcite_data::entity_data_ids::{
    BLOCK_DISPLAY_DATA_BLOCK_STATE_ID, DISPLAY_DATA_BILLBOARD_RENDER_CONSTRAINTS_ID,
    DISPLAY_DATA_BRIGHTNESS_OVERRIDE_ID, DISPLAY_DATA_GLOW_COLOR_OVERRIDE_ID,
    DISPLAY_DATA_HEIGHT_ID, DISPLAY_DATA_LEFT_ROTATION_ID,
    DISPLAY_DATA_POS_ROT_INTERPOLATION_DURATION_ID, DISPLAY_DATA_RIGHT_ROTATION_ID,
    DISPLAY_DATA_SCALE_ID, DISPLAY_DATA_SHADOW_RADIUS_ID, DISPLAY_DATA_SHADOW_STRENGTH_ID,
    DISPLAY_DATA_TRANSFORMATION_INTERPOLATION_DURATION_ID,
    DISPLAY_DATA_TRANSFORMATION_INTERPOLATION_START_DELTA_TICKS_ID, DISPLAY_DATA_TRANSLATION_ID,
    DISPLAY_DATA_VIEW_RANGE_ID, DISPLAY_DATA_WIDTH_ID, INTERACTION_DATA_HEIGHT_ID,
    INTERACTION_DATA_RESPONSE_ID, INTERACTION_DATA_WIDTH_ID, ITEM_DISPLAY_DATA_ITEM_DISPLAY_ID,
    TEXT_DISPLAY_DATA_BACKGROUND_COLOR_ID, TEXT_DISPLAY_DATA_LINE_WIDTH_ID,
    TEXT_DISPLAY_DATA_STYLE_FLAGS_ID, TEXT_DISPLAY_DATA_TEXT_OPACITY_ID,
};
use calcite_data::{BlockState, Direction, damage_type_id, entity_type_id, entity_types, registry};
use calcite_items::{EquipmentSlot, ItemStack, Patch};
use calcite_java::uuid::uuid_to_string;
use calcite_nbt::{Accounter, Compound, Tag, read_named, write_named};
use calcite_pathfinding::PathType;
use calcite_physics::{Aabb, ClipBlock, ClipFluid};
use calcite_protocol::PacketWriter;
use calcite_protocol::plain_text;
use calcite_protocol::play::{self, EntityValue};
use calcite_world::{StatKey, stat_types, stat_values};

use super::commands::Target;
use super::component::{self, Component, Decoding};
use super::entities::display::{self, DisplayState};
use super::entities::mob::{self, plugin_data};
use super::entities::{
    Arriving, Behavior, Crossing, Entity, Member, StoreHost, create_entity, interaction, load_tree,
    projectile,
};
use super::mounting::Mount;
use super::play::equipment::slot_packet;
use super::play::{
    DamageSource, PlayListener, Relatives, custom_key_by_wit_id, pack_block_position,
};
use super::plugin_query::component_from_tag;
use super::{Game, Listener, Shared, send};
use crate::messages::ConnectionId;
use crate::plugin::bridge::{
    AttributeModifierWire, AttributeWire, BlockEntityMutation, BlockEntitySnapshot,
    CommandBlockSnapshot, DisplayEntitySnapshot, DisplayMutation, DisplayTransformWire,
    EntityMutation, EntitySnapshot, EntityTarget, FurnaceSnapshot, HostQuery, HostReply,
    JigsawSnapshot, LivingSnapshot, MobSnapshot, RaycastBlockHit, RaycastEntityHit, SignSnapshot,
    SignTextWire, StructureBlockSnapshot,
};
use crate::world::Level;
use crate::world::block_entities::sign::{SignText, TextSlot};
use crate::world::block_entities::{BlockEntity, Data, Loading, type_name};

const PLAYER_MAX_AIR: i32 = 300;
const CUSTOM_NAME_VISIBLE: u8 = 3;
const SILENT: u8 = 4;
const NO_GRAVITY: u8 = 5;
const TICKS_FROZEN: u8 = 7;
const ON_FIRE_FLAG: u8 = 0;
const SHIFT_KEY_FLAG: u8 = 1;
const SPRINTING_FLAG: u8 = 3;
const SWIMMING_FLAG: u8 = 4;
const INVISIBLE_FLAG: u8 = 5;
const GLOWING_FLAG: u8 = 6;
const FALL_FLYING_FLAG: u8 = 7;
const STYLE_SHADOW: u8 = 1;
const STYLE_SEE_THROUGH: u8 = 2;
const STYLE_DEFAULT_BACKGROUND: u8 = 4;
const STYLE_ALIGN_LEFT: u8 = 8;
const STYLE_ALIGN_RIGHT: u8 = 16;

fn direction_to_u8(dir: Direction) -> u8 {
    match dir {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

fn equipment_slot_from_u8(slot: u8) -> EquipmentSlot {
    match slot {
        0 => EquipmentSlot::MainHand,
        1 => EquipmentSlot::OffHand,
        2 => EquipmentSlot::Feet,
        3 => EquipmentSlot::Legs,
        4 => EquipmentSlot::Chest,
        5 => EquipmentSlot::Head,
        6 => EquipmentSlot::Body,
        _ => EquipmentSlot::Saddle,
    }
}

fn clamp_u16(value: i32) -> u16 {
    u16::try_from(value.clamp(0, i32::from(u16::MAX))).unwrap_or(0)
}

fn sign_text_wire(text: &SignText) -> SignTextWire {
    SignTextWire {
        messages: text
            .messages
            .iter()
            .map(|c| plain_text(&component::encode(c)))
            .collect(),
        color: u8::try_from(text.color).unwrap_or(0),
        has_glowing_text: text.glowing,
    }
}

fn apply_sign_text_wire(dst: &mut SignText, src: SignTextWire) {
    let mut messages: Vec<Component> = src
        .messages
        .into_iter()
        .take(4)
        .map(Component::literal)
        .collect();
    while messages.len() < 4 {
        messages.push(Component::empty());
    }
    dst.filtered = messages.clone();
    dst.messages = messages;
    dst.color = usize::from(src.color.min(15));
    dst.glowing = src.has_glowing_text;
}

fn block_entity_snapshot(
    level_index: usize,
    level: &Level,
    be: &BlockEntity,
    is_dirty: bool,
) -> BlockEntitySnapshot {
    let viewer_count = u32::try_from(level.open_count(be.pos).max(0)).unwrap_or(0);
    BlockEntitySnapshot {
        level_index,
        pos: be.pos,
        kind: type_name(be.kind).to_owned(),
        id: u32::from(be.kind),
        is_dirty,
        viewer_count,
        command_block: match &be.data {
            Data::CommandBlock(cb) => Some(CommandBlockSnapshot {
                last_output: cb
                    .base
                    .last_output
                    .as_ref()
                    .map_or_else(String::new, plain_text),
                track_output: cb.base.track_output,
                success_count: u32::try_from(cb.base.success_count.max(0)).unwrap_or(0),
                command: cb.base.command.clone(),
                auto: cb.auto,
                condition_met: cb.condition_met,
                powered: cb.powered,
            }),
            _ => None,
        },
        sign: match &be.data {
            Data::Sign(sign) => Some(SignSnapshot {
                front: sign_text_wire(&sign.front),
                back: sign_text_wire(&sign.back),
                waxed: sign.waxed,
            }),
            _ => None,
        },
        jukebox_playing: match &be.data {
            Data::Jukebox(j) => Some(j.song.is_some()),
            _ => None,
        },
        spawner: match &be.data {
            Data::Spawner(s) => Some((s.spawn_count, s.spawn_range, s.delay)),
            _ => None,
        },
        banner_custom_name: match &be.data {
            Data::Banner(b) => b.name.as_deref().map(|c| plain_text(&component::encode(c))),
            _ => None,
        },
        beacon: match &be.data {
            Data::Beacon(b) => Some((
                b.primary.map_or(-1, |id| id as i32),
                b.secondary.map_or(-1, |id| id as i32),
                b.levels,
            )),
            _ => None,
        },
        bee_count: match &be.data {
            Data::Beehive(b) => Some(b.bees.len() as u32),
            _ => None,
        },
        bell: match &be.data {
            Data::Bell(b) => Some((b.shaking, b.ticks)),
            _ => None,
        },
        furnace: match &be.data {
            Data::Furnace(f) => Some(FurnaceSnapshot {
                cooking_time_spent: clamp_u16(f.cooking_timer),
                cooking_total_time: clamp_u16(f.cooking_total_time),
                lit_time_remaining: clamp_u16(f.lit_time_remaining),
                lit_total_time: clamp_u16(f.lit_total_time),
                is_burning: f.lit_time_remaining > 0,
            }),
            _ => None,
        },
        brewing: match &be.data {
            Data::Brewing(b) => Some((b.brew_time, b.fuel)),
            _ => None,
        },
        bookshelf_last_slot: match &be.data {
            Data::Bookshelf(b) => Some(b.last_interacted.clamp(-128, 127) as i8),
            _ => None,
        },
        comparator_output: match &be.data {
            Data::Comparator(v) => Some((*v).clamp(0, 255) as u8),
            _ => None,
        },
        crafter: match &be.data {
            Data::Crafter(c) => Some((c.crafting_ticks, c.triggered != 0)),
            _ => None,
        },
        creaking_uuid: match &be.data {
            Data::CreakingHeart(c) => c.creaking.map(uuid_to_string),
            _ => None,
        },
        gateway: match &be.data {
            Data::Gateway(g) => Some((g.age, g.exact)),
            _ => None,
        },
        hopper_cooldown: match &be.data {
            Data::Hopper(h) => Some(h.cooldown),
            _ => None,
        },
        jigsaw: match &be.data {
            Data::Jigsaw(j) => Some(JigsawSnapshot {
                name: j.name.clone(),
                target: j.target.clone(),
                pool: j.pool.clone(),
                final_state: j.final_state.clone(),
                selection_priority: j.selection_priority,
                placement_priority: j.placement_priority,
            }),
            _ => None,
        },
        lectern_page: match &be.data {
            Data::Lectern(l) => Some(u32::try_from(l.page.max(0)).unwrap_or(0)),
            _ => None,
        },
        piston: match &be.data {
            Data::MovingPiston(p) => Some((p.progress, p.extending, p.source)),
            _ => None,
        },
        sculk_warning_level: match &be.data {
            Data::SculkShrieker(s) => Some(s.warning_level),
            _ => None,
        },
        skull_note_sound: match &be.data {
            Data::Skull(s) => s.note_block_sound.clone(),
            _ => None,
        },
        structure: match &be.data {
            Data::StructureBlock(s) => Some(StructureBlockSnapshot {
                name: s.name.clone().unwrap_or_default(),
                author: s.author.clone(),
                mode: s.mode.to_owned(),
                integrity: s.integrity,
                seed: s.seed,
            }),
            _ => None,
        },
    }
}

fn display_snapshot_from_entity(entity: &Entity) -> Option<DisplayEntitySnapshot> {
    if !matches!(
        entity.behavior,
        Behavior::Display(_) | Behavior::Interaction(_)
    ) {
        return None;
    }
    let data = &entity.data;
    let translation = match data.get(DISPLAY_DATA_TRANSLATION_ID) {
        EntityValue::Floats3(_, v) => *v,
        _ => [0.0; 3],
    };
    let left_rotation = match data.get(DISPLAY_DATA_LEFT_ROTATION_ID) {
        EntityValue::Floats4(_, v) => *v,
        _ => [0.0, 0.0, 0.0, 1.0],
    };
    let scale = match data.get(DISPLAY_DATA_SCALE_ID) {
        EntityValue::Floats3(_, v) => *v,
        _ => [1.0; 3],
    };
    let right_rotation = match data.get(DISPLAY_DATA_RIGHT_ROTATION_ID) {
        EntityValue::Floats4(_, v) => *v,
        _ => [0.0, 0.0, 0.0, 1.0],
    };
    let block_state_id = match data.get(BLOCK_DISPLAY_DATA_BLOCK_STATE_ID) {
        EntityValue::BlockState(id) => u16::try_from(*id).unwrap_or(0),
        _ => 0,
    };
    let item = match &entity.behavior {
        Behavior::Display(DisplayState::Item(held)) if !held.stack.is_empty() => {
            Some(Box::new(held.stack.clone()))
        }
        _ => None,
    };
    let item_display_mode = data.byte(ITEM_DISPLAY_DATA_ITEM_DISPLAY_ID);
    let text = display::text::text(entity)
        .map(component::encode)
        .unwrap_or_else(|| Tag::String(String::new()));
    let style_flags = data.byte(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID);
    let alignment = if style_flags & STYLE_ALIGN_LEFT != 0 {
        1
    } else if style_flags & STYLE_ALIGN_RIGHT != 0 {
        2
    } else {
        0
    };
    let interaction_state = interaction::state(entity);
    Some(DisplayEntitySnapshot {
        transform: DisplayTransformWire {
            translation,
            scale,
            left_rotation,
            right_rotation,
        },
        interpolation_duration: data.int(DISPLAY_DATA_TRANSFORMATION_INTERPOLATION_DURATION_ID),
        interpolation_start: data
            .int(DISPLAY_DATA_TRANSFORMATION_INTERPOLATION_START_DELTA_TICKS_ID),
        teleport_duration: data.int(DISPLAY_DATA_POS_ROT_INTERPOLATION_DURATION_ID),
        billboard: data.byte(DISPLAY_DATA_BILLBOARD_RENDER_CONSTRAINTS_ID),
        view_range: match data.get(DISPLAY_DATA_VIEW_RANGE_ID) {
            EntityValue::Float(v) => *v,
            _ => 1.0,
        },
        shadow_radius: match data.get(DISPLAY_DATA_SHADOW_RADIUS_ID) {
            EntityValue::Float(v) => *v,
            _ => 0.0,
        },
        shadow_strength: match data.get(DISPLAY_DATA_SHADOW_STRENGTH_ID) {
            EntityValue::Float(v) => *v,
            _ => 1.0,
        },
        display_width: match data.get(DISPLAY_DATA_WIDTH_ID) {
            EntityValue::Float(v) => *v,
            _ => 0.0,
        },
        display_height: match data.get(DISPLAY_DATA_HEIGHT_ID) {
            EntityValue::Float(v) => *v,
            _ => 0.0,
        },
        glow_color_override: data.int(DISPLAY_DATA_GLOW_COLOR_OVERRIDE_ID),
        brightness: data.int(DISPLAY_DATA_BRIGHTNESS_OVERRIDE_ID),
        block_state_id,
        item,
        item_display_mode,
        text,
        line_width: data.int(TEXT_DISPLAY_DATA_LINE_WIDTH_ID),
        background: data.int(TEXT_DISPLAY_DATA_BACKGROUND_COLOR_ID),
        text_opacity: data.byte(TEXT_DISPLAY_DATA_TEXT_OPACITY_ID) as i8,
        shadow: style_flags & STYLE_SHADOW != 0,
        see_through: style_flags & STYLE_SEE_THROUGH != 0,
        default_background: style_flags & STYLE_DEFAULT_BACKGROUND != 0,
        alignment,
        interaction_width: match data.get(INTERACTION_DATA_WIDTH_ID) {
            EntityValue::Float(v) => *v,
            _ => 1.0,
        },
        interaction_height: match data.get(INTERACTION_DATA_HEIGHT_ID) {
            EntityValue::Float(v) => *v,
            _ => 1.0,
        },
        interaction_response: data.boolean(INTERACTION_DATA_RESPONSE_ID),
        last_attacker: interaction_state
            .and_then(|s| s.attack.as_ref().map(|action| action.player)),
        last_interaction: interaction_state
            .and_then(|s| s.interaction.as_ref().map(|action| action.player)),
    })
}

fn apply_display_mutation(entity: &mut Entity, mutation: DisplayMutation) -> bool {
    let is_display_or_interaction = matches!(
        entity.behavior,
        Behavior::Display(_) | Behavior::Interaction(_)
    );
    if !is_display_or_interaction {
        return false;
    }
    let vector = i32::from(VECTOR3);
    let quaternion = i32::from(QUATERNION);
    match mutation {
        DisplayMutation::Transformation(t) => {
            entity.data.set(
                DISPLAY_DATA_TRANSLATION_ID,
                EntityValue::Floats3(vector, t.translation),
            );
            entity.data.set(
                DISPLAY_DATA_LEFT_ROTATION_ID,
                EntityValue::Floats4(quaternion, t.left_rotation),
            );
            entity
                .data
                .set(DISPLAY_DATA_SCALE_ID, EntityValue::Floats3(vector, t.scale));
            entity.data.set(
                DISPLAY_DATA_RIGHT_ROTATION_ID,
                EntityValue::Floats4(quaternion, t.right_rotation),
            );
        }
        DisplayMutation::InterpolationDuration(ticks) => {
            entity.data.set(
                DISPLAY_DATA_TRANSFORMATION_INTERPOLATION_DURATION_ID,
                EntityValue::Int(ticks),
            );
        }
        DisplayMutation::InterpolationStart(ticks) => {
            entity.data.replace(
                DISPLAY_DATA_TRANSFORMATION_INTERPOLATION_START_DELTA_TICKS_ID,
                EntityValue::Int(ticks),
            );
        }
        DisplayMutation::TeleportDuration(ticks) => {
            entity.data.set(
                DISPLAY_DATA_POS_ROT_INTERPOLATION_DURATION_ID,
                EntityValue::Int(ticks.clamp(0, 59)),
            );
        }
        DisplayMutation::Billboard(mode) => {
            entity.data.set(
                DISPLAY_DATA_BILLBOARD_RENDER_CONSTRAINTS_ID,
                EntityValue::Byte(mode.min(3)),
            );
        }
        DisplayMutation::ViewRange(range) => {
            entity
                .data
                .set(DISPLAY_DATA_VIEW_RANGE_ID, EntityValue::Float(range));
        }
        DisplayMutation::ShadowRadius(radius) => {
            entity
                .data
                .set(DISPLAY_DATA_SHADOW_RADIUS_ID, EntityValue::Float(radius));
        }
        DisplayMutation::ShadowStrength(strength) => {
            entity.data.set(
                DISPLAY_DATA_SHADOW_STRENGTH_ID,
                EntityValue::Float(strength),
            );
        }
        DisplayMutation::DisplayWidth(width) => {
            entity
                .data
                .set(DISPLAY_DATA_WIDTH_ID, EntityValue::Float(width));
        }
        DisplayMutation::DisplayHeight(height) => {
            entity
                .data
                .set(DISPLAY_DATA_HEIGHT_ID, EntityValue::Float(height));
        }
        DisplayMutation::GlowColorOverride(color) => {
            entity
                .data
                .set(DISPLAY_DATA_GLOW_COLOR_OVERRIDE_ID, EntityValue::Int(color));
        }
        DisplayMutation::Brightness(packed) => {
            entity.data.set(
                DISPLAY_DATA_BRIGHTNESS_OVERRIDE_ID,
                EntityValue::Int(packed),
            );
        }
        DisplayMutation::BlockStateId(id) => {
            let state_id = BlockState::from_id(id).map_or(i32::from(id), |s| i32::from(s.id()));
            entity.data.set(
                BLOCK_DISPLAY_DATA_BLOCK_STATE_ID,
                EntityValue::BlockState(state_id),
            );
        }
        DisplayMutation::Item(stack) => {
            let item = stack
                .map(|b| *b)
                .unwrap_or_else(|| ItemStack::new(0, 0, Patch::default()));
            display::set_item(entity, item, true);
        }
        DisplayMutation::ItemDisplayMode(mode) => {
            entity
                .data
                .set(ITEM_DISPLAY_DATA_ITEM_DISPLAY_ID, EntityValue::Byte(mode));
        }
        DisplayMutation::Text(tag) => {
            let comp = component_from_tag(&tag);
            display::text::set_text(entity, comp);
        }
        DisplayMutation::LineWidth(width) => {
            entity
                .data
                .set(TEXT_DISPLAY_DATA_LINE_WIDTH_ID, EntityValue::Int(width));
        }
        DisplayMutation::Background(argb) => {
            entity.data.set(
                TEXT_DISPLAY_DATA_BACKGROUND_COLOR_ID,
                EntityValue::Int(argb),
            );
        }
        DisplayMutation::TextOpacity(opacity) => {
            entity.data.set(
                TEXT_DISPLAY_DATA_TEXT_OPACITY_ID,
                EntityValue::Byte(opacity as u8),
            );
        }
        DisplayMutation::Shadow(shadow) => {
            let mut flags = entity.data.byte(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID);
            if shadow {
                flags |= STYLE_SHADOW;
            } else {
                flags &= !STYLE_SHADOW;
            }
            entity
                .data
                .set(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID, EntityValue::Byte(flags));
        }
        DisplayMutation::SeeThrough(see_through) => {
            let mut flags = entity.data.byte(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID);
            if see_through {
                flags |= STYLE_SEE_THROUGH;
            } else {
                flags &= !STYLE_SEE_THROUGH;
            }
            entity
                .data
                .set(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID, EntityValue::Byte(flags));
        }
        DisplayMutation::DefaultBackground(default_bg) => {
            let mut flags = entity.data.byte(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID);
            if default_bg {
                flags |= STYLE_DEFAULT_BACKGROUND;
            } else {
                flags &= !STYLE_DEFAULT_BACKGROUND;
            }
            entity
                .data
                .set(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID, EntityValue::Byte(flags));
        }
        DisplayMutation::Alignment(align) => {
            let mut flags = entity.data.byte(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID)
                & !(STYLE_ALIGN_LEFT | STYLE_ALIGN_RIGHT);
            match align {
                1 => flags |= STYLE_ALIGN_LEFT,
                2 => flags |= STYLE_ALIGN_RIGHT,
                _ => {}
            }
            entity
                .data
                .set(TEXT_DISPLAY_DATA_STYLE_FLAGS_ID, EntityValue::Byte(flags));
        }
        DisplayMutation::InteractionWidth(width) => {
            entity
                .data
                .set(INTERACTION_DATA_WIDTH_ID, EntityValue::Float(width));
        }
        DisplayMutation::InteractionHeight(height) => {
            entity
                .data
                .set(INTERACTION_DATA_HEIGHT_ID, EntityValue::Float(height));
        }
        DisplayMutation::InteractionResponse(response) => {
            entity
                .data
                .set(INTERACTION_DATA_RESPONSE_ID, EntityValue::Bool(response));
        }
    }
    true
}

fn be_items_slice(be: &BlockEntity) -> Option<&[Option<ItemStack>]> {
    match &be.data {
        Data::Furnace(f) => Some(&f.items),
        Data::Brewing(b) => Some(&b.items),
        Data::Jukebox(j) => Some(std::slice::from_ref(&j.item)),
        _ => be.container().map(|c| c.items.as_slice()),
    }
}

fn be_items_slice_mut(be: &mut BlockEntity) -> Option<&mut [Option<ItemStack>]> {
    if matches!(
        be.data,
        Data::Furnace(_) | Data::Brewing(_) | Data::Jukebox(_)
    ) {
        return match &mut be.data {
            Data::Furnace(f) => Some(&mut f.items),
            Data::Brewing(b) => Some(&mut b.items),
            Data::Jukebox(j) => Some(std::slice::from_mut(&mut j.item)),
            _ => None,
        };
    }
    be.container_mut().map(|c| c.items.as_mut_slice())
}

fn format_bind_address(server_ip: &str, port: i32) -> String {
    let trimmed = server_ip.trim();
    if trimmed.is_empty() {
        return format!("0.0.0.0:{port}");
    }
    if let Ok(IpAddr::V6(v6)) = trimmed.parse::<IpAddr>() {
        return format!("[{v6}]:{port}");
    }
    format!("{trimmed}:{port}")
}

impl Game {
    pub(super) fn block_entity_inventory_snapshot(
        &self,
        level_index: usize,
        pos: [i32; 3],
    ) -> Option<Vec<Option<ItemStack>>> {
        let level = self.shared.world.levels.get(level_index)?;
        let be = level.block_entity(pos)?;
        let items = be_items_slice(be)?;
        Some(
            items
                .iter()
                .map(|opt| opt.as_ref().filter(|s| !s.is_empty()).cloned())
                .collect(),
        )
    }

    pub(super) fn block_entity_inventory_swap_slot(
        &mut self,
        level_index: usize,
        pos: [i32; 3],
        slot: usize,
        cleaned: Option<ItemStack>,
    ) -> Option<Option<ItemStack>> {
        let level = self.shared.world.levels.get_mut(level_index)?;
        let be = level.block_entity_mut(pos)?;
        let is_jukebox = matches!(be.data, Data::Jukebox(_));
        if is_jukebox {
            if slot != 0 {
                return None;
            }
            let prev = match &be.data {
                Data::Jukebox(j) => j.item.as_ref().filter(|s| !s.is_empty()).cloned(),
                _ => None,
            };
            level.set_record(pos, cleaned);
            self.plugin_state
                .block_entity_dirty_cleared
                .remove(&(level_index, pos));
            return Some(prev);
        }
        let items = be_items_slice_mut(be)?;
        let target_slot = items.get_mut(slot)?;
        let prev = target_slot.take().filter(|s| !s.is_empty());
        *target_slot = cleaned;
        level.mark_block_entity_unsaved(pos);
        level.block_entity_changed(pos);
        self.plugin_state
            .block_entity_dirty_cleared
            .remove(&(level_index, pos));
        Some(prev)
    }

    pub(super) fn block_entity_inventory_clear(
        &mut self,
        level_index: usize,
        pos: [i32; 3],
    ) -> bool {
        let Some(level) = self.shared.world.levels.get_mut(level_index) else {
            return false;
        };
        let Some(be) = level.block_entity_mut(pos) else {
            return false;
        };
        if matches!(be.data, Data::Jukebox(_)) {
            level.set_record(pos, None);
            self.plugin_state
                .block_entity_dirty_cleared
                .remove(&(level_index, pos));
            return true;
        }
        let Some(items) = be_items_slice_mut(be) else {
            return false;
        };
        items.fill(None);
        level.mark_block_entity_unsaved(pos);
        level.block_entity_changed(pos);
        self.plugin_state
            .block_entity_dirty_cleared
            .remove(&(level_index, pos));
        true
    }

    pub(super) fn block_entity_inventory_set_all(
        &mut self,
        level_index: usize,
        pos: [i32; 3],
        new_items: Vec<Option<ItemStack>>,
    ) -> bool {
        let Some(level) = self.shared.world.levels.get_mut(level_index) else {
            return false;
        };
        let Some(be) = level.block_entity_mut(pos) else {
            return false;
        };
        if matches!(be.data, Data::Jukebox(_)) {
            let record = new_items
                .into_iter()
                .next()
                .flatten()
                .filter(|s| !s.is_empty());
            level.set_record(pos, record);
            self.plugin_state
                .block_entity_dirty_cleared
                .remove(&(level_index, pos));
            return true;
        }
        let Some(items) = be_items_slice_mut(be) else {
            return false;
        };
        for (slot, dst) in items.iter_mut().enumerate() {
            *dst = new_items
                .get(slot)
                .and_then(Clone::clone)
                .filter(|s| !s.is_empty());
        }
        level.mark_block_entity_unsaved(pos);
        level.block_entity_changed(pos);
        self.plugin_state
            .block_entity_dirty_cleared
            .remove(&(level_index, pos));
        true
    }

    fn sync_entity_dirty(&mut self, level: usize, id: i32) {
        let (dirty_data, dirty_attrs) = {
            let Some(entity) = self.entities[level].get_mut(id) else {
                return;
            };
            let dirty_data = entity.data.pack_dirty(entity.id);
            let dirty_attrs = match &mut entity.behavior {
                Behavior::Mob(mob) => mob.living.attributes.take_dirty(id),
                _ => None,
            };
            (dirty_data, dirty_attrs)
        };
        if let Some(dirty) = dirty_data {
            self.send_to_entity_trackers(level, id, &dirty);
        }
        if let Some(pkt) = dirty_attrs {
            self.send_to_entity_trackers(level, id, &pkt);
        }
    }

    pub(super) fn sync_player_dirty(&mut self, conn_id: ConnectionId) {
        let Some(peer) = self.peers.get_mut(&conn_id) else {
            return;
        };
        let Listener::Play(player) = &mut peer.listener else {
            return;
        };
        let level = player.level_index();
        let entity_id = player.entity_id();
        let pkt = player.pack_dirty_entity_data_packet();
        player.sync_attributes_live(&peer.commands);
        if let Some(pkt) = pkt {
            send(&peer.commands, pkt.clone());
            self.send_to_entity_trackers(level, entity_id, &pkt);
        }
    }

    fn player_entity_snapshot(
        &self,
        conn_id: ConnectionId,
        player: &PlayListener,
        depth: u8,
    ) -> EntitySnapshot {
        let level_index = player.level_index();
        let world_name = self
            .shared
            .world
            .levels
            .get(level_index)
            .map_or_else(|| "overworld".to_owned(), |l| l.name.clone());
        let dims = player.dimensions(&self.shared);
        let rot = player.rotation();
        let vehicle = if depth < 2
            && let Some(vid) = player.vehicle()
        {
            self.entity_snapshot_by_id(level_index, vid, depth + 1)
                .map(Box::new)
        } else {
            None
        };
        EntitySnapshot {
            entity_id: player.entity_id(),
            uuid: player.uuid(),
            entity_type: "minecraft:player".to_owned(),
            level_index,
            world_name,
            position: player.position(),
            velocity: player.known_movement(),
            yaw: rot[0],
            pitch: rot[1],
            head_yaw: player.head_yaw(),
            eye_height: dims.eye_height,
            width: dims.width,
            height: dims.height,
            on_ground: player.is_on_ground(),
            sneaking: player.is_sneaking(),
            sprinting: player.is_sprinting(),
            swimming: player.entity_swimming(),
            glowing: player.entity_glowing(),
            invisible: player.is_invisible(),
            fall_flying: player.entity_fall_flying(),
            silent: player.silent(),
            no_gravity: player.entity_no_gravity(),
            invulnerable: player.entity_invulnerable(),
            on_fire: player.entity_on_fire(),
            has_visual_fire: player.entity_has_visual_fire(),
            fire_ticks: player.entity_fire_ticks(),
            air: player.entity_air(),
            max_air: PLAYER_MAX_AIR,
            fall_distance: player.fall_distance() as f32,
            portal_cooldown: player.entity_portal_cooldown(),
            ticks_lived: player.entity_ticks_lived(),
            pose: player.entity_pose_id(),
            name: player.profile.name.clone(),
            custom_name: player.entity_custom_name_tag(),
            custom_name_visible: player.entity_custom_name_visible(),
            vehicle,
            passengers: Vec::new(),
            in_water: player.entity_in_water(),
            in_lava: player.entity_in_lava(),
            is_living: true,
            is_mob: false,
            player_snapshot: Some(self.player_snapshot_for(conn_id, player)),
        }
    }

    fn world_entity_snapshot(
        &self,
        level_index: usize,
        entity: &Entity,
        depth: u8,
    ) -> EntitySnapshot {
        let world_name = self
            .shared
            .world
            .levels
            .get(level_index)
            .map_or_else(|| "overworld".to_owned(), |l| l.name.clone());
        let dims = entity.size();
        let data = &entity.data;
        let vehicle = if depth < 2
            && let Some(vid) = entity.vehicle
        {
            self.entity_snapshot_by_id(level_index, vid, depth + 1)
                .map(Box::new)
        } else {
            None
        };
        let passengers = if depth < 2 {
            entity
                .passengers
                .iter()
                .filter_map(|&pid| self.entity_snapshot_by_id(level_index, pid, depth + 1))
                .collect()
        } else {
            Vec::new()
        };
        let is_mob = matches!(entity.behavior, Behavior::Mob(_));
        let name = entity
            .custom_name
            .as_ref()
            .map(|c| plain_text(&component::encode(c)))
            .unwrap_or_else(|| entity.definition().name.to_owned());
        EntitySnapshot {
            entity_id: entity.id,
            uuid: entity.uuid,
            entity_type: entity.definition().name.to_owned(),
            level_index,
            world_name,
            position: entity.body.position,
            velocity: entity.body.delta,
            yaw: entity.body.rotation[0],
            pitch: entity.body.rotation[1],
            head_yaw: entity.body.head,
            eye_height: dims.eye_height,
            width: dims.width,
            height: dims.height,
            on_ground: entity.body.on_ground,
            sneaking: data.flag(SHIFT_KEY_FLAG),
            sprinting: data.flag(SPRINTING_FLAG),
            swimming: data.flag(SWIMMING_FLAG),
            glowing: data.flag(GLOWING_FLAG),
            invisible: data.flag(INVISIBLE_FLAG),
            fall_flying: data.flag(FALL_FLYING_FLAG),
            silent: data.boolean(SILENT),
            no_gravity: data.boolean(NO_GRAVITY),
            invulnerable: entity.invulnerable,
            on_fire: entity.fire_ticks > 0 || entity.has_visual_fire,
            has_visual_fire: entity.has_visual_fire,
            fire_ticks: entity.fire_ticks,
            air: data.air(),
            max_air: PLAYER_MAX_AIR,
            fall_distance: entity.body.fall_distance as f32,
            portal_cooldown: u32::try_from(entity.portal_cooldown.max(0)).unwrap_or(0),
            ticks_lived: entity.tick_count,
            pose: data.pose(),
            name,
            custom_name: entity.custom_name.as_ref().map(component::encode),
            custom_name_visible: data.boolean(CUSTOM_NAME_VISIBLE),
            vehicle,
            passengers,
            in_water: entity.wetness.in_water(),
            in_lava: entity.wetness.in_lava(),
            is_living: is_mob,
            is_mob,
            player_snapshot: None,
        }
    }

    fn entity_snapshot_by_id(
        &self,
        level_index: usize,
        entity_id: i32,
        depth: u8,
    ) -> Option<EntitySnapshot> {
        let store = self.entities.get(level_index)?;
        if let Some(conn_id) = store.player_connection(entity_id) {
            let player = self.player(conn_id)?;
            return Some(self.player_entity_snapshot(conn_id, player, depth));
        }
        store
            .get(entity_id)
            .map(|entity| self.world_entity_snapshot(level_index, entity, depth))
    }

    fn entity_snapshot_for_target(&self, target: EntityTarget) -> Option<EntitySnapshot> {
        match target {
            EntityTarget::Player(conn_id) => {
                let player = self.player(conn_id)?;
                Some(self.player_entity_snapshot(conn_id, player, 0))
            }
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => self.entity_snapshot_by_id(level_index, entity_id, 0),
        }
    }

    fn entity_uuid_for_target(&self, target: EntityTarget) -> Option<u128> {
        match target {
            EntityTarget::Player(conn_id) => self.player(conn_id).map(PlayListener::uuid),
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => {
                let store = self.entities.get(level_index)?;
                if let Some(conn_id) = store.player_connection(entity_id) {
                    return self.player(conn_id).map(PlayListener::uuid);
                }
                store.get(entity_id).map(|e| e.uuid)
            }
        }
    }

    fn resolve_target_id_in_level(
        &self,
        target: EntityTarget,
        expected_level: usize,
    ) -> Option<i32> {
        match target {
            EntityTarget::Player(conn_id) => {
                let player = self.player(conn_id)?;
                (player.level_index() == expected_level).then_some(player.entity_id())
            }
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => (level_index == expected_level).then_some(entity_id),
        }
    }

    fn spawn_entity_query(
        &mut self,
        level: usize,
        entity_type: &str,
        pos: [f64; 3],
    ) -> Option<EntitySnapshot> {
        if level >= self.shared.world.levels.len() {
            return None;
        }
        let kind = entity_type_id(entity_type)?;
        let definition = &entity_types()[kind];
        if !definition.summon {
            return None;
        }
        let mut tag = Compound::new();
        tag.insert("id".to_owned(), Tag::String(definition.name.to_owned()));
        let mut tree = load_tree(kind, &tag, Some(pos), &mut self.shared)?;
        let jockey = {
            let Shared {
                world, entity_ids, ..
            } = &mut self.shared;
            let mut host = StoreHost {
                store: &self.entities[level],
                ids: entity_ids,
                jockey: None,
            };
            mob::finalize_spawn(
                &mut tree[0],
                world,
                level,
                mob::SpawnReason::Command,
                &mut host,
            );
            host.jockey
        };
        self.play_copper_spawn_sound(level, &tree[0]);
        if tree
            .iter()
            .any(|entity| self.entities[level].has_uuid(entity.uuid))
        {
            return None;
        }
        if let Some(rider) = self.seat_jockey(level, &mut tree[0], jockey) {
            tree.push(rider);
        }
        let spawned_id = tree[0].id;
        for entity in tree {
            if !entity.removed {
                self.spawn_entity(level, entity);
            }
        }
        self.entity_snapshot_by_id(level, spawned_id, 0)
    }

    fn raycast_block_in_level(
        &self,
        level_index: usize,
        start: [f64; 3],
        end: [f64; 3],
        include_fluids: bool,
    ) -> Option<RaycastBlockHit> {
        let level = self.shared.world.levels.get(level_index)?;
        let fluid = if include_fluids {
            ClipFluid::Any
        } else {
            ClipFluid::None
        };
        let hit = level.clip_with(start, end, ClipBlock::Outline, fluid);
        (!hit.miss).then(|| RaycastBlockHit {
            pos: hit.pos,
            face: direction_to_u8(hit.direction),
            hit_pos: hit.location,
        })
    }

    fn raycast_entities_in_level(
        &self,
        level_index: usize,
        start: [f64; 3],
        end: [f64; 3],
        exclude_entity_id: Option<i32>,
    ) -> Vec<RaycastEntityHit> {
        let Some(store) = self.entities.get(level_index) else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        for entity in store.all() {
            if exclude_entity_id == Some(entity.id) {
                continue;
            }
            if let Some(hit_pos) = entity.bounding_box().clip(start, end) {
                let distance = dist(start, hit_pos);
                hits.push(RaycastEntityHit {
                    entity: self.world_entity_snapshot(level_index, entity, 0),
                    hit_pos,
                    distance,
                });
            }
        }
        for (conn_id, player) in self.in_game() {
            if player.level_index() != level_index || exclude_entity_id == Some(player.entity_id())
            {
                continue;
            }
            if let Some(hit_pos) = player.bounding_box(&self.shared).clip(start, end) {
                let distance = dist(start, hit_pos);
                hits.push(RaycastEntityHit {
                    entity: self.player_entity_snapshot(conn_id, player, 0),
                    hit_pos,
                    distance,
                });
            }
        }
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        hits
    }

    fn aim_for_target(&self, target: EntityTarget) -> Option<(usize, i32, [f64; 3], [f64; 3])> {
        match target {
            EntityTarget::Player(conn_id) => {
                let player = self.player(conn_id)?;
                let aim = player.aim(&self.shared);
                Some((player.level_index(), player.entity_id(), aim.eye, aim.look))
            }
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => {
                let store = self.entities.get(level_index)?;
                if let Some(conn_id) = store.player_connection(entity_id) {
                    let player = self.player(conn_id)?;
                    let aim = player.aim(&self.shared);
                    return Some((level_index, entity_id, aim.eye, aim.look));
                }
                let entity = store.get(entity_id)?;
                let aim = entity.aim();
                Some((level_index, entity_id, aim.eye, aim.look))
            }
        }
    }

    pub(super) fn query_entity_and_block_entity(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::SpawnEntity {
                level,
                entity_type,
                pos,
            } => HostReply::Entity(
                self.spawn_entity_query(level, &entity_type, pos)
                    .map(Box::new),
            ),
            HostQuery::WorldGetEntities(level) => {
                if level >= self.shared.world.levels.len() {
                    return HostReply::Entities(Vec::new());
                }
                let mut list: Vec<EntitySnapshot> = self.entities[level]
                    .all()
                    .map(|entity| self.world_entity_snapshot(level, entity, 0))
                    .collect();
                for (conn_id, player) in self.in_game() {
                    if player.level_index() == level {
                        list.push(self.player_entity_snapshot(conn_id, player, 0));
                    }
                }
                HostReply::Entities(list)
            }
            HostQuery::GetEntity(target) => {
                HostReply::Entity(self.entity_snapshot_for_target(target).map(Box::new))
            }
            HostQuery::EntityGetNearby {
                target,
                half_extents,
            } => {
                let Some(center) = self.entity_snapshot_for_target(target) else {
                    return HostReply::Entities(Vec::new());
                };
                let Some(store) = self.entities.get(center.level_index) else {
                    return HostReply::Entities(Vec::new());
                };
                let area = Aabb::new(
                    [
                        center.position[0] - half_extents[0],
                        center.position[1] - half_extents[1],
                        center.position[2] - half_extents[2],
                    ],
                    [
                        center.position[0] + half_extents[0],
                        center.position[1] + half_extents[1],
                        center.position[2] + half_extents[2],
                    ],
                );
                let mut out = Vec::new();
                for id in store.search_with_players(&area) {
                    if id == center.entity_id {
                        continue;
                    }
                    if let Some(snap) = self.entity_snapshot_by_id(center.level_index, id, 0) {
                        out.push(snap);
                    }
                }
                HostReply::Entities(out)
            }
            HostQuery::EntityGetCustomData {
                target,
                namespace,
                key,
            } => {
                let reply = self
                    .entity_uuid_for_target(target)
                    .and_then(|uuid| {
                        self.plugin_state
                            .entity_custom_data
                            .get(&(uuid, namespace, key))
                            .cloned()
                    })
                    .map(Box::new);
                HostReply::CustomData(reply)
            }
            HostQuery::EntityHasCustomData {
                target,
                namespace,
                key,
            } => {
                let has = self.entity_uuid_for_target(target).is_some_and(|uuid| {
                    self.plugin_state
                        .entity_custom_data
                        .contains_key(&(uuid, namespace, key))
                });
                HostReply::Bool(has)
            }
            HostQuery::MutateEntity { target, mutation } => {
                HostReply::Bool(self.apply_entity_mutation(target, *mutation))
            }
            HostQuery::GetLiving(target) => self.query_living_snapshot(target),
            HostQuery::LivingGetAttribute { target, attribute } => {
                self.query_living_attribute(target, &attribute)
            }
            HostQuery::LivingGetEquipment { target, slot } => {
                self.query_living_equipment(target, slot)
            }
            HostQuery::GetMob(target) => self.query_mob_snapshot(target),
            HostQuery::MobCanReach {
                target,
                pos,
                max_distance,
            } => HostReply::Bool(self.query_mob_can_reach(target, pos, max_distance)),
            HostQuery::MobGetPathfindingMalus { target, node_type } => {
                HostReply::F32(self.query_mob_malus(target, node_type))
            }
            HostQuery::RaycastBlock {
                level,
                start,
                end,
                include_fluids,
            } => HostReply::RaycastBlock(self.raycast_block_in_level(
                level,
                start,
                end,
                include_fluids,
            )),
            HostQuery::RaycastEntities {
                level,
                start,
                end,
                exclude_entity_id,
            } => HostReply::RaycastEntities(self.raycast_entities_in_level(
                level,
                start,
                end,
                exclude_entity_id,
            )),
            HostQuery::EntityRaycastBlock {
                target,
                max_distance,
                include_fluids,
            } => {
                let Some((level, _, eye, look)) = self.aim_for_target(target) else {
                    return HostReply::RaycastBlock(None);
                };
                let end = [
                    eye[0] + look[0] * max_distance,
                    eye[1] + look[1] * max_distance,
                    eye[2] + look[2] * max_distance,
                ];
                HostReply::RaycastBlock(self.raycast_block_in_level(
                    level,
                    eye,
                    end,
                    include_fluids,
                ))
            }
            HostQuery::EntityRaycastEntity {
                target,
                max_distance,
            } => {
                let Some((level, self_id, eye, look)) = self.aim_for_target(target) else {
                    return HostReply::RaycastEntities(Vec::new());
                };
                let end = [
                    eye[0] + look[0] * max_distance,
                    eye[1] + look[1] * max_distance,
                    eye[2] + look[2] * max_distance,
                ];
                HostReply::RaycastEntities(self.raycast_entities_in_level(
                    level,
                    eye,
                    end,
                    Some(self_id),
                ))
            }
            HostQuery::GetBlockEntity { level, pos } => {
                let is_dirty = !self
                    .plugin_state
                    .block_entity_dirty_cleared
                    .contains(&(level, pos));
                let snap = self.shared.world.levels.get(level).and_then(|lvl| {
                    lvl.block_entity(pos)
                        .map(|be| Box::new(block_entity_snapshot(level, lvl, be, is_dirty)))
                });
                HostReply::BlockEntity(snap)
            }
            HostQuery::GetBlockEntityNbt { level, pos } => {
                let bytes = self.shared.world.levels.get(level).and_then(|lvl| {
                    lvl.block_entity(pos).map(|be| {
                        let tag = be.save_without_metadata();
                        let mut out = Vec::new();
                        let _ = write_named(&tag, &mut out);
                        out
                    })
                });
                HostReply::Bytes(bytes)
            }
            HostQuery::SetBlockEntityNbt { level, pos, nbt } => {
                let Some(lvl) = self.shared.world.levels.get_mut(level) else {
                    return HostReply::Result(Err(format!("unknown level index {level}")));
                };
                let Some(be) = lvl.block_entity_mut(pos) else {
                    return HostReply::Result(Err("no block entity at position".to_owned()));
                };
                let mut acc = Accounter::default_quota();
                let compound = match read_named(&nbt, &mut acc) {
                    Ok(c) => c,
                    Err(err) => return HostReply::Result(Err(format!("invalid NBT: {err:?}"))),
                };
                be.load(&compound, Loading::InLevel);
                lvl.mark_block_entity_unsaved(pos);
                lvl.block_entity_changed(pos);
                self.plugin_state
                    .block_entity_dirty_cleared
                    .remove(&(level, pos));
                HostReply::Result(Ok(()))
            }
            HostQuery::BlockEntityGetCustomData {
                level,
                pos,
                namespace,
                key,
            } => {
                let exists = self
                    .shared
                    .world
                    .levels
                    .get(level)
                    .and_then(|lvl| lvl.block_entity(pos))
                    .is_some();
                if !exists {
                    return HostReply::CustomData(None);
                }
                HostReply::CustomData(
                    self.plugin_state
                        .block_entity_custom_data
                        .get(&(level, pos, namespace, key))
                        .cloned()
                        .map(Box::new),
                )
            }
            HostQuery::BlockEntityHasCustomData {
                level,
                pos,
                namespace,
                key,
            } => {
                let has = self
                    .shared
                    .world
                    .levels
                    .get(level)
                    .and_then(|lvl| lvl.block_entity(pos))
                    .is_some()
                    && self
                        .plugin_state
                        .block_entity_custom_data
                        .contains_key(&(level, pos, namespace, key));
                HostReply::Bool(has)
            }
            HostQuery::BlockEntityMapGet { level, pos } => {
                let data = self
                    .plugin_state
                    .block_entity_maps
                    .get(&(level, pos))
                    .cloned()
                    .unwrap_or_default();
                HostReply::MapData(data)
            }
            HostQuery::MutateBlockEntity {
                level,
                pos,
                mutation,
            } => self.mutate_block_entity(level, pos, *mutation),
            HostQuery::GetDisplayEntity(target) => {
                let snap = match target {
                    EntityTarget::Entity {
                        level_index,
                        entity_id,
                    } => self
                        .entities
                        .get(level_index)
                        .and_then(|store| store.get(entity_id))
                        .and_then(display_snapshot_from_entity)
                        .map(Box::new),
                    EntityTarget::Player(_) => None,
                };
                HostReply::DisplayEntity(snap)
            }
            HostQuery::MutateDisplayEntity { target, mutation } => {
                if let EntityTarget::Entity {
                    level_index,
                    entity_id,
                } = target
                    && let Some(entity) = self
                        .entities
                        .get_mut(level_index)
                        .and_then(|store| store.get_mut(entity_id))
                    && apply_display_mutation(entity, *mutation)
                {
                    self.sync_entity_dirty(level_index, entity_id);
                }
                HostReply::Unit
            }
            _ => HostReply::Unavailable,
        }
    }

    fn apply_entity_mutation(&mut self, target: EntityTarget, mutation: EntityMutation) -> bool {
        let mut normalized_target = target;
        if let EntityTarget::Entity {
            level_index,
            entity_id,
        } = target
            && let Some(conn_id) = self
                .entities
                .get(level_index)
                .and_then(|store| store.player_connection(entity_id))
        {
            normalized_target = EntityTarget::Player(conn_id);
        }

        match normalized_target {
            EntityTarget::Player(conn_id) => self.mutate_player_entity(conn_id, mutation),
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => self.mutate_world_entity(level_index, entity_id, mutation),
        }
    }

    fn mutate_player_entity(&mut self, conn_id: ConnectionId, mutation: EntityMutation) -> bool {
        match mutation {
            EntityMutation::Teleport { level_index, pos } => {
                let Some(player) = self.player(conn_id) else {
                    return false;
                };
                let (cur_level, rot) = (player.level_index(), player.rotation());
                if cur_level == level_index {
                    if let Some(peer) = self.peers.get_mut(&conn_id)
                        && let Listener::Play(player) = &mut peer.listener
                    {
                        player.teleport_to(&self.shared, &peer.commands, pos, rot);
                    }
                    return true;
                }
                if level_index >= self.shared.world.levels.len() {
                    return false;
                }
                self.teleport_entity_across_for_player(conn_id, level_index, pos, rot)
            }
            EntityMutation::SetVelocity(vel) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(player) = &mut peer.listener else {
                    return false;
                };
                player.set_velocity_live(&peer.commands, vel);
                true
            }
            EntityMutation::SetCustomName(tag) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_custom_name(&tag);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetCustomNameVisible(visible) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_custom_name_visible(visible);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetInvulnerable(v) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_invulnerable(v);
                    true
                } else {
                    false
                }
            }
            EntityMutation::SetFireTicks(ticks) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_fire_ticks(ticks);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetFallDistance(dist) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_fall_distance(dist);
                    true
                } else {
                    false
                }
            }
            EntityMutation::SetTicksLived(ticks) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_ticks_lived(ticks);
                    true
                } else {
                    false
                }
            }
            EntityMutation::SetSneaking(v) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_sneaking(v);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetSprinting(v) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.set_entity_sprinting(&peer.commands, v);
                self.sync_player_dirty(conn_id);
                true
            }
            EntityMutation::SetSwimming(v) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_swimming(v);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetInvisible(v) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_invisible(v);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetGlowing(v) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_glowing(v);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetFallFlying(v) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_fall_flying(v);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetSilent(v) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_silent(v);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetHasGravity(has_gravity) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_no_gravity(!has_gravity);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetRotation { yaw, pitch } => {
                if let Some(peer) = self.peers.get_mut(&conn_id)
                    && let Listener::Play(p) = &mut peer.listener
                {
                    let pos = p.position();
                    p.set_entity_rotation(yaw, pitch);
                    p.teleport_to(
                        &self.shared,
                        &peer.commands,
                        pos,
                        [yaw, pitch.clamp(-90.0, 90.0)],
                    );
                    return true;
                }
                false
            }
            EntityMutation::SetOnFire(on_fire) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_on_fire(on_fire);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetVisualFire(visual_fire) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_visual_fire(visual_fire);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetPortalCooldown(cd) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_portal_cooldown(cd);
                    true
                } else {
                    false
                }
            }
            EntityMutation::SetRemainingAir(air) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_entity_air(air);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetFreezeTicks(ticks) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_freeze_ticks_live(ticks);
                    self.sync_player_dirty(conn_id);
                    return true;
                }
                false
            }
            EntityMutation::SetVehicle(Some(veh)) => {
                let Some(player) = self.player(conn_id) else {
                    return false;
                };
                let level = player.level_index();
                let Some(vid) = self.resolve_target_id_in_level(veh, level) else {
                    return false;
                };
                self.start_player_riding(conn_id, vid, Mount::Command)
            }
            EntityMutation::SetVehicle(None) => {
                self.stop_player_riding(conn_id);
                true
            }
            EntityMutation::AddPassenger(passenger) => {
                let Some(player) = self.player(conn_id) else {
                    return false;
                };
                let (level, vid) = (player.level_index(), player.entity_id());
                let Some(pid) = self.resolve_target_id_in_level(passenger, level) else {
                    return false;
                };
                if let Some(pconn) = self.entities[level].player_connection(pid) {
                    return self.start_player_riding(pconn, vid, Mount::Command);
                }
                self.start_riding_entity(level, pid, vid);
                true
            }
            EntityMutation::RemovePassenger(passenger) => {
                let Some(player) = self.player(conn_id) else {
                    return false;
                };
                let (level, vid) = (player.level_index(), player.entity_id());
                let Some(pid) = self.resolve_target_id_in_level(passenger, level) else {
                    return false;
                };
                if let Some(pconn) = self.entities[level].player_connection(pid) {
                    self.stop_player_riding(pconn);
                } else {
                    self.dismount_entity(level, pid, vid);
                }
                true
            }
            EntityMutation::EjectPassengers => {
                let Some(player) = self.player(conn_id) else {
                    return false;
                };
                let (level, eid) = (player.level_index(), player.entity_id());
                self.eject_passengers(level, eid);
                true
            }
            EntityMutation::Remove => false,
            EntityMutation::SetCustomData {
                namespace,
                key,
                value,
            } => {
                let Some(uuid) = self.player(conn_id).map(PlayListener::uuid) else {
                    return false;
                };
                self.plugin_state
                    .entity_custom_data
                    .insert((uuid, namespace, key), *value);
                true
            }
            EntityMutation::RemoveCustomData { namespace, key } => {
                let Some(uuid) = self.player(conn_id).map(PlayListener::uuid) else {
                    return false;
                };
                self.plugin_state
                    .entity_custom_data
                    .remove(&(uuid, namespace, key))
                    .is_some()
            }
            EntityMutation::SetHealth(health) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.set_health_live(&peer.commands, health);
                true
            }
            EntityMutation::SetMaxHealth(max_health) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.set_max_health_live(&peer.commands, max_health);
                true
            }
            EntityMutation::Damage {
                amount,
                damage_type,
            } => {
                let Some(level) = self.player(conn_id).map(PlayListener::level_index) else {
                    return false;
                };
                let kind = damage_type_id(&damage_type).unwrap_or_else(|| GENERIC.get());
                let source = DamageSource::of(kind);
                self.trapping_loot(|g| {
                    g.hurt_member(level, Member::Player(conn_id), &source, amount)
                })
                .unwrap_or(false)
            }
            EntityMutation::SetAbsorption(val) => {
                if let Some(p) = self.player_mut(conn_id) {
                    p.set_absorption_live(val);
                    true
                } else {
                    false
                }
            }
            EntityMutation::SetAttributeBase { attribute, value } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.set_attribute_base(&peer.commands, &attribute, value)
            }
            EntityMutation::AddAttributeModifier {
                attribute,
                modifier,
            } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.add_attribute_modifier(
                    &peer.commands,
                    &attribute,
                    &modifier.id,
                    modifier.amount,
                    modifier.operation,
                )
            }
            EntityMutation::RemoveAttributeModifier { attribute, id } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.remove_attribute_modifier(&peer.commands, &attribute, &id)
            }
            EntityMutation::ResetAttribute(attribute) => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.reset_attribute(&peer.commands, &attribute)
            }
            EntityMutation::ResetAllAttributes => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                p.reset_all_attributes(&peer.commands);
                true
            }
            EntityMutation::SetEquipment { slot, item } => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                let packets = p.set_living_equip_slot_live(
                    &peer.commands,
                    &self.shared,
                    slot,
                    item.map(|b| *b),
                );
                self.broadcast_from(conn_id, &packets);
                self.sync_active_plugin_gui(conn_id);
                true
            }
            EntityMutation::ClearEquipment => {
                let Some(peer) = self.peers.get_mut(&conn_id) else {
                    return false;
                };
                let Listener::Play(p) = &mut peer.listener else {
                    return false;
                };
                let packets = p.clear_living_equipment_live(&peer.commands, &self.shared);
                self.broadcast_from(conn_id, &packets);
                self.sync_active_plugin_gui(conn_id);
                true
            }
            EntityMutation::SendSystemMessage(tag) => {
                if let Some(peer) = self.peers.get(&conn_id)
                    && let Listener::Play(p) = &peer.listener
                {
                    p.send_system_message_tag(&peer.commands, &tag);
                    return true;
                }
                false
            }
            EntityMutation::SetAge(_)
            | EntityMutation::AddAiGoal { .. }
            | EntityMutation::ClearAiGoals
            | EntityMutation::SetAiDisabled(_)
            | EntityMutation::SetTarget(_)
            | EntityMutation::NavigateToPos { .. }
            | EntityMutation::NavigateToEntity { .. }
            | EntityMutation::StopNavigation
            | EntityMutation::SetNavigationSpeed(_)
            | EntityMutation::SetPathfindingMalus { .. }
            | EntityMutation::LookAtPos(_)
            | EntityMutation::LookAtEntity(_)
            | EntityMutation::SetMobData(_) => false,
        }
    }

    fn teleport_entity_across_for_player(
        &mut self,
        conn_id: ConnectionId,
        target_level: usize,
        pos: [f64; 3],
        rot: [f32; 2],
    ) -> bool {
        let Some((cur_level, eid)) = self
            .player(conn_id)
            .map(|p| (p.level_index(), p.entity_id()))
        else {
            return false;
        };
        let crossing = Crossing {
            level: target_level,
            position: pos,
            rotation: rot,
            relatives: Relatives::NONE,
            arriving: Arriving::Command,
        };
        self.teleport_entity_across(cur_level, eid, &crossing);
        true
    }

    fn mutate_world_entity(&mut self, level: usize, id: i32, mutation: EntityMutation) -> bool {
        match mutation {
            EntityMutation::Teleport { level_index, pos } => {
                let Some(rot) = self
                    .entities
                    .get(level)
                    .and_then(|s| s.get(id))
                    .map(|e| e.body.rotation)
                else {
                    return false;
                };
                if level == level_index {
                    self.teleport_entity(level, id, pos, rot, Relatives::NONE);
                    return true;
                }
                if level_index >= self.shared.world.levels.len() {
                    return false;
                }
                let crossing = Crossing {
                    level: level_index,
                    position: pos,
                    rotation: rot,
                    relatives: Relatives::NONE,
                    arriving: Arriving::Command,
                };
                self.teleport_entity_across(level, id, &crossing);
                true
            }
            EntityMutation::SetVelocity(vel) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.body.delta = vel;
                entity.sync_velocity = true;
                let pkt = play::set_entity_motion(id, vel);
                self.send_to_entity_trackers(level, id, &pkt);
                true
            }
            EntityMutation::SetCustomName(tag) => {
                let parsed = component::decode(&Decoding::new(), &tag).into_result().ok();
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.set_custom_name(parsed);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetCustomNameVisible(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set(CUSTOM_NAME_VISIBLE, EntityValue::Bool(v));
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetInvulnerable(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.invulnerable = v;
                true
            }
            EntityMutation::SetFireTicks(ticks) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.fire_ticks = ticks;
                entity
                    .data
                    .set_flag(ON_FIRE_FLAG, ticks > 0 || entity.has_visual_fire);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetFallDistance(dist) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.body.fall_distance = f64::from(dist);
                true
            }
            EntityMutation::SetTicksLived(ticks) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.tick_count = ticks;
                true
            }
            EntityMutation::SetSneaking(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set_flag(SHIFT_KEY_FLAG, v);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetSprinting(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set_flag(SPRINTING_FLAG, v);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetSwimming(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set_flag(SWIMMING_FLAG, v);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetInvisible(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set_flag(INVISIBLE_FLAG, v);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetGlowing(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.glowing_tag = v;
                entity.data.set_flag(GLOWING_FLAG, v);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetFallFlying(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set_flag(FALL_FLYING_FLAG, v);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetSilent(v) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set(SILENT, EntityValue::Bool(v));
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetHasGravity(has_gravity) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set(NO_GRAVITY, EntityValue::Bool(!has_gravity));
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetRotation { yaw, pitch } => {
                let Some(pos) = self
                    .entities
                    .get(level)
                    .and_then(|s| s.get(id))
                    .map(|e| e.body.position)
                else {
                    return false;
                };
                self.teleport_entity(
                    level,
                    id,
                    pos,
                    [yaw, pitch.clamp(-90.0, 90.0)],
                    Relatives::NONE,
                );
                true
            }
            EntityMutation::SetOnFire(on_fire) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.fire_ticks = if on_fire {
                    entity.fire_ticks.max(20)
                } else {
                    0
                };
                entity.data.set_flag(
                    ON_FIRE_FLAG,
                    entity.fire_ticks > 0 || entity.has_visual_fire,
                );
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetVisualFire(visual_fire) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.has_visual_fire = visual_fire;
                entity
                    .data
                    .set_flag(ON_FIRE_FLAG, entity.fire_ticks > 0 || visual_fire);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetPortalCooldown(cd) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.portal_cooldown = i32::try_from(cd).unwrap_or(i32::MAX);
                true
            }
            EntityMutation::SetRemainingAir(air) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set_air(air);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetFreezeTicks(ticks) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.data.set(TICKS_FROZEN, EntityValue::Int(ticks));
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetVehicle(Some(veh)) => {
                let Some(vid) = self.resolve_target_id_in_level(veh, level) else {
                    return false;
                };
                self.start_riding_entity(level, id, vid);
                true
            }
            EntityMutation::SetVehicle(None) => {
                self.stop_entity_riding(level, id);
                true
            }
            EntityMutation::AddPassenger(passenger) => {
                let Some(pid) = self.resolve_target_id_in_level(passenger, level) else {
                    return false;
                };
                if let Some(pconn) = self
                    .entities
                    .get(level)
                    .and_then(|s| s.player_connection(pid))
                {
                    return self.start_player_riding(pconn, id, Mount::Command);
                }
                self.start_riding_entity(level, pid, id);
                true
            }
            EntityMutation::RemovePassenger(passenger) => {
                let Some(pid) = self.resolve_target_id_in_level(passenger, level) else {
                    return false;
                };
                if let Some(pconn) = self
                    .entities
                    .get(level)
                    .and_then(|s| s.player_connection(pid))
                {
                    self.stop_player_riding(pconn);
                } else {
                    self.dismount_entity(level, pid, id);
                }
                true
            }
            EntityMutation::EjectPassengers => {
                self.eject_passengers(level, id);
                true
            }
            EntityMutation::Remove => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                entity.removed = true;
                self.discard_entity(level, id);
                true
            }
            EntityMutation::SetCustomData {
                namespace,
                key,
                value,
            } => {
                let Some(uuid) = self
                    .entities
                    .get(level)
                    .and_then(|s| s.get(id))
                    .map(|e| e.uuid)
                else {
                    return false;
                };
                self.plugin_state
                    .entity_custom_data
                    .insert((uuid, namespace, key), *value);
                true
            }
            EntityMutation::RemoveCustomData { namespace, key } => {
                let Some(uuid) = self
                    .entities
                    .get(level)
                    .and_then(|s| s.get(id))
                    .map(|e| e.uuid)
                else {
                    return false;
                };
                self.plugin_state
                    .entity_custom_data
                    .remove(&(uuid, namespace, key))
                    .is_some()
            }
            EntityMutation::SetHealth(health) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                if !matches!(entity.behavior, Behavior::Mob(_)) {
                    return false;
                }
                plugin_data::set_living_health(entity, health);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetMaxHealth(max_health) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                {
                    let Behavior::Mob(mob) = &mut entity.behavior else {
                        return false;
                    };
                    mob.living
                        .attributes
                        .set_base(MAX_HEALTH, f64::from(max_health));
                }
                if plugin_data::living_health(entity) > max_health {
                    plugin_data::set_living_health(entity, max_health);
                }
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::Damage {
                amount,
                damage_type,
            } => {
                if self.entities.get(level).and_then(|s| s.get(id)).is_none() {
                    return false;
                }
                let kind = damage_type_id(&damage_type).unwrap_or_else(|| GENERIC.get());
                let source = DamageSource::of(kind);
                self.trapping_loot(|g| g.hurt_member(level, Member::Entity(id), &source, amount))
                    .unwrap_or(false)
            }
            EntityMutation::SetAbsorption(absorption) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.living.set_absorption(absorption);
                true
            }
            EntityMutation::SetAttributeBase { attribute, value } => {
                let Some(attr_id) =
                    registry("minecraft:attribute").and_then(|r| r.id_of(&attribute))
                else {
                    return false;
                };
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                if !mob.living.attributes.has_attribute(attr_id) {
                    return false;
                }
                mob.living.attributes.set_base(attr_id, value);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::AddAttributeModifier {
                attribute,
                modifier,
            } => {
                let Some(attr_id) =
                    registry("minecraft:attribute").and_then(|r| r.id_of(&attribute))
                else {
                    return false;
                };
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                if !mob.living.attributes.has_attribute(attr_id) {
                    return false;
                }
                mob.living.attributes.add_or_update_transient_modifier(
                    attr_id,
                    &modifier.id,
                    modifier.amount,
                    modifier.operation,
                );
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::RemoveAttributeModifier {
                attribute,
                id: mod_id,
            } => {
                let Some(attr_id) =
                    registry("minecraft:attribute").and_then(|r| r.id_of(&attribute))
                else {
                    return false;
                };
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                let removed = mob.living.attributes.remove_modifier(attr_id, &mod_id);
                if removed {
                    self.sync_entity_dirty(level, id);
                }
                removed
            }
            EntityMutation::ResetAttribute(attribute) => {
                let Some(attr_id) =
                    registry("minecraft:attribute").and_then(|r| r.id_of(&attribute))
                else {
                    return false;
                };
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                let reset = mob.living.attributes.plugin_reset_attribute(attr_id);
                if reset {
                    self.sync_entity_dirty(level, id);
                }
                reset
            }
            EntityMutation::ResetAllAttributes => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.living.attributes.plugin_reset_all();
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetEquipment { slot, item } => {
                let eq_slot = equipment_slot_from_u8(slot);
                let stack = item.map(|b| *b).filter(|s| !s.is_empty());
                let pkt = {
                    let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id))
                    else {
                        return false;
                    };
                    let Behavior::Mob(mob) = &mut entity.behavior else {
                        return false;
                    };
                    mob.equipment.set(eq_slot, stack);
                    let current = mob.equipment.get(eq_slot);
                    play::set_equipment(id, &[slot_packet(eq_slot, current)])
                };
                self.send_to_entity_trackers(level, id, &pkt);
                true
            }
            EntityMutation::ClearEquipment => {
                let pkt = {
                    let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id))
                    else {
                        return false;
                    };
                    let Behavior::Mob(mob) = &mut entity.behavior else {
                        return false;
                    };
                    let mut encoded = Vec::with_capacity(EquipmentSlot::VALUES.len());
                    for slot in EquipmentSlot::VALUES {
                        mob.equipment.set(slot, None);
                        encoded.push(slot_packet(slot, None));
                    }
                    play::set_equipment(id, &encoded)
                };
                self.send_to_entity_trackers(level, id, &pkt);
                true
            }
            EntityMutation::SetAge(age) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                if !matches!(entity.behavior, Behavior::Mob(_)) {
                    return false;
                }
                plugin_data::set_mob_age(entity, age);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SendSystemMessage(_) => false,
            EntityMutation::AddAiGoal { priority, goal } => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                plugin_data::add_builtin_goal(mob, priority, goal);
                true
            }
            EntityMutation::ClearAiGoals => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.selectors.goals.clear();
                true
            }
            EntityMutation::SetAiDisabled(disabled) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                if !matches!(entity.behavior, Behavior::Mob(_)) {
                    return false;
                }
                plugin_data::set_living_no_ai(entity, disabled);
                self.sync_entity_dirty(level, id);
                true
            }
            EntityMutation::SetTarget(opt_target) => {
                let resolved = match opt_target {
                    Some(t) => self.resolve_target_id_in_level(t, level),
                    None => None,
                };
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.target = resolved;
                true
            }
            EntityMutation::NavigateToPos { pos, speed } => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                plugin_data::navigate_to_point(entity, &self.shared.world, level, pos, speed)
            }
            EntityMutation::NavigateToEntity { target, speed } => {
                let Some(pos) = self
                    .entity_snapshot_for_target(target)
                    .filter(|s| s.level_index == level)
                    .map(|s| s.position)
                else {
                    return false;
                };
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                plugin_data::navigate_to_point(entity, &self.shared.world, level, pos, speed)
            }
            EntityMutation::StopNavigation => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.navigation.path.stop();
                true
            }
            EntityMutation::SetNavigationSpeed(speed) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.navigation.path.set_speed_modifier(speed);
                true
            }
            EntityMutation::SetPathfindingMalus { node_type, malus } => {
                let Some(path_type) = PathType::from_id(node_type) else {
                    return false;
                };
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.navigation.malus.set(path_type, malus);
                true
            }
            EntityMutation::LookAtPos(pos) => {
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.controls.look.set_look_at_with(pos, 30.0, 40.0);
                true
            }
            EntityMutation::LookAtEntity(target) => {
                let Some((tlevel, _, eye, _)) = self.aim_for_target(target) else {
                    return false;
                };
                if tlevel != level {
                    return false;
                }
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let Behavior::Mob(mob) = &mut entity.behavior else {
                    return false;
                };
                mob.controls.look.set_look_at_with(eye, 30.0, 40.0);
                true
            }
            EntityMutation::SetMobData(wire) => {
                let game_time = self.shared.world.levels[level].game_time();
                let Some(entity) = self.entities.get_mut(level).and_then(|s| s.get_mut(id)) else {
                    return false;
                };
                let changed = plugin_data::write_mob_data(entity, wire, game_time);
                if changed {
                    self.sync_entity_dirty(level, id);
                }
                changed
            }
        }
    }

    fn resolve_living_entity(&self, target: EntityTarget) -> Option<EntityTarget> {
        match target {
            EntityTarget::Player(conn_id) => Some(EntityTarget::Player(conn_id)),
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => {
                let store = self.entities.get(level_index)?;
                if let Some(conn_id) = store.player_connection(entity_id) {
                    return Some(EntityTarget::Player(conn_id));
                }
                let entity = store.get(entity_id)?;
                matches!(entity.behavior, Behavior::Mob(_)).then_some(target)
            }
        }
    }

    fn query_living_snapshot(&self, target: EntityTarget) -> HostReply {
        let Some(target) = self.resolve_living_entity(target) else {
            return HostReply::Living(None);
        };
        let snap = match target {
            EntityTarget::Player(conn_id) => self.player(conn_id).map(|p| LivingSnapshot {
                health: p.health_value(),
                max_health: p.max_health_value(),
                is_dead: !p.is_alive(),
                absorption: p.absorption_value(),
                age: p.entity_ticks_lived(),
            }),
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => self
                .entities
                .get(level_index)
                .and_then(|s| s.get(entity_id))
                .and_then(|entity| {
                    let mob = mob::state(entity)?;
                    let health = plugin_data::living_health(entity);
                    Some(LivingSnapshot {
                        health,
                        max_health: mob.living.max_health(),
                        is_dead: health <= 0.0 || mob.combat.dead || entity.removed,
                        absorption: mob.living.absorption,
                        age: plugin_data::mob_age(mob),
                    })
                }),
        };
        HostReply::Living(snap.map(Box::new))
    }

    fn query_living_attribute(&self, target: EntityTarget, attribute: &str) -> HostReply {
        let Some(target) = self.resolve_living_entity(target) else {
            return HostReply::Attribute(None);
        };
        let wire = match target {
            EntityTarget::Player(conn_id) => self
                .player(conn_id)
                .and_then(|p| p.attribute_wire(attribute)),
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => registry("minecraft:attribute")
                .and_then(|r| r.id_of(attribute))
                .and_then(|id| {
                    let entity = self.entities.get(level_index)?.get(entity_id)?;
                    let mob = mob::state(entity)?;
                    if !mob.living.attributes.has_attribute(id) {
                        return None;
                    }
                    let modifiers = mob
                        .living
                        .attributes
                        .plugin_modifiers(id)
                        .into_iter()
                        .map(|(id, amount, operation)| AttributeModifierWire {
                            id,
                            amount,
                            operation,
                        })
                        .collect();
                    Some(AttributeWire {
                        value: mob.living.attributes.value(id),
                        base: mob.living.attributes.base(id),
                        modifiers,
                    })
                }),
        };
        HostReply::Attribute(wire.map(Box::new))
    }

    fn query_living_equipment(&self, target: EntityTarget, slot: u8) -> HostReply {
        let Some(target) = self.resolve_living_entity(target) else {
            return HostReply::Item(None);
        };
        let item = match target {
            EntityTarget::Player(conn_id) => {
                self.player(conn_id).and_then(|p| p.living_equip_slot(slot))
            }
            EntityTarget::Entity {
                level_index,
                entity_id,
            } => self
                .entities
                .get(level_index)
                .and_then(|s| s.get(entity_id))
                .and_then(mob::state)
                .and_then(|mob| {
                    mob.equipment
                        .get(equipment_slot_from_u8(slot))
                        .filter(|s| !s.is_empty())
                        .cloned()
                }),
        };
        HostReply::Item(item.map(Box::new))
    }

    fn query_mob_snapshot(&self, target: EntityTarget) -> HostReply {
        let EntityTarget::Entity {
            level_index,
            entity_id,
        } = target
        else {
            return HostReply::Mob(None);
        };
        let Some(entity) = self
            .entities
            .get(level_index)
            .and_then(|s| s.get(entity_id))
        else {
            return HostReply::Mob(None);
        };
        let Some(mob) = mob::state(entity) else {
            return HostReply::Mob(None);
        };
        let game_time = self.shared.world.levels[level_index].game_time();
        let target_snap = mob
            .target
            .and_then(|tid| self.entity_snapshot_by_id(level_index, tid, 0))
            .map(Box::new);
        let snap = MobSnapshot {
            ai_disabled: plugin_data::living_no_ai(entity),
            target: target_snap,
            is_navigating: mob.navigation.path.is_in_progress(),
            has_reached_destination: mob.navigation.path.is_done(),
            freeze_ticks: entity.data.int(TICKS_FROZEN),
            data: plugin_data::read_mob_data(entity, game_time),
        };
        HostReply::Mob(Some(Box::new(snap)))
    }

    fn query_mob_can_reach(
        &mut self,
        target: EntityTarget,
        pos: [f64; 3],
        max_distance: f32,
    ) -> bool {
        let EntityTarget::Entity {
            level_index,
            entity_id,
        } = target
        else {
            return false;
        };
        let Some(entity) = self
            .entities
            .get_mut(level_index)
            .and_then(|s| s.get_mut(entity_id))
        else {
            return false;
        };
        plugin_data::can_reach_point(entity, &self.shared.world, level_index, pos, max_distance)
    }

    fn query_mob_malus(&self, target: EntityTarget, node_type: u8) -> f32 {
        let EntityTarget::Entity {
            level_index,
            entity_id,
        } = target
        else {
            return 0.0;
        };
        let Some(path_type) = PathType::from_id(node_type) else {
            return 0.0;
        };
        let Some(mob) = self
            .entities
            .get(level_index)
            .and_then(|s| s.get(entity_id))
            .and_then(mob::state)
        else {
            return path_type.default_malus();
        };
        mob.navigation.malus.get(path_type)
    }

    fn mutate_block_entity(
        &mut self,
        level_index: usize,
        pos: [i32; 3],
        mutation: BlockEntityMutation,
    ) -> HostReply {
        let Some(level) = self.shared.world.levels.get_mut(level_index) else {
            return HostReply::Unit;
        };
        if level.block_entity(pos).is_none() {
            return HostReply::Unit;
        }
        match mutation {
            BlockEntityMutation::ClearDirty => {
                self.plugin_state
                    .block_entity_dirty_cleared
                    .insert((level_index, pos));
                return HostReply::Unit;
            }
            BlockEntityMutation::SetCustomData {
                namespace,
                key,
                value,
            } => {
                self.plugin_state
                    .block_entity_custom_data
                    .insert((level_index, pos, namespace, key), *value);
            }
            BlockEntityMutation::RemoveCustomData { namespace, key } => {
                self.plugin_state.block_entity_custom_data.remove(&(
                    level_index,
                    pos,
                    namespace,
                    key,
                ));
            }
            BlockEntityMutation::SetSignText { front, text } => {
                if let Some(be) = level.block_entity_mut(pos)
                    && let Data::Sign(sign) = &mut be.data
                {
                    let slot = if front {
                        TextSlot::Front
                    } else {
                        TextSlot::Back
                    };
                    apply_sign_text_wire(sign.text_mut(slot), text);
                }
                level.mark_block_entity_unsaved(pos);
                level.block_entity_changed(pos);
            }
            BlockEntityMutation::SetSignWaxed(waxed) => {
                if let Some(be) = level.block_entity_mut(pos)
                    && let Data::Sign(sign) = &mut be.data
                {
                    sign.waxed = waxed;
                }
                level.mark_block_entity_unsaved(pos);
                level.block_entity_changed(pos);
            }
            BlockEntityMutation::JukeboxStartPlaying(ticks) => {
                let record = level
                    .block_entity(pos)
                    .and_then(|be| match &be.data {
                        Data::Jukebox(j) => j.item.clone(),
                        _ => None,
                    })
                    .filter(|item| !item.is_empty());
                if record.is_some() {
                    level.set_record(pos, record);
                }
                if let Some(be) = level.block_entity_mut(pos)
                    && let Data::Jukebox(j) = &mut be.data
                {
                    j.ticks = i64::try_from(ticks).unwrap_or(i64::MAX);
                    if j.song.is_none() {
                        j.song = Some(0);
                    }
                }
                level.mark_block_entity_unsaved(pos);
            }
            BlockEntityMutation::JukeboxStopPlaying => {
                if let Some(be) = level.block_entity_mut(pos)
                    && let Data::Jukebox(j) = &mut be.data
                {
                    j.song = None;
                    j.ticks = 0;
                }
                level.mark_block_entity_unsaved(pos);
                level.block_entity_changed(pos);
            }
            BlockEntityMutation::SetMapId(map_id) => {
                let entry = self
                    .plugin_state
                    .block_entity_maps
                    .entry((level_index, pos))
                    .or_insert_with(|| (0, Vec::new()));
                entry.0 = map_id;
            }
            BlockEntityMutation::SetMapColors(colors) => {
                let entry = self
                    .plugin_state
                    .block_entity_maps
                    .entry((level_index, pos))
                    .or_insert_with(|| (0, Vec::new()));
                entry.1 = colors;
            }
            BlockEntityMutation::SetMapPixel { x, y, color } => {
                let entry = self
                    .plugin_state
                    .block_entity_maps
                    .entry((level_index, pos))
                    .or_insert_with(|| (0, vec![0; 128 * 128]));
                if x < 128 && y < 128 {
                    let idx = (y as usize) * 128 + (x as usize);
                    if idx >= entry.1.len() {
                        entry.1.resize(128 * 128, 0);
                    }
                    entry.1[idx] = color;
                }
            }
        }
        self.plugin_state
            .block_entity_dirty_cleared
            .remove(&(level_index, pos));
        HostReply::Unit
    }

    pub(super) fn query_player_phase43(&mut self, query: HostQuery) -> HostReply {
        match query {
            HostQuery::PlayerSetCamera { conn_id, target } => {
                let mapped = target.map(|t| match t {
                    EntityTarget::Player(p) => Target::Player(p),
                    EntityTarget::Entity {
                        level_index,
                        entity_id,
                    } => Target::Entity(level_index, entity_id),
                });
                self.set_camera(conn_id, mapped);
                HostReply::Unit
            }
            HostQuery::PlayerSetCameraEntityId { conn_id, entity_id } => {
                let mapped = if entity_id <= 0 {
                    None
                } else if let Some(player) = self.player(conn_id) {
                    let level = player.level_index();
                    if player.entity_id() == entity_id {
                        None
                    } else if let Some(target_conn) = self
                        .entities
                        .get(level)
                        .and_then(|s| s.player_connection(entity_id))
                    {
                        Some(Target::Player(target_conn))
                    } else if self
                        .entities
                        .get(level)
                        .and_then(|s| s.get(entity_id))
                        .is_some()
                    {
                        Some(Target::Entity(level, entity_id))
                    } else {
                        None
                    }
                } else {
                    None
                };
                self.set_camera(conn_id, mapped);
                HostReply::Unit
            }
            HostQuery::PlayerOpenBook { conn_id, hand } => {
                self.send_to_peer(conn_id, play::open_book(hand));
                HostReply::Unit
            }
            HostQuery::PlayerOpenSignEditor {
                conn_id,
                pos,
                is_front_text,
            } => {
                let slot = if is_front_text { 1 } else { 0 };
                let packed = pack_block_position(pos[0], pos[1], pos[2]);
                self.send_to_peer(conn_id, play::open_sign_editor(packed, slot));
                HostReply::Unit
            }
            HostQuery::PlayerSetMovementLocked { conn_id, locked } => {
                if self.player(conn_id).is_some() {
                    if locked {
                        self.plugin_state.movement_locked_players.insert(conn_id);
                    } else {
                        self.plugin_state.movement_locked_players.remove(&conn_id);
                    }
                }
                HostReply::Unit
            }
            HostQuery::PlayerIsMovementLocked(conn_id) => {
                HostReply::Bool(self.plugin_state.movement_locked_players.contains(&conn_id))
            }
            HostQuery::PlayerTransfer {
                conn_id,
                host,
                port,
            } => {
                if let Ok(pkt) = play::transfer(&host, i32::from(port)) {
                    self.send_to_peer(conn_id, pkt);
                }
                HostReply::Unit
            }
            HostQuery::PlayerStartCooldown {
                conn_id,
                group,
                ticks,
            } => {
                if let Some(peer) = self.peers.get_mut(&conn_id)
                    && let Listener::Play(player) = &mut peer.listener
                {
                    player.set_cooldown_group_live(&peer.commands, group, ticks);
                }
                HostReply::Unit
            }
            HostQuery::PlayerGetCooldown { conn_id, group } => {
                let progress = self
                    .player(conn_id)
                    .map_or(0.0, |p| p.cooldown_progress(&group));
                HostReply::F32(progress)
            }
            HostQuery::PlayerSetItemCooldown {
                conn_id,
                item_id,
                ticks,
            } => {
                if let Some(peer) = self.peers.get_mut(&conn_id)
                    && let Listener::Play(player) = &mut peer.listener
                {
                    player.set_item_cooldown_live(&peer.commands, &item_id, ticks);
                }
                HostReply::Unit
            }
            HostQuery::PlayerGetItemCooldown { conn_id, item_id } => {
                let remaining = self
                    .player(conn_id)
                    .map(|p| p.item_cooldown_remaining_ticks(&item_id))
                    .filter(|&ticks| ticks > 0);
                HostReply::OptI32(remaining)
            }
            HostQuery::PlayerGetSkin(conn_id) => {
                HostReply::Skin(self.player(conn_id).and_then(PlayListener::skin_property))
            }
            HostQuery::PlayerSetSkin {
                conn_id,
                value,
                signature,
            } => {
                if let Some(player) = self.player_mut(conn_id) {
                    player.set_skin_property(value, signature);
                }
                HostReply::Unit
            }
            HostQuery::PlayerSetSkinParts { conn_id, parts } => {
                if let Some(player) = self.player_mut(conn_id) {
                    player.set_skin_parts_live(parts);
                    self.sync_player_dirty(conn_id);
                }
                HostReply::Unit
            }
            HostQuery::PlayerLaunchProjectile {
                conn_id,
                entity_type,
            } => HostReply::Entity(
                self.launch_player_projectile(conn_id, &entity_type)
                    .map(Box::new),
            ),
            HostQuery::PlayerGetServerAddress(conn_id) => {
                if self.player(conn_id).is_none() {
                    return HostReply::String(String::new());
                }
                let addr = format_bind_address(
                    &self.shared.properties.server_ip,
                    self.shared.properties.server_port,
                );
                HostReply::String(addr)
            }
            HostQuery::PlayerDeleteMessage {
                conn_id,
                signature,
                signature_id,
            } => {
                if self.player(conn_id).is_none() {
                    return HostReply::Unavailable;
                }
                let mut packet =
                    PacketWriter::new(calcite_data::packets::play::clientbound::DELETE_CHAT);
                match (signature, signature_id) {
                    (Some(signature), _) => {
                        if signature.len() != 256 {
                            return HostReply::Result(Err(
                                "chat signature must be exactly 256 bytes".to_owned(),
                            ));
                        }
                        packet.varint(0).bytes(&signature);
                    }
                    (None, Some(id)) if id > 0 => {
                        packet.varint(id);
                    }
                    _ => {
                        return HostReply::Result(Err(
                            "delete-message requires a signature or a positive signature id"
                                .to_owned(),
                        ));
                    }
                }
                self.send_to_peer(conn_id, packet.finish());
                HostReply::Unit
            }
            HostQuery::PlayerGetStatistic {
                conn_id,
                category,
                stat_id,
            } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let Some(kind) = stat_types().name_of(usize::from(category)) else {
                    return HostReply::Result(Err(format!(
                        "unknown statistic category id {category}"
                    )));
                };
                if stat_values(usize::from(category))
                    .name_of(stat_id.max(0) as usize)
                    .is_none()
                {
                    return HostReply::Result(Err(format!(
                        "unknown statistic id {stat_id} for {kind}"
                    )));
                }
                let key = StatKey {
                    kind: usize::from(category),
                    value: stat_id.max(0) as usize,
                };
                HostReply::I32(player.statistic_value(key))
            }
            HostQuery::PlayerSetStatistic {
                conn_id,
                category,
                stat_id,
                value,
            } => {
                let Some(player) = self.player_mut(conn_id) else {
                    return HostReply::Unavailable;
                };
                let Some(_kind) = stat_types().name_of(usize::from(category)) else {
                    return HostReply::Result(Err(format!(
                        "unknown statistic category id {category}"
                    )));
                };
                if stat_values(usize::from(category))
                    .name_of(stat_id.max(0) as usize)
                    .is_none()
                {
                    return HostReply::Result(Err(format!(
                        "unknown statistic id {stat_id} for category {category}"
                    )));
                }
                let key = StatKey {
                    kind: usize::from(category),
                    value: stat_id.max(0) as usize,
                };
                player.set_statistic_value(key, value);
                HostReply::Unit
            }
            HostQuery::PlayerGetCustomStatistic { conn_id, stat_id } => {
                let Some(player) = self.player(conn_id) else {
                    return HostReply::Unavailable;
                };
                let Some(key) = custom_key_by_wit_id(stat_id.max(0) as usize) else {
                    return HostReply::Result(Err(format!(
                        "unknown custom statistic id {stat_id}"
                    )));
                };
                HostReply::I32(player.statistic_value(key))
            }
            HostQuery::PlayerSetCustomStatistic {
                conn_id,
                stat_id,
                value,
            } => {
                let Some(player) = self.player_mut(conn_id) else {
                    return HostReply::Unavailable;
                };
                let Some(key) = custom_key_by_wit_id(stat_id.max(0) as usize) else {
                    return HostReply::Result(Err(format!(
                        "unknown custom statistic id {stat_id}"
                    )));
                };
                player.set_statistic_value(key, value);
                HostReply::Unit
            }
            HostQuery::PlayerSendStats(conn_id) => {
                let Some(player) = self.player_mut(conn_id) else {
                    return HostReply::Unavailable;
                };
                let packet = player.statistics_packet();
                self.send_to_peer(conn_id, packet);
                HostReply::Unit
            }
            _ => HostReply::Unavailable,
        }
    }

    fn launch_player_projectile(
        &mut self,
        conn_id: ConnectionId,
        entity_type: &str,
    ) -> Option<EntitySnapshot> {
        let player = self.player(conn_id)?;
        let (level, owner_uuid, owner_id, aim, rot) = (
            player.level_index(),
            player.uuid(),
            player.entity_id(),
            player.aim(&self.shared),
            player.rotation(),
        );
        let kind = entity_type_id(entity_type)?;
        let proj_id = self.shared.next_entity_id();
        let mut entity = create_entity(kind, proj_id)?;
        entity.body.position = aim.eye;
        entity.body.rotation = rot;
        match &mut entity.behavior {
            Behavior::Projectile(state) => {
                state.owner = Some(owner_uuid);
                state.owner_id = Some(owner_id);
            }
            Behavior::Arrow(state) => {
                state.owner = Some(owner_uuid);
                state.owner_id = Some(owner_id);
            }
            _ => {}
        }
        projectile::shoot(&mut entity, aim.look, 1.5, 1.0);
        self.spawn_entity(level, entity);
        self.entity_snapshot_by_id(level, proj_id, 0)
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
