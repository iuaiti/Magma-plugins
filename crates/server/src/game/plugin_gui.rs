use calcite_data::registry;
use calcite_items::ItemStack;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::{self, ClickInput, ContainerClick};

use super::entities::{Dropped, throw_movement};
use super::play::PlayListener;
use super::{Game, Listener, send};
use crate::messages::ConnectionId;
use crate::plugin::bindings::generated::pumpkin::plugin::common::ClickType;
use crate::plugin::bridge::PlayerEquipSlot;
use crate::plugin::dynamic_event::PluginEvent;
use crate::plugin::host_gui::{screen_menu_registry_name, screen_slot_count};

const ENDER_CHEST_SLOTS: usize = 27;
const MENU_TYPES: &str = "minecraft:menu";
const STATE_MASK: i32 = 32767;
const OUTSIDE_SLOT: i16 = -999;
const PRIMARY_BUTTON: i8 = 0;
const SECONDARY_BUTTON: i8 = 1;
const OFFHAND_SWAP_BUTTON: i8 = 40;
const HOTBAR_SLOTS: i8 = 9;
const MAIN_INV_SLOTS: usize = 36;
const QUICK_CRAFT_START: i8 = 0;
const QUICK_CRAFT_CONTINUE: i8 = 1;
const QUICK_CRAFT_END: i8 = 2;

#[derive(Debug, Clone)]
pub(super) struct PluginGuiState {
    pub screen_id: u8,
    pub title: Tag,
    pub slots: Vec<Option<ItemStack>>,
    pub allow_grab: bool,
    pub allow_put: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GuiBacking {
    Virtual(u64),
    EnderChest,
}

#[derive(Debug, Clone)]
pub(super) struct ActivePluginGui {
    pub container_id: i32,
    pub screen_id: u8,
    pub backing: GuiBacking,
    pub top_size: usize,
    pub state_id: i32,
    pub carried: Option<ItemStack>,
    pub quick_craft_mode: Option<u8>,
    pub quick_craft_slots: Vec<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct GuiClickOutcome {
    pub changed: bool,
    pub dropped: Vec<ItemStack>,
}

pub(crate) struct GuiSlots<'a> {
    pub top: &'a mut [Option<ItemStack>],
    pub player: &'a mut [Option<ItemStack>; MAIN_INV_SLOTS],
    pub offhand: &'a mut Option<ItemStack>,
    pub carried: &'a mut Option<ItemStack>,
}

pub(crate) struct GuiDragState<'a> {
    pub mode: &'a mut Option<u8>,
    pub slots: &'a mut Vec<usize>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GuiClickPolicy {
    pub allow_grab: bool,
    pub allow_put: bool,
    pub is_creative: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotRegion {
    Top(usize),
    Main(usize),
    Offhand,
}

fn clean_opt(stack: Option<ItemStack>) -> Option<ItemStack> {
    stack.filter(|s| !s.is_empty())
}

fn can_merge(existing: &ItemStack, incoming: &ItemStack) -> bool {
    existing.same_item_same_components(incoming) && existing.count < existing.max_stack_size()
}

fn resolve_slot(raw: i16, top_size: usize) -> Option<SlotRegion> {
    let idx = usize::try_from(raw).ok()?;
    if idx < top_size {
        return Some(SlotRegion::Top(idx));
    }
    let rel = idx - top_size;
    if rel < 27 {
        Some(SlotRegion::Main(9 + rel))
    } else if rel < MAIN_INV_SLOTS {
        Some(SlotRegion::Main(rel - 27))
    } else {
        None
    }
}

fn slot_ref<'a>(
    region: SlotRegion,
    top: &'a [Option<ItemStack>],
    player_inv: &'a [Option<ItemStack>; MAIN_INV_SLOTS],
    offhand: &'a Option<ItemStack>,
) -> Option<&'a ItemStack> {
    match region {
        SlotRegion::Top(idx) => top.get(idx).and_then(Option::as_ref),
        SlotRegion::Main(idx) => player_inv.get(idx).and_then(Option::as_ref),
        SlotRegion::Offhand => offhand.as_ref(),
    }
}

fn slot_mut<'a>(
    region: SlotRegion,
    top: &'a mut [Option<ItemStack>],
    player_inv: &'a mut [Option<ItemStack>; MAIN_INV_SLOTS],
    offhand: &'a mut Option<ItemStack>,
) -> &'a mut Option<ItemStack> {
    match region {
        SlotRegion::Top(idx) => &mut top[idx],
        SlotRegion::Main(idx) => &mut player_inv[idx],
        SlotRegion::Offhand => offhand,
    }
}

