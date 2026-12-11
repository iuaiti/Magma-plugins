use calcite_data::{BlockState, Direction, UseRule};
use calcite_items::{ItemStack, item_tag};

use super::super::Level;
use super::super::block_entities::{BlockEntity, Data, type_name};
use super::super::blocks::{Pos, chest_is_first, chest_partner};
use super::super::brewing::{brewing_can_place, brewing_can_take_through_face, brewing_slots_for_face};
use super::super::cooking::{furnace_can_place, furnace_can_take_through_face, furnace_slots_for_face};
use super::composter;
use crate::crash_report::TICKING_BLOCK_ENTITY;

const CHESTS: [&str; 2] = ["minecraft:chest", "minecraft:trapped_chest"];
const SHULKER_BOX: &str = "minecraft:shulker_box";
const SHULKER_BOX_TAG: &str = "minecraft:shulker_boxes";
const MAX_FLAT_SLOTS: usize = 54;
const CONTAINER_MAX_STACK_SIZE: i32 = 99;
const SINGLE_ITEM_MAX_STACK_SIZE: i32 = 1;
const BOOKSHELF_BOOKS: &str = "minecraft:bookshelf_books";
const FLAT_SLOTS: [usize; MAX_FLAT_SLOTS] = flat_slots();

const fn flat_slots() -> [usize; MAX_FLAT_SLOTS] {
    let mut slots = [0; MAX_FLAT_SLOTS];
    let mut slot = 0;
    while slot < MAX_FLAT_SLOTS {
        slots[slot] = slot;
        slot += 1;
    }
    slots
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    ShulkerBox,
    Hopper,
    Furnace,
    Brewing,
    Crafter,
    Jukebox,
    Bookshelf,
    Pot,
    Shelf,
    Composter { state: BlockState, changed: bool },
    Entity(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inventory {
    pub first: Pos,
    pub second: Option<Pos>,
    pub kind: Kind,
}

impl Inventory {
    pub fn positions(self) -> impl Iterator<Item = Pos> {
        std::iter::once(self.first).chain(self.second)
    }

    pub fn max_stack_size(self) -> i32 {
        match self.kind {
            Kind::Composter { .. } | Kind::Jukebox | Kind::Bookshelf => SINGLE_ITEM_MAX_STACK_SIZE,
            _ => CONTAINER_MAX_STACK_SIZE,
        }
    }

    pub fn mark_changed(&mut self) {
        if let Kind::Composter { changed, .. } = &mut self.kind {
            *changed = true;
        }
    }
}

pub(super) fn settled_kind(state: BlockState, entity: &BlockEntity) -> Option<Kind> {
    if !state.has_block_entity() || state.block().use_rule() == UseRule::Composter {
        return None;
    }
    match &entity.data {
        Data::Hopper(hopper) if hopper.container.loot.is_none() => Some(Kind::Hopper),
        Data::Container(container) if container.loot.is_none() && !CHESTS.contains(&type_name(entity.kind)) => {
            Some(if type_name(entity.kind) == SHULKER_BOX { Kind::ShulkerBox } else { Kind::Plain })
        }
        _ => None,
    }
}

pub(super) fn settled_accepts(kind: Kind, stack: &ItemStack) -> bool {
    kind != Kind::ShulkerBox || !is_shulker_box_item(stack)
}

impl Level {
    pub(in crate::world) fn container_at(&mut self, pos: Pos, center: [f64; 3]) -> Option<Inventory> {
        self.inventory_at(pos).or_else(|| self.entity_chest_around(center).map(|id| Inventory { first: pos, second: None, kind: Kind::Entity(id) }))
    }

    pub(in crate::world) fn inventory_at(&self, pos: Pos) -> Option<Inventory> {
        let state = self.block(pos);
        if state.block().use_rule() == UseRule::Composter {
            return Some(Inventory { first: pos, second: None, kind: Kind::Composter { state, changed: false } });
        }
        if !state.has_block_entity() {
            return None;
        }
        let entity = self.block_entity(pos)?;
        let kind = match &entity.data {
            Data::Furnace(_) => Kind::Furnace,
            Data::Brewing(_) => Kind::Brewing,
            Data::Jukebox(_) => Kind::Jukebox,
            Data::Bookshelf(_) => Kind::Bookshelf,
            Data::Pot(_) => Kind::Pot,
            Data::Shelf(_) => Kind::Shelf,
            data @ (Data::Container(_) | Data::Hopper(_) | Data::Crafter(_)) => {
                match data {
                    Data::Hopper(_) => Kind::Hopper,
                    Data::Crafter(_) => Kind::Crafter,
                    _ if type_name(entity.kind) == SHULKER_BOX => Kind::ShulkerBox,
                    _ => Kind::Plain,
                }
            }
            _ => return None,
        };
        if !CHESTS.contains(&type_name(entity.kind)) {
            return Some(Inventory { first: pos, second: None, kind });
        }
        let partner = chest_partner(self, state, pos);
        Some(match partner {
            Some(partner) if chest_is_first(state) => Inventory { first: pos, second: Some(partner), kind },
            Some(partner) => Inventory { first: partner, second: Some(pos), kind },
            None => Inventory { first: pos, second: None, kind },
        })
    }

    pub(in crate::world) fn inventory_size(&self, inventory: Inventory) -> usize {
        match inventory.kind {
            Kind::Composter { state, .. } => return composter::size(state),
            Kind::Jukebox => return 1,
            Kind::Entity(id) => return self.entity_chest(id).map_or(0, |chest| chest.items.len()),
            _ => {}
        }
        if let Some(items) = self.settled_items(inventory) {
            return items.len();
        }
        inventory.positions().map(|pos| self.container_items(pos).map_or(0, <[_]>::len)).sum()
    }

    pub(in crate::world) fn inventory_item(&mut self, inventory: Inventory, slot: usize) -> Option<ItemStack> {
        match inventory.kind {
            Kind::Composter { state, .. } => return composter::item(state),
            Kind::Jukebox => return self.jukebox_record(inventory.first).filter(|_| slot == 0).cloned(),
            Kind::Entity(id) => {
                self.unpack_entity_chest(id);
                return self.entity_chest(id)?.items.get(slot)?.clone();
            }
            _ => {}
        }
        if let Some(items) = self.settled_items(inventory) {
            return items.get(slot)?.clone();
        }
        let (pos, index) = self.slot_location(inventory, slot)?;
        self.unpack_loot(pos, None);
        self.container_items(pos)?.get(index)?.clone()
    }

    pub(in crate::world) fn set_inventory_item(&mut self, inventory: Inventory, slot: usize, stack: Option<ItemStack>) {
        match inventory.kind {
            Kind::Composter { state, .. } => {
                self.composter_slot_changed(state, inventory.first, stack.as_ref().filter(|stack| !stack.is_empty()), TICKING_BLOCK_ENTITY);
                return;
            }
            Kind::Jukebox => {
                self.set_record(inventory.first, stack.filter(|stack| !stack.is_empty()));
                return;
            }
            Kind::Bookshelf if stack.as_ref().is_none_or(ItemStack::is_empty) => {
                self.set_book(inventory.first, slot, None);
                return;
            }
            Kind::Entity(id) => {
                self.unpack_entity_chest(id);
                if let Some(item) = self.entity_chest_mut(id).and_then(|chest| chest.items.get_mut(slot)) {
                    *item = stack.filter(|stack| !stack.is_empty());
                }
                return;
            }
            _ => {}
        }
        if let Some(items) = self.settled_items_mut(inventory) {
            if let Some(item) = items.get_mut(slot) {
                *item = stack.filter(|stack| !stack.is_empty());
            }
            return;
        }
        let Some((pos, index)) = self.slot_location(inventory, slot) else {
            return;
        };
        self.unpack_loot(pos, None);
        if let Some(item) = self.container_items_mut(pos).and_then(|items| items.get_mut(index)) {
            *item = stack.filter(|stack| !stack.is_empty());
        }
    }

    pub(in crate::world) fn container_set_item(&mut self, inventory: Inventory, slot: usize, stack: ItemStack) {
        match inventory.kind {
            Kind::Furnace => self.put_inventory_item(inventory, slot, stack),
            Kind::Bookshelf if is_book(&stack) => self.set_book(inventory.first, slot, Some(stack)),
            Kind::Bookshelf if !stack.is_empty() => {}
            _ => self.set_inventory_item(inventory, slot, Some(stack)),
        }
    }

    pub fn set_command_item(&mut self, pos: Pos, slot: usize, mut stack: ItemStack) {
        let Some(kind) = self.inventory_at(pos).map(|inventory| inventory.kind) else {
            return;
        };
        if slot >= self.command_container_items(pos).map_or(0, <[_]>::len) {
            return;
        }
        let inventory = Inventory { first: pos, second: None, kind };
        match kind {
            Kind::Bookshelf if is_book(&stack) => self.set_book(pos, slot, Some(stack)),
            Kind::Bookshelf => {
                let held = self.container_items(pos).and_then(|items| items.get(slot)).is_some_and(|item| item.as_ref().is_some_and(|item| !item.is_empty()));
                if stack.is_empty() && held {
                    self.set_book(pos, slot, None);
                }
            }
            Kind::Jukebox | Kind::Pot => self.put_inventory_item(inventory, slot, stack),
            _ => {
                if self.crafter(pos).is_some_and(|crafter| crafter.disabled.get(slot) == Some(&true)) {
                    self.set_crafter_slot(pos, slot, true);
                }
                stack.count = stack.count.min(stack.max_stack_size().min(CONTAINER_MAX_STACK_SIZE));
                self.put_inventory_item(inventory, slot, stack);
            }
        }
    }

    pub(in crate::world) fn put_inventory_item(&mut self, inventory: Inventory, slot: usize, stack: ItemStack) {
        match inventory.kind {
            Kind::Composter { .. } | Kind::Entity(_) | Kind::Jukebox | Kind::Pot => {
                self.set_inventory_item(inventory, slot, Some(stack));
                return;
            }
            Kind::Bookshelf => {
                self.set_book(inventory.first, slot, Some(stack));
                return;
            }
            _ => {}
        }
        let Some((pos, index)) = self.slot_location(inventory, slot) else {
            return;
        };
        match inventory.kind {
            Kind::Furnace => {
                if self.set_furnace_item(pos, index, Some(stack).filter(|stack| !stack.is_empty())) {
                    self.block_entity_changed(pos);
                }
            }
            Kind::Hopper | Kind::Composter { .. } | Kind::Entity(_) | Kind::Jukebox | Kind::Bookshelf | Kind::Pot => self.set_inventory_item(inventory, slot, Some(stack)),
            Kind::Plain | Kind::ShulkerBox | Kind::Brewing | Kind::Crafter | Kind::Shelf => {
                self.set_inventory_item(inventory, slot, Some(stack));
                self.block_entity_changed(pos);
            }
        }
    }

    pub(super) fn removed_from(&mut self, inventory: Inventory, slot: usize) {
        match inventory.kind {
            Kind::Hopper | Kind::Composter { .. } | Kind::Entity(_) | Kind::Jukebox | Kind::Bookshelf | Kind::Pot => {}
            Kind::Plain | Kind::ShulkerBox | Kind::Furnace | Kind::Brewing | Kind::Crafter | Kind::Shelf => {
                if let Some((pos, _)) = self.slot_location(inventory, slot) {
                    self.block_entity_changed(pos);
                }
            }
        }
    }

    pub(super) fn inventory_empty(&mut self, inventory: Inventory) -> bool {
        match inventory.kind {
            Kind::Composter { state, .. } => return composter::item(state).is_none(),
            Kind::Jukebox => return self.jukebox_record(inventory.first).is_none_or(ItemStack::is_empty),
            Kind::Entity(id) => return self.entity_chest(id).is_none_or(|chest| chest.items.iter().all(Option::is_none)),
            _ => {}
        }
        if let Some(items) = self.settled_items(inventory) {
            return items.iter().all(Option::is_none);
        }
        inventory.positions().all(|pos| {
            self.unpack_loot(pos, None);
            self.container_items(pos).is_none_or(|items| items.iter().all(Option::is_none))
        })
    }

    pub(super) fn inventory_changed(&mut self, inventory: Inventory) {
        if matches!(inventory.kind, Kind::Composter { .. } | Kind::Entity(_)) {
            return;
        }
        for pos in inventory.positions() {
            self.block_entity_changed(pos);
        }
    }

    pub(super) fn can_place_in(&self, inventory: Inventory, slot: usize, stack: &ItemStack) -> bool {
        let items = || self.container_items(inventory.first).unwrap_or_default();
        match inventory.kind {
            Kind::Plain | Kind::Hopper | Kind::Pot | Kind::Entity(_) => true,
            Kind::Jukebox => self.accepts_record(inventory.first, stack),
            Kind::Bookshelf => is_book(stack) && room_in_slot(items().get(slot), stack, inventory.max_stack_size()),
            Kind::Shelf => room_in_slot(items().get(slot), stack, inventory.max_stack_size()),
            Kind::ShulkerBox => !is_shulker_box_item(stack),
            Kind::Furnace => furnace_can_place(items(), slot, stack),
            Kind::Brewing => brewing_can_place(items(), slot, stack),
            Kind::Crafter => self.crafter(inventory.first).is_some_and(|crafter| crafter.can_place(slot)),
            Kind::Composter { state, changed } => !changed && composter::accepts(state, stack),
        }
    }

    pub(super) fn can_take_from(&mut self, inventory: Inventory, into: Inventory, slot: usize, stack: &ItemStack, face: Direction) -> bool {
        match inventory.kind {
            Kind::Jukebox => self.any_slot_matching(into, |target| target.is_none()),
            Kind::Bookshelf => {
                let room = into.max_stack_size();
                self.any_slot_matching(into, |target| {
                    target.is_none_or(|target| target.same_item_same_components(stack) && target.count + stack.count <= room.min(target.max_stack_size()))
                })
            }
            Kind::Furnace => furnace_can_take_through_face(slot, stack, face),
            Kind::Brewing => brewing_can_take_through_face(slot, stack),
            Kind::Composter { state, changed } => !changed && composter::gives(state, stack, face),
            Kind::Plain | Kind::ShulkerBox | Kind::Hopper | Kind::Crafter | Kind::Pot | Kind::Shelf | Kind::Entity(_) => true,
        }
    }

    fn any_slot_matching(&mut self, inventory: Inventory, matches: impl Fn(Option<&ItemStack>) -> bool) -> bool {
        (0..self.inventory_size(inventory)).any(|slot| matches(self.inventory_item(inventory, slot).as_ref().filter(|stack| !stack.is_empty())))
    }

    pub(super) fn face_slots(&self, inventory: Inventory, face: Option<Direction>) -> &'static [usize] {
        match (inventory.kind, face) {
            (Kind::Furnace, Some(face)) => furnace_slots_for_face(face),
            (Kind::Brewing, Some(face)) => brewing_slots_for_face(face),
            (Kind::Composter { state, .. }, face) => composter::slots(state, face),
            _ => &FLAT_SLOTS[..self.inventory_size(inventory)],
        }
    }

    pub(super) fn settled_items(&self, inventory: Inventory) -> Option<&[Option<ItemStack>]> {
        if inventory.second.is_some() || matches!(inventory.kind, Kind::Composter { .. } | Kind::Jukebox | Kind::Entity(_)) {
            return None;
        }
        let entity = self.block_entity(inventory.first)?;
        entity.container().filter(|container| container.loot.is_none())?;
        entity.items()
    }

    fn settled_items_mut(&mut self, inventory: Inventory) -> Option<&mut [Option<ItemStack>]> {
        if inventory.second.is_some() || matches!(inventory.kind, Kind::Composter { .. } | Kind::Jukebox | Kind::Entity(_)) {
            return None;
        }
        let container = self.block_entity_in_chunk(inventory.first)?.container_mut()?;
        if container.loot.is_some() {
            return None;
        }
        Some(container.items.as_mut_slice())
    }

    pub(super) fn filled_slots(&self, inventory: Inventory) -> Option<u64> {
        let items = self.settled_items(inventory).filter(|items| items.len() <= 64)?;
        Some(items.iter().enumerate().filter(|(_, slot)| slot.is_some()).fold(0, |mask, (slot, _)| mask | 1 << slot))
    }

    fn slot_location(&self, inventory: Inventory, slot: usize) -> Option<(Pos, usize)> {
        let first = self.container_items(inventory.first)?.len();
        if slot < first {
            return Some((inventory.first, slot));
        }
        inventory.second.map(|second| (second, slot - first))
    }
}

fn is_book(stack: &ItemStack) -> bool {
    item_tag(BOOKSHELF_BOOKS).is_some_and(|books| books.contains(&stack.item))
}

fn room_in_slot(current: Option<&Option<ItemStack>>, stack: &ItemStack, max_stack_size: i32) -> bool {
    current.and_then(Option::as_ref).filter(|current| !current.is_empty()).is_none_or(|current| current.count < max_stack_size.min(stack.max_stack_size()))
}

fn is_shulker_box_item(stack: &ItemStack) -> bool {
    calcite_data::item_interaction(stack.item)
        .block
        .try_into()
        .ok()
        .and_then(calcite_data::Block::from_id)
        .is_some_and(|block| super::super::interaction::has_tag(block.default_state(), SHULKER_BOX_TAG))
}
