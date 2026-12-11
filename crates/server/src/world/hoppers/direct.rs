use calcite_data::{BlockState, Direction};
use calcite_items::ItemStack;

use super::super::Level;
use super::super::block_entities::{BlockEntities, BlockEntity, Data};
use super::super::blocks::Pos;
use super::super::chunk_slots::Kept;
use super::super::interaction::facing;
use super::inventory::{Inventory, Kind, settled_accepts, settled_kind};
use super::{Transfer, merge_count, restart};

#[derive(Clone, Copy, Default)]
pub(in crate::world) struct HopperMemo {
    eject: Option<Seen>,
    pull: Option<Seen>,
}

#[derive(Clone, Copy)]
struct Seen {
    at: Pos,
    slot: usize,
    failed: Option<(u64, u64)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Eject,
    Pull,
}

struct Moved {
    kind: Kind,
    filled_empty: bool,
}

pub(super) struct Direct {
    pub id: u64,
    pub slot: usize,
    pub empty: bool,
    pub full: bool,
}

impl Transfer for Direct {
    fn empty(&mut self, _: &mut Level, _: Inventory) -> bool {
        self.empty
    }

    fn eject(&mut self, level: &mut Level, own: Inventory, state: BlockState) -> bool {
        let ejected = level.eject_directly(self, own.first, state).unwrap_or_else(|| level.eject_items(own, state));
        if ejected {
            self.full = false;
        }
        ejected
    }

    fn full(&mut self, _: &mut Level, _: Inventory) -> bool {
        self.full
    }

    fn pull(&mut self, level: &mut Level, own: Inventory) -> bool {
        level.pull_directly(self, own.first).unwrap_or_else(|| level.suck_in_items(own))
    }
}

impl Level {
    fn eject_directly(&mut self, direct: &Direct, pos: Pos, state: BlockState) -> Option<bool> {
        let target = facing(state)?.relative(pos);
        let mut memo = self.tickers.hopper_memo(direct.id);
        let (moved, seen) = self.move_one(pos, direct.slot, target, memo.eject, Side::Eject)?;
        memo.eject = Some(seen);
        self.tickers.set_hopper_memo(direct.id, memo);
        let Some(moved) = moved else {
            return Some(false);
        };
        if moved.filled_empty && moved.kind != Kind::Hopper {
            self.block_entity_changed(target);
        }
        self.block_entity_changed(target);
        self.block_entity_changed(target);
        Some(true)
    }

    fn pull_directly(&mut self, direct: &Direct, pos: Pos) -> Option<bool> {
        let source = Direction::Up.relative(pos);
        let mut memo = self.tickers.hopper_memo(direct.id);
        let (moved, seen) = self.move_one(pos, direct.slot, source, memo.pull, Side::Pull)?;
        memo.pull = Some(seen);
        self.tickers.set_hopper_memo(direct.id, memo);
        moved?;
        self.block_entity_changed(pos);
        self.block_entity_changed(source);
        Some(true)
    }

    fn move_one(&mut self, own: Pos, own_hint: usize, other: Pos, seen: Option<Seen>, side: Side) -> Option<(Option<Moved>, Seen)> {
        if !self.is_inside_build_height(other[1]) {
            return None;
        }
        let (key, other_key) = ((own[0] >> 4, own[2] >> 4), (other[0] >> 4, other[2] >> 4));
        let seen = seen.filter(|seen| seen.at == other);
        let hint = seen.map_or(usize::MAX, |seen| seen.slot);
        let local = ((other[0] & 15) as usize, other[1], (other[2] & 15) as usize);
        let (moved, ends) = if other_key == key {
            let Kept { chunk, entities, .. } = self.chunks.kept_mut(&key)?;
            let ends = Ends::find(side, chunk.block(local.0, local.1, local.2), (&*entities, own, own_hint), (&*entities, other, hint))?;
            if ends.remembered(seen) {
                (None, ends)
            } else {
                let (own_entity, other_entity) = entities.pair_mut_unrevised(ends.own_slot, ends.other_slot)?;
                let moved = transfer(side, own_entity, other_entity, ends.kind);
                if moved.is_some() {
                    entities.revise(ends.own_slot);
                    entities.revise(ends.other_slot);
                }
                (moved, ends)
            }
        } else {
            let (Kept { entities: owns, .. }, Kept { chunk, entities: others, .. }) = self.chunks.kept_pair_mut(&key, &other_key)?;
            let ends = Ends::find(side, chunk.block(local.0, local.1, local.2), (&*owns, own, own_hint), (&*others, other, hint))?;
            if ends.remembered(seen) {
                (None, ends)
            } else {
                let (own_entity, _) = owns.get_mut_unrevised(own, ends.own_slot)?;
                let (other_entity, _) = others.get_mut_unrevised(other, ends.other_slot)?;
                let moved = transfer(side, own_entity, other_entity, ends.kind);
                if moved.is_some() {
                    owns.revise(ends.own_slot);
                    others.revise(ends.other_slot);
                }
                (moved, ends)
            }
        };
        self.touch_chunk(other_key);
        let failed = moved.is_none().then_some(ends.revisions);
        Some((moved, Seen { at: other, slot: ends.other_slot, failed }))
    }
}