fn push_into_range(
    incoming: &mut ItemStack,
    targets: impl Iterator<Item = usize> + Clone,
    slice: &mut [Option<ItemStack>],
) -> bool {
    let mut moved = false;
    if incoming.is_empty() {
        return false;
    }
    for idx in targets.clone() {
        if let Some(existing) = slice[idx].as_mut()
            && can_merge(existing, incoming)
        {
            let room = existing.max_stack_size() - existing.count;
            let add = incoming.count.min(room);
            if add > 0 {
                existing.count += add;
                incoming.count -= add;
                moved = true;
            }
            if incoming.is_empty() {
                return true;
            }
        }
    }
    for idx in targets {
        if slice[idx].is_none() {
            let max = incoming.max_stack_size();
            let piece = incoming.split(max);
            slice[idx] = clean_opt(Some(piece));
            moved = true;
            if incoming.is_empty() {
                return true;
            }
        }
    }
    moved
}

fn player_shift_order() -> impl Iterator<Item = usize> + Clone {
    (0..9).rev().chain((9..MAIN_INV_SLOTS).rev())
}

fn allow_region_grab(region: SlotRegion, allow_grab: bool) -> bool {
    match region {
        SlotRegion::Top(_) => allow_grab,
        SlotRegion::Main(_) | SlotRegion::Offhand => true,
    }
}

fn allow_region_put(region: SlotRegion, allow_put: bool) -> bool {
    match region {
        SlotRegion::Top(_) => allow_put,
        SlotRegion::Main(_) | SlotRegion::Offhand => true,
    }
}

fn reset_quick_craft(mode: &mut Option<u8>, slots: &mut Vec<usize>) {
    *mode = None;
    slots.clear();
}

