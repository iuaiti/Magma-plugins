use calcite_data::packets::play::{clientbound, serverbound};

use super::Serverbound;
use crate::reader::{DecodeError, MAX_STRING, Reader};
use crate::writer::PacketWriter;

const MAX_CHANGED_SLOTS: usize = 128;
const MAX_HASHED_COMPONENTS: usize = 256;
const ITEMS: &str = "minecraft:item";
const COMPONENT_TYPES: &str = "minecraft:data_component_type";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickInput {
    Pickup,
    QuickMove,
    Swap,
    Clone,
    Throw,
    QuickCraft,
    PickupAll,
}

const CLICK_INPUTS: [ClickInput; 7] = [
    ClickInput::Pickup,
    ClickInput::QuickMove,
    ClickInput::Swap,
    ClickInput::Clone,
    ClickInput::Throw,
    ClickInput::QuickCraft,
    ClickInput::PickupAll,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedItem {
    pub item: i32,
    pub count: i32,
    pub added: Vec<(i32, i32)>,
    pub removed: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerClick {
    pub container: i32,
    pub state_id: i32,
    pub slot: i16,
    pub button: i8,
    pub input: ClickInput,
    pub changed: Vec<(i16, Option<HashedItem>)>,
    pub carried: Option<HashedItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemAction {
    StartDestroyBlock,
    ChangeDestroyDirection,
    AbortDestroyBlock,
    StopDestroyBlock,
    DropAllItems,
    DropItem,
    ReleaseUseItem,
    CancelUseItem,
    SwapItemWithOffhand,
    Stab,
}

const ITEM_ACTIONS: [ItemAction; 10] = [
    ItemAction::StartDestroyBlock,
    ItemAction::ChangeDestroyDirection,
    ItemAction::AbortDestroyBlock,
    ItemAction::StopDestroyBlock,
    ItemAction::DropAllItems,
    ItemAction::DropItem,
    ItemAction::ReleaseUseItem,
    ItemAction::CancelUseItem,
    ItemAction::SwapItemWithOffhand,
    ItemAction::Stab,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionRequest {
    pub action: ItemAction,
    pub position: i64,
    pub direction: u8,
    pub sequence: i32,
}

fn read_hashed(reader: &mut Reader) -> Result<Option<HashedItem>, DecodeError> {
    if !reader.bool()? {
        return Ok(None);
    }
    let item = registry_id(reader, ITEMS)?;
    let count = reader.varint()?;
    let mut added: Vec<(i32, i32)> = Vec::new();
    for _ in 0..reader.length(MAX_HASHED_COMPONENTS)? {
        let component = registry_id(reader, COMPONENT_TYPES)?;
        let hash = reader.i32()?;
        match added.iter_mut().find(|(existing, _)| *existing == component) {
            Some(entry) => entry.1 = hash,
            None => added.push((component, hash)),
        }
    }
    let mut removed = Vec::new();
    for _ in 0..reader.length(MAX_HASHED_COMPONENTS)? {
        let component = registry_id(reader, COMPONENT_TYPES)?;
        if !removed.contains(&component) {
            removed.push(component);
        }
    }
    Ok(Some(HashedItem {
        item,
        count,
        added,
        removed,
    }))
}

fn registry_id(reader: &mut Reader, registry: &str) -> Result<i32, DecodeError> {
    let id = reader.varint()?;
    let known = calcite_data::registry(registry).map_or(0, |registry| registry.entries.len());
    match usize::try_from(id) {
        Ok(index) if index < known => Ok(id),
        _ => Err(DecodeError::BadEnum),
    }
}

fn write_hashed(packet: &mut PacketWriter, hashed: Option<&HashedItem>) {
    let Some(hashed) = hashed else {
        packet.bool(false);
        return;
    };
    packet.bool(true).varint(hashed.item).varint(hashed.count);
    packet.varint(hashed.added.len() as i32);
    for (component, hash) in &hashed.added {
        packet.varint(*component).i32(*hash);
    }
    packet.varint(hashed.removed.len() as i32);
    for component in &hashed.removed {
        packet.varint(*component);
    }
}

pub(super) fn read_container_click(reader: &mut Reader) -> Result<Serverbound, DecodeError> {
    let container = reader.varint()?;
    let state_id = reader.varint()?;
    let slot = reader.u16()? as i16;
    let button = reader.i8()?;
    let input = usize::try_from(reader.varint()?)
        .ok()
        .and_then(|index| CLICK_INPUTS.get(index))
        .copied()
        .unwrap_or(ClickInput::Pickup);
    let mut changed = Vec::new();
    for _ in 0..reader.length(MAX_CHANGED_SLOTS)? {
        let slot = reader.u16()? as i16;
        changed.push((slot, read_hashed(reader)?));
    }
    let carried = read_hashed(reader)?;
    Ok(Serverbound::ContainerClick(Box::new(ContainerClick {
        container,
        state_id,
        slot,
        button,
        input,
        changed,
        carried,
    })))
}

pub(super) fn read_player_action(reader: &mut Reader) -> Result<Serverbound, DecodeError> {
    let action = usize::try_from(reader.varint()?)
        .ok()
        .and_then(|index| ITEM_ACTIONS.get(index))
        .copied()
        .ok_or(DecodeError::BadEnum)?;
    Ok(Serverbound::Action(ActionRequest {
        action,
        position: reader.i64()?,
        direction: reader.u8()?,
        sequence: reader.varint()?,
    }))
}

pub(super) fn read_creative_slot(reader: &mut Reader) -> Result<Serverbound, DecodeError> {
    let slot = reader.u16()? as i16;
    Ok(Serverbound::SetCreativeModeSlot {
        slot,
        item: reader.rest().to_vec(),
    })
}

pub(super) fn read_optional_id(reader: &mut Reader) -> Result<Option<i32>, DecodeError> {
    Ok(if reader.bool()? { Some(reader.varint()?) } else { None })
}

pub(super) fn read_place_recipe(reader: &mut Reader) -> Result<Serverbound, DecodeError> {
    Ok(Serverbound::PlaceRecipe {
        container: reader.varint()?,
        display: reader.varint()?,
        use_max_items: reader.bool()?,
    })
}

pub fn container_click(click: &ContainerClick) -> Vec<u8> {
    let mut packet = PacketWriter::new(serverbound::CONTAINER_CLICK);
    let input = CLICK_INPUTS.iter().position(|input| *input == click.input).unwrap_or(0);
    packet
        .varint(click.container)
        .varint(click.state_id)
        .i16(click.slot)
        .u8(click.button as u8)
        .varint(input as i32)
        .varint(click.changed.len() as i32);
    for (slot, hashed) in &click.changed {
        packet.i16(*slot);
        write_hashed(&mut packet, hashed.as_ref());
    }
    write_hashed(&mut packet, click.carried.as_ref());
    packet.finish()
}

pub fn container_close(container: i32) -> Vec<u8> {
    PacketWriter::new(serverbound::CONTAINER_CLOSE).varint(container).finish()
}

pub fn container_button_click(container: i32, button: i32) -> Vec<u8> {
    PacketWriter::new(serverbound::CONTAINER_BUTTON_CLICK).varint(container).varint(button).finish()
}

pub fn rename_item(name: &str) -> Vec<u8> {
    let mut packet = PacketWriter::new(serverbound::RENAME_ITEM);
    packet.utf(name, MAX_STRING).expect("test names fit");
    packet.finish()
}

pub fn select_trade(index: i32) -> Vec<u8> {
    PacketWriter::new(serverbound::SELECT_TRADE).varint(index).finish()
}

pub fn set_beacon(primary: Option<i32>, secondary: Option<i32>) -> Vec<u8> {
    let mut packet = PacketWriter::new(serverbound::SET_BEACON);
    for effect in [primary, secondary] {
        packet.bool(effect.is_some());
        if let Some(effect) = effect {
            packet.varint(effect);
        }
    }
    packet.finish()
}

const NO_BUNDLE_SELECTION: i32 = -1;

pub fn container_slot_state_changed(slot: i32, container: i32, enabled: bool) -> Vec<u8> {
    PacketWriter::new(serverbound::CONTAINER_SLOT_STATE_CHANGED).varint(slot).varint(container).bool(enabled).finish()
}

pub fn set_creative_mode_slot(slot: i16, item: &[u8]) -> Vec<u8> {
    PacketWriter::new(serverbound::SET_CREATIVE_MODE_SLOT).i16(slot).bytes(item).finish()
}

pub fn place_recipe(container: i32, display: i32, use_max_items: bool) -> Vec<u8> {
    PacketWriter::new(serverbound::PLACE_RECIPE)
        .varint(container)
        .varint(display)
        .bool(use_max_items)
        .finish()
}

pub fn player_action(request: &ActionRequest) -> Vec<u8> {
    let action = ITEM_ACTIONS.iter().position(|action| *action == request.action).unwrap_or(0);
    PacketWriter::new(serverbound::PLAYER_ACTION)
        .varint(action as i32)
        .i64(request.position)
        .u8(request.direction)
        .varint(request.sequence)
        .finish()
}

pub fn set_player_inventory(slot: i32, item: &[u8]) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_PLAYER_INVENTORY).varint(slot).bytes(item).finish()
}

pub fn place_ghost_recipe(container: i32, display: &[u8]) -> Vec<u8> {
    PacketWriter::new(clientbound::PLACE_GHOST_RECIPE).varint(container).bytes(display).finish()
}

pub(super) fn read_bundle_item_selected(reader: &mut Reader) -> Result<Serverbound, DecodeError> {
    let slot = reader.varint()?;
    let selected = reader.varint()?;
    if selected < NO_BUNDLE_SELECTION {
        return Err(DecodeError::Rejected);
    }
    Ok(Serverbound::BundleItemSelected { slot, selected })
}

pub fn bundle_item_selected(slot: i32, selected: i32) -> Vec<u8> {
    PacketWriter::new(serverbound::BUNDLE_ITEM_SELECTED).varint(slot).varint(selected).finish()
}