struct Ends {
    own_slot: usize,
    other_slot: usize,
    revisions: (u64, u64),
    kind: Kind,
}

impl Ends {
    fn find(side: Side, state: BlockState, (owns, own, own_hint): (&BlockEntities, Pos, usize), (others, other, hint): (&BlockEntities, Pos, usize)) -> Option<Ends> {
        let (_, own_slot, own_revision) = owns.get_hinted(own, own_hint)?;
        let (other_entity, other_slot, other_revision) = others.get_hinted(other, hint)?;
        let kind = settled_kind(state, other_entity)?;
        if side == Side::Pull && kind != Kind::Hopper {
            return None;
        }
        Some(Ends { own_slot, other_slot, revisions: (own_revision, other_revision), kind })
    }

    fn remembered(&self, seen: Option<Seen>) -> bool {
        seen.is_some_and(|seen| seen.slot == self.other_slot && seen.failed == Some(self.revisions))
    }
}

fn transfer(side: Side, own: &mut BlockEntity, other: &mut BlockEntity, kind: Kind) -> Option<Moved> {
    match side {
        Side::Eject => eject_one(own, other, kind),
        Side::Pull => pull_one(own, other),
    }
}

fn eject_one(own: &mut BlockEntity, target: &mut BlockEntity, kind: Kind) -> Option<Moved> {
    let Data::Hopper(own) = &mut own.data else {
        return None;
    };
    let filled_empty = match &mut target.data {
        Data::Hopper(target) => {
            let was_empty = target.container.items.iter().all(Option::is_none);
            let filled_empty = insert_one(&mut own.container.items, &mut target.container.items, kind)?;
            if was_empty {
                restart(target, Some(own.ticked));
            }
            filled_empty
        }
        Data::Container(container) => insert_one(&mut own.container.items, &mut container.items, kind)?,
        _ => return None,
    };
    Some(Moved { kind, filled_empty })
}

fn insert_one(from: &mut [Option<ItemStack>], into: &mut [Option<ItemStack>], kind: Kind) -> Option<bool> {
    if into.iter().all(|slot| slot.as_ref().is_some_and(|stack| stack.count >= stack.max_stack_size())) {
        return None;
    }
    move_first(from, into, |stack| settled_accepts(kind, stack))
}

fn pull_one(own: &mut BlockEntity, source: &mut BlockEntity) -> Option<Moved> {
    let (Data::Hopper(own), Data::Hopper(source)) = (&mut own.data, &mut source.data) else {
        return None;
    };
    if source.container.items.iter().all(Option::is_none) {
        return None;
    }
    let was_empty = own.container.items.iter().all(Option::is_none);
    let filled_empty = move_first(&mut source.container.items, &mut own.container.items, |_| true)?;
    if was_empty {
        restart(own, Some(source.ticked));
    }
    Some(Moved { kind: Kind::Hopper, filled_empty })
}

fn move_first(from: &mut [Option<ItemStack>], into: &mut [Option<ItemStack>], accepts: impl Fn(&ItemStack) -> bool) -> Option<bool> {
    for source in from.iter_mut() {
        let Some(stack) = source.as_mut().filter(|stack| accepts(stack)) else {
            continue;
        };
        let Some(filled_empty) = place_one(stack, into) else {
            continue;
        };
        stack.count -= 1;
        if stack.count == 0 {
            *source = None;
        }
        return Some(filled_empty);
    }
    None
}

fn place_one(stack: &ItemStack, into: &mut [Option<ItemStack>]) -> Option<bool> {
    for target in into.iter_mut() {
        match target {
            None => {
                *target = Some(stack.copy_with_count(1));
                return Some(true);
            }
            Some(current) if merge_count(current, stack, 1).is_some_and(|count| count > 0) => {
                current.count += 1;
                return Some(false);
            }
            Some(_) => {}
        }
    }
    None
}