pub(crate) fn apply_gui_click(
    slots: &mut GuiSlots<'_>,
    drag: &mut GuiDragState<'_>,
    policy: GuiClickPolicy,
    raw_slot: i16,
    button: i8,
    input: ClickInput,
) -> GuiClickOutcome {
    let top = &mut *slots.top;
    let player_inv = &mut *slots.player;
    let offhand = &mut *slots.offhand;
    let carried = &mut *slots.carried;
    let quick_craft_mode = &mut *drag.mode;
    let quick_craft_slots = &mut *drag.slots;
    let GuiClickPolicy {
        allow_grab,
        allow_put,
        is_creative,
    } = policy;
    let mut outcome = GuiClickOutcome::default();
    let top_size = top.len();

    if input == ClickInput::QuickCraft {
        let phase = button & 3;
        let mode_bits = ((button >> 2) & 3) as u8;
        match phase {
            QUICK_CRAFT_START => {
                quick_craft_slots.clear();
                if carried.is_some() && (mode_bits <= 1 || (mode_bits == 2 && is_creative)) {
                    *quick_craft_mode = Some(mode_bits);
                } else {
                    *quick_craft_mode = None;
                }
            }
            QUICK_CRAFT_CONTINUE => {
                if let Some(mode) = *quick_craft_mode
                    && let Ok(idx) = usize::try_from(raw_slot)
                    && idx < top_size + MAIN_INV_SLOTS
                    && !quick_craft_slots.contains(&idx)
                    && let Some(region) = resolve_slot(raw_slot, top_size)
                    && allow_region_put(region, allow_put)
                    && let Some(cursor) = carried.as_ref()
                    && (mode == 2 || cursor.count > quick_craft_slots.len() as i32)
                {
                    let compat = match slot_ref(region, top, player_inv, offhand) {
                        None => true,
                        Some(existing) => can_merge(existing, cursor),
                    };
                    if compat {
                        quick_craft_slots.push(idx);
                    }
                }
            }
            QUICK_CRAFT_END => {
                let Some(mode) = quick_craft_mode.take() else {
                    quick_craft_slots.clear();
                    return outcome;
                };
                let drag_slots = std::mem::take(quick_craft_slots);
                let Some(mut cursor) = carried.take() else {
                    return outcome;
                };
                if drag_slots.is_empty() {
                    *carried = Some(cursor);
                    return outcome;
                }
                if drag_slots.len() == 1 && mode <= 1 {
                    let single_slot = drag_slots[0] as i16;
                    *carried = Some(cursor);
                    let mut nested_slots = GuiSlots {
                        top,
                        player: player_inv,
                        offhand,
                        carried,
                    };
                    let mut nested_drag = GuiDragState {
                        mode: quick_craft_mode,
                        slots: quick_craft_slots,
                    };
                    return apply_gui_click(
                        &mut nested_slots,
                        &mut nested_drag,
                        policy,
                        single_slot,
                        mode as i8,
                        ClickInput::Pickup,
                    );
                }
                if mode == 2 && is_creative {
                    for idx in drag_slots {
                        if let Some(region) = resolve_slot(idx as i16, top_size)
                            && allow_region_put(region, allow_put)
                        {
                            let slot = slot_mut(region, top, player_inv, offhand);
                            if slot.is_none() {
                                *slot = Some(cursor.copy_with_count(cursor.max_stack_size()));
                                outcome.changed = true;
                            }
                        }
                    }
                    return outcome;
                }
                let valid_regions: Vec<SlotRegion> = drag_slots
                    .into_iter()
                    .filter_map(|idx| {
                        let region = resolve_slot(idx as i16, top_size)?;
                        allow_region_put(region, allow_put).then_some(region)
                    })
                    .filter(|&region| match slot_ref(region, top, player_inv, offhand) {
                        None => true,
                        Some(existing) => can_merge(existing, &cursor),
                    })
                    .collect();
                if valid_regions.is_empty() || cursor.count < valid_regions.len() as i32 {
                    *carried = Some(cursor);
                    return outcome;
                }
                let per_slot = match mode {
                    0 => cursor.count / valid_regions.len() as i32,
                    1 => 1,
                    _ => {
                        *carried = Some(cursor);
                        return outcome;
                    }
                };
                for region in valid_regions {
                    if cursor.count <= 0 {
                        break;
                    }
                    let existing_count =
                        slot_ref(region, top, player_inv, offhand).map_or(0, |s| s.count);
                    let max = cursor.max_stack_size();
                    let add = per_slot.min(max - existing_count).min(cursor.count);
                    if add <= 0 {
                        continue;
                    }
                    let slot = slot_mut(region, top, player_inv, offhand);
                    match slot {
                        Some(existing) => existing.count += add,
                        None => *slot = Some(cursor.copy_with_count(add)),
                    }
                    cursor.count -= add;
                    outcome.changed = true;
                }
                *carried = clean_opt(Some(cursor));
            }
            _ => reset_quick_craft(quick_craft_mode, quick_craft_slots),
        }
        return outcome;
    }

    if quick_craft_mode.is_some() {
        reset_quick_craft(quick_craft_mode, quick_craft_slots);
        return outcome;
    }

    match input {
        ClickInput::Pickup if button == PRIMARY_BUTTON || button == SECONDARY_BUTTON => {
            if raw_slot == OUTSIDE_SLOT {
                if let Some(mut cursor) = carried.take() {
                    let take = if button == PRIMARY_BUTTON {
                        cursor.count
                    } else {
                        1
                    };
                    let dropped = cursor.split(take);
                    *carried = clean_opt(Some(cursor));
                    if !dropped.is_empty() {
                        outcome.dropped.push(dropped);
                        outcome.changed = true;
                    }
                }
                return outcome;
            }
            let Some(region) = resolve_slot(raw_slot, top_size) else {
                return outcome;
            };
            let primary = button == PRIMARY_BUTTON;
            let slot_clone = slot_ref(region, top, player_inv, offhand).cloned();
            let cursor_clone = carried.take();
            match (slot_clone, cursor_clone) {
                (None, None) => {}
                (None, Some(mut cursor)) => {
                    if !allow_region_put(region, allow_put) {
                        *carried = Some(cursor);
                        return outcome;
                    }
                    let want = if primary { cursor.count } else { 1 };
                    let place = want.min(cursor.max_stack_size());
                    let piece = cursor.split(place);
                    *slot_mut(region, top, player_inv, offhand) = clean_opt(Some(piece));
                    *carried = clean_opt(Some(cursor));
                    outcome.changed = true;
                }
                (Some(mut slot_item), None) => {
                    if !allow_region_grab(region, allow_grab) {
                        return outcome;
                    }
                    let take = if primary {
                        slot_item.count
                    } else {
                        (slot_item.count + 1) / 2
                    };
                    let picked = slot_item.split(take);
                    *slot_mut(region, top, player_inv, offhand) = clean_opt(Some(slot_item));
                    *carried = clean_opt(Some(picked));
                    outcome.changed = true;
                }
                (Some(mut slot_item), Some(mut cursor)) => {
                    if slot_item.same_item_same_components(&cursor) {
                        if allow_region_put(region, allow_put) {
                            let room = slot_item.max_stack_size() - slot_item.count;
                            let want = if primary { cursor.count } else { 1 };
                            let add = want.min(room);
                            if add > 0 {
                                slot_item.count += add;
                                cursor.count -= add;
                                *slot_mut(region, top, player_inv, offhand) = Some(slot_item);
                                outcome.changed = true;
                            }
                        } else if allow_region_grab(region, allow_grab) {
                            let room = cursor.max_stack_size() - cursor.count;
                            let add = slot_item.count.min(room);
                            if add > 0 {
                                cursor.count += add;
                                slot_item.count -= add;
                                *slot_mut(region, top, player_inv, offhand) =
                                    clean_opt(Some(slot_item));
                                outcome.changed = true;
                            }
                        }
                        *carried = clean_opt(Some(cursor));
                    } else if allow_region_grab(region, allow_grab)
                        && allow_region_put(region, allow_put)
                        && cursor.count <= cursor.max_stack_size()
                    {
                        *slot_mut(region, top, player_inv, offhand) = Some(cursor);
                        *carried = Some(slot_item);
                        outcome.changed = true;
                    } else {
                        *carried = Some(cursor);
                    }
                }
            }
        }
        ClickInput::QuickMove if button == PRIMARY_BUTTON || button == SECONDARY_BUTTON => {
            let Some(region) = resolve_slot(raw_slot, top_size) else {
                return outcome;
            };
            match region {
                SlotRegion::Top(idx) => {
                    if !allow_grab {
                        return outcome;
                    }
                    let Some(mut moving) = top[idx].take() else {
                        return outcome;
                    };
                    if push_into_range(&mut moving, player_shift_order(), player_inv) {
                        outcome.changed = true;
                    }
                    top[idx] = clean_opt(Some(moving));
                }
                SlotRegion::Main(idx) => {
                    if !allow_put {
                        return outcome;
                    }
                    let Some(mut moving) = player_inv[idx].take() else {
                        return outcome;
                    };
                    if push_into_range(&mut moving, 0..top_size, top) {
                        outcome.changed = true;
                    }
                    player_inv[idx] = clean_opt(Some(moving));
                }
                SlotRegion::Offhand => {}
            }
        }
        ClickInput::Swap
            if (0..HOTBAR_SLOTS).contains(&button) || button == OFFHAND_SWAP_BUTTON =>
        {
            let Some(target) = resolve_slot(raw_slot, top_size) else {
                return outcome;
            };
            let dest = if button == OFFHAND_SWAP_BUTTON {
                SlotRegion::Offhand
            } else {
                SlotRegion::Main(button as usize)
            };
            if target == dest {
                return outcome;
            }
            let target_item = slot_ref(target, top, player_inv, offhand).cloned();
            let dest_item = slot_ref(dest, top, player_inv, offhand).cloned();
            let can_do = match (target_item.is_some(), dest_item.is_some()) {
                (false, false) => false,
                (true, false) => allow_region_grab(target, allow_grab),
                (false, true) => allow_region_put(target, allow_put),
                (true, true) => {
                    allow_region_grab(target, allow_grab) && allow_region_put(target, allow_put)
                }
            };
            if can_do {
                *slot_mut(target, top, player_inv, offhand) = dest_item;
                *slot_mut(dest, top, player_inv, offhand) = target_item;
                outcome.changed = true;
            }
        }
        ClickInput::Throw if carried.is_none() => {
            let Some(region) = resolve_slot(raw_slot, top_size) else {
                return outcome;
            };
            if !allow_region_grab(region, allow_grab) {
                return outcome;
            }
            let slot = slot_mut(region, top, player_inv, offhand);
            if let Some(mut stack) = slot.take() {
                let take = if button == SECONDARY_BUTTON {
                    stack.count
                } else {
                    1
                };
                let dropped = stack.split(take);
                *slot = clean_opt(Some(stack));
                if !dropped.is_empty() {
                    outcome.dropped.push(dropped);
                    outcome.changed = true;
                }
            }
        }
        ClickInput::Clone if is_creative && carried.is_none() => {
            if let Some(region) = resolve_slot(raw_slot, top_size)
                && allow_region_grab(region, allow_grab)
                && let Some(stack) = slot_ref(region, top, player_inv, offhand)
            {
                *carried = Some(stack.copy_with_count(stack.max_stack_size()));
                outcome.changed = true;
            }
        }
        ClickInput::PickupAll => {
            let Some(mut cursor) = carried.take() else {
                return outcome;
            };
            if let Some(region) = resolve_slot(raw_slot, top_size)
                && slot_ref(region, top, player_inv, offhand).is_some()
            {
                *carried = Some(cursor);
                return outcome;
            }
            let regions: Vec<SlotRegion> = if allow_grab {
                (0..top_size)
                    .map(SlotRegion::Top)
                    .chain((0..MAIN_INV_SLOTS).map(SlotRegion::Main))
                    .collect()
            } else {
                (0..MAIN_INV_SLOTS).map(SlotRegion::Main).collect()
            };
            for pass in 0..2 {
                for &region in &regions {
                    if cursor.count >= cursor.max_stack_size() {
                        break;
                    }
                    let slot = slot_mut(region, top, player_inv, offhand);
                    let Some(existing) = slot.as_mut() else {
                        continue;
                    };
                    if !existing.same_item_same_components(&cursor) {
                        continue;
                    }
                    if pass == 0 && existing.count == existing.max_stack_size() {
                        continue;
                    }
                    let room = cursor.max_stack_size() - cursor.count;
                    let take = existing.count.min(room);
                    if take > 0 {
                        cursor.count += take;
                        existing.count -= take;
                        if existing.is_empty() {
                            *slot = None;
                        }
                        outcome.changed = true;
                    }
                }
            }
            *carried = clean_opt(Some(cursor));
        }
        _ => {}
    }

    outcome
}

pub(super) fn click_type_from_input(input: ClickInput, button: i8) -> ClickType {
    match (input, button) {
        (ClickInput::Pickup, PRIMARY_BUTTON) => ClickType::Left,
        (ClickInput::Pickup, SECONDARY_BUTTON) => ClickType::Right,
        (ClickInput::QuickMove, PRIMARY_BUTTON) => ClickType::ShiftLeft,
        (ClickInput::QuickMove, SECONDARY_BUTTON) => ClickType::ShiftRight,
        (ClickInput::Clone, _) => ClickType::Middle,
        (ClickInput::Throw, PRIMARY_BUTTON) => ClickType::Drop,
        (ClickInput::Throw, SECONDARY_BUTTON) => ClickType::ControlDrop,
        (ClickInput::PickupAll, _) => ClickType::DoubleClick,
        (ClickInput::Swap, _) => ClickType::NumberKey,
        _ => ClickType::Unknown,
    }
}

fn encode_container_content_packet(
    container_id: i32,
    state_id: i32,
    top: &[Option<ItemStack>],
    player: &PlayListener,
    carried: Option<&ItemStack>,
) -> Vec<u8> {
    let mut encoded_slots = Vec::new();
    let mut slot_count = 0_usize;
    for stack in top {
        ItemStack::write_optional(stack.as_ref().filter(|s| !s.is_empty()), &mut encoded_slots);
        slot_count += 1;
    }
    for inv_idx in (9..MAIN_INV_SLOTS).chain(0..9) {
        let stack = player.inventory_slot(inv_idx);
        ItemStack::write_optional(stack.as_ref(), &mut encoded_slots);
        slot_count += 1;
    }
    let mut carried_bytes = Vec::new();
    ItemStack::write_optional(carried.filter(|s| !s.is_empty()), &mut carried_bytes);
    play::container_set_content(
        container_id,
        state_id,
        slot_count,
        &encoded_slots,
        &carried_bytes,
    )
}

fn ender_chest_title() -> Tag {
    let mut map = Compound::new();
    map.insert(
        "translate".to_owned(),
        Tag::String("container.enderchest".to_owned()),
    );
    Tag::Compound(map)
}

impl Game {
    pub(super) fn create_plugin_gui(&mut self, screen_id: u8, title: Tag) -> u64 {
        self.plugin_state.next_gui_id = self.plugin_state.next_gui_id.wrapping_add(1).max(1);
        let gui_id = self.plugin_state.next_gui_id;
        let size = screen_slot_count(screen_id);
        self.plugin_state.plugin_guis.insert(
            gui_id,
            PluginGuiState {
                screen_id,
                title,
                slots: vec![None; size],
                allow_grab: true,
                allow_put: true,
            },
        );
        gui_id
    }

    pub(super) fn open_plugin_gui(&mut self, conn_id: ConnectionId, backing: GuiBacking) {
        let (screen_id, title, top_slots) = match backing {
            GuiBacking::Virtual(gui_id) => {
                let Some(gui) = self.plugin_state.plugin_guis.get(&gui_id) else {
                    return;
                };
                (gui.screen_id, gui.title.clone(), gui.slots.clone())
            }
            GuiBacking::EnderChest => {
                let Some(player) = self.player(conn_id) else {
                    return;
                };
                (2, ender_chest_title(), player.ender_items_snapshot())
            }
        };

        if let Some(player_snapshot) = self
            .player(conn_id)
            .map(|listener| self.player_snapshot_for(conn_id, listener))
        {
            let mut open_evt = PluginEvent::InventoryOpen {
                player: player_snapshot,
                cancelled: false,
            };
            self.dispatch_plugin_event(&mut open_evt);
            if open_evt.is_cancelled() {
                return;
            }
        }

        self.close_plugin_gui(conn_id, true);
        let (close_followups, close_others) = {
            let Some(peer) = self.peers.get_mut(&conn_id) else {
                return;
            };
            let Listener::Play(player) = &mut peer.listener else {
                return;
            };
            player.close_vanilla_menu_for_plugin(
                &peer.commands,
                &mut self.shared,
                &mut self.scoreboard,
            )
        };
        self.broadcast_from(conn_id, &close_others);
        for followup in close_followups {
            if followup.is_server_task() {
                self.submit_task(conn_id, followup);
            } else {
                let _ = self.follow_up(conn_id, followup);
            }
        }

        let menu_name = screen_menu_registry_name(screen_id);
        let menu_type = registry(MENU_TYPES)
            .and_then(|types| types.id_of(menu_name))
            .unwrap_or(2) as i32;

        let Some(peer) = self.peers.get_mut(&conn_id) else {
            return;
        };
        let Listener::Play(player) = &mut peer.listener else {
            return;
        };
        let container_id = player.next_plugin_container_id();
        let active = ActivePluginGui {
            container_id,
            screen_id,
            backing,
            top_size: top_slots.len(),
            state_id: 1,
            carried: None,
            quick_craft_mode: None,
            quick_craft_slots: Vec::new(),
        };
        send(
            &peer.commands,
            play::open_screen(container_id, menu_type, &title),
        );
        let content_pkt = encode_container_content_packet(
            container_id,
            active.state_id,
            &top_slots,
            player,
            None,
        );
        send(&peer.commands, content_pkt);
        self.plugin_state.active_plugin_guis.insert(conn_id, active);
    }

    pub(super) fn sync_active_plugin_gui(&mut self, conn_id: ConnectionId) {
        let Some(active) = self.plugin_state.active_plugin_guis.get_mut(&conn_id) else {
            return;
        };
        active.state_id = (active.state_id + 1) & STATE_MASK;
        let state_id = active.state_id;
        let container_id = active.container_id;
        let backing = active.backing;
        let carried = active.carried.clone();
        let Some(peer) = self.peers.get(&conn_id) else {
            return;
        };
        let Listener::Play(player) = &peer.listener else {
            return;
        };
        let top_slots = match backing {
            GuiBacking::Virtual(gui_id) => match self.plugin_state.plugin_guis.get(&gui_id) {
                Some(gui) => gui.slots.clone(),
                None => return,
            },
            GuiBacking::EnderChest => player.ender_items_snapshot(),
        };
        let content_pkt = encode_container_content_packet(
            container_id,
            state_id,
            &top_slots,
            player,
            carried.as_ref(),
        );
        send(&peer.commands, content_pkt);
        let mut cursor_bytes = Vec::new();
        ItemStack::write_optional(carried.as_ref(), &mut cursor_bytes);
        send(&peer.commands, play::set_cursor_item(&cursor_bytes));
    }

    pub(super) fn sync_virtual_gui_viewers(&mut self, gui_id: u64) {
        let viewers: Vec<ConnectionId> = self
            .plugin_state
            .active_plugin_guis
            .iter()
            .filter_map(|(&conn_id, active)| {
                (active.backing == GuiBacking::Virtual(gui_id)).then_some(conn_id)
            })
            .collect();
        for conn_id in viewers {
            self.sync_active_plugin_gui(conn_id);
        }
    }

    pub(super) fn close_plugin_gui(&mut self, conn_id: ConnectionId, send_close_packet: bool) {
        let Some(active) = self.plugin_state.active_plugin_guis.remove(&conn_id) else {
            return;
        };
        let container_id = active.container_id;
        let screen_id = active.screen_id;
        let mut leftover_drop = None;
        if let Some(peer) = self.peers.get_mut(&conn_id)
            && let Listener::Play(player) = &mut peer.listener
        {
            if send_close_packet {
                send(&peer.commands, play::container_close_screen(container_id));
            }
            if let Some(carried) = active.carried {
                leftover_drop = player.place_back_for_plugin(&peer.commands, &self.shared, carried);
            }
            let empty_cursor = {
                let mut buf = Vec::new();
                ItemStack::write_optional(None, &mut buf);
                buf
            };
            send(&peer.commands, play::set_cursor_item(&empty_cursor));
        }
        let snapshot_for_event = self
            .player(conn_id)
            .map(|player| self.player_snapshot_for(conn_id, player));

        if let Some(stack) = leftover_drop {
            let delta = self
                .peers
                .get_mut(&conn_id)
                .and_then(|peer| match &mut peer.listener {
                    Listener::Play(player) => Some(throw_movement(player)),
                    _ => None,
                })
                .unwrap_or([0.0, 0.0, 0.0]);
            self.drop_from_player(
                conn_id,
                stack,
                Dropped::Thrown {
                    delta,
                    from_hand: true,
                },
            );
        }

        if let Some(player) = snapshot_for_event {
            let mut close_evt = PluginEvent::InventoryClose {
                player,
                window_type: Some(screen_id),
            };
            self.dispatch_plugin_event(&mut close_evt);
        }
    }

    pub(super) fn close_plugin_gui_for_leaver(
        &mut self,
        conn_id: ConnectionId,
        player: &mut PlayListener,
    ) {
        let Some(active) = self.plugin_state.active_plugin_guis.remove(&conn_id) else {
            return;
        };
        if let Some(carried) = active.carried {
            self.drop_from_leaver(player, carried);
        }
        let mut close_evt = PluginEvent::InventoryClose {
            player: self.player_snapshot_for(conn_id, player),
            window_type: Some(active.screen_id),
        };
        self.dispatch_plugin_event(&mut close_evt);
    }

    pub(super) fn handle_plugin_gui_click(
        &mut self,
        conn_id: ConnectionId,
        click: &ContainerClick,
    ) -> bool {
        let Some(active) = self.plugin_state.active_plugin_guis.get(&conn_id).cloned() else {
            return false;
        };
        if click.container != active.container_id {
            return false;
        }

        let (player_snap, is_spectator, pre_inv, pre_offhand, top_snapshot) = {
            let Some(player) = self.player(conn_id) else {
                return true;
            };
            let inv = std::array::from_fn(|slot| player.inventory_slot(slot));
            let offhand = player.equip_slot(PlayerEquipSlot::OffHand);
            let top = match active.backing {
                GuiBacking::Virtual(gui_id) => {
                    let Some(gui) = self.plugin_state.plugin_guis.get(&gui_id) else {
                        self.close_plugin_gui(conn_id, true);
                        return true;
                    };
                    gui.slots.clone()
                }
                GuiBacking::EnderChest => player.ender_items_snapshot(),
            };
            (
                self.player_snapshot_for(conn_id, player),
                player.is_spectator(),
                inv,
                offhand,
                top,
            )
        };

        if is_spectator {
            self.sync_active_plugin_gui(conn_id);
            return true;
        }

        let region = resolve_slot(click.slot, active.top_size);
        let clicked_item =
            region.and_then(|r| slot_ref(r, &top_snapshot, &pre_inv, &pre_offhand).cloned());
        let norm_slot = match region {
            Some(SlotRegion::Top(idx)) => idx as i16,
            Some(SlotRegion::Main(idx)) => idx as i16,
            Some(SlotRegion::Offhand) | None => click.slot,
        };
        let mut click_evt = PluginEvent::InventoryClick {
            player: player_snap,
            window_type: Some(active.screen_id),
            click_type: click_type_from_input(click.input, click.button),
            slot: norm_slot,
            raw_slot: click.slot,
            clicked_item,
            cursor: active.carried.clone(),
            hotbar_button: i32::from(click.button),
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut click_evt);
        let still_same_gui = self
            .plugin_state
            .active_plugin_guis
            .get(&conn_id)
            .is_some_and(|current| {
                current.container_id == active.container_id && current.backing == active.backing
            });
        if !still_same_gui {
            return true;
        }
        if click_evt.is_cancelled() {
            self.sync_active_plugin_gui(conn_id);
            return true;
        }

        let (is_creative, is_spectator, mut player_inv, mut offhand) = {
            let Some(player) = self.player(conn_id) else {
                return true;
            };
            (
                player.is_creative(),
                player.is_spectator(),
                std::array::from_fn(|slot| player.inventory_slot(slot)),
                player.equip_slot(PlayerEquipSlot::OffHand),
            )
        };
        if is_spectator {
            self.sync_active_plugin_gui(conn_id);
            return true;
        }

        let (allow_grab, allow_put, mut top) = match active.backing {
            GuiBacking::Virtual(gui_id) => {
                let Some(gui) = self.plugin_state.plugin_guis.get(&gui_id) else {
                    self.close_plugin_gui(conn_id, true);
                    return true;
                };
                (gui.allow_grab, gui.allow_put, gui.slots.clone())
            }
            GuiBacking::EnderChest => {
                let Some(player) = self.player(conn_id) else {
                    return true;
                };
                (true, true, player.ender_items_snapshot())
            }
        };

        let mut carried = self
            .plugin_state
            .active_plugin_guis
            .get(&conn_id)
            .and_then(|g| g.carried.clone());
        let mut q_mode = self
            .plugin_state
            .active_plugin_guis
            .get(&conn_id)
            .and_then(|g| g.quick_craft_mode);
        let mut q_slots = self
            .plugin_state
            .active_plugin_guis
            .get(&conn_id)
            .map(|g| g.quick_craft_slots.clone())
            .unwrap_or_default();

        let outcome = {
            let mut gui_slots = GuiSlots {
                top: &mut top,
                player: &mut player_inv,
                offhand: &mut offhand,
                carried: &mut carried,
            };
            let mut drag = GuiDragState {
                mode: &mut q_mode,
                slots: &mut q_slots,
            };
            apply_gui_click(
                &mut gui_slots,
                &mut drag,
                GuiClickPolicy {
                    allow_grab,
                    allow_put,
                    is_creative,
                },
                click.slot,
                click.button,
                click.input,
            )
        };

        if let Some(active_mut) = self.plugin_state.active_plugin_guis.get_mut(&conn_id) {
            active_mut.carried = carried;
            active_mut.quick_craft_mode = q_mode;
            active_mut.quick_craft_slots = q_slots;
        }

        if outcome.changed {
            match active.backing {
                GuiBacking::Virtual(gui_id) => {
                    if let Some(gui) = self.plugin_state.plugin_guis.get_mut(&gui_id) {
                        gui.slots = top;
                    }
                }
                GuiBacking::EnderChest => {
                    if let Some(peer) = self.peers.get_mut(&conn_id)
                        && let Listener::Play(player) = &mut peer.listener
                    {
                        for (idx, item) in top.into_iter().take(ENDER_CHEST_SLOTS).enumerate() {
                            player.set_ender_item_at(idx, item);
                        }
                    }
                }
            }
            let eq_packets = if let Some(peer) = self.peers.get_mut(&conn_id)
                && let Listener::Play(player) = &mut peer.listener
            {
                for (slot, item) in player_inv.into_iter().enumerate() {
                    player.set_inventory_slot_raw(slot, item);
                }
                player.set_equip_slot_live(
                    &peer.commands,
                    &self.shared,
                    PlayerEquipSlot::OffHand,
                    offhand,
                )
            } else {
                Vec::new()
            };
            self.broadcast_from(conn_id, &eq_packets);
        }

        for dropped in outcome.dropped {
            let delta = self
                .peers
                .get_mut(&conn_id)
                .and_then(|peer| match &mut peer.listener {
                    Listener::Play(player) => Some(throw_movement(player)),
                    _ => None,
                })
                .unwrap_or([0.0, 0.0, 0.0]);
            self.drop_from_player(
                conn_id,
                dropped,
                Dropped::Thrown {
                    delta,
                    from_hand: true,
                },
            );
        }

        match active.backing {
            GuiBacking::Virtual(gui_id) => self.sync_virtual_gui_viewers(gui_id),
            GuiBacking::EnderChest => self.sync_active_plugin_gui(conn_id),
        }
        true
    }
}
