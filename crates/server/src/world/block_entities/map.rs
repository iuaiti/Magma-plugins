use std::sync::atomic::{AtomicU64, Ordering};

use calcite_java::{JavaHash, OpenHashMap, grown_capacity, hash_map_order_in, new_set_capacity};

use super::{BlockEntity, Pos};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockPosKey(pub Pos);

impl JavaHash for BlockPosKey {
    fn java_hash(&self) -> i32 {
        let [x, y, z] = self.0;
        y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31).wrapping_add(x)
    }
}

pub struct BlockEntities {
    index: OpenHashMap<BlockPosKey, usize>,
    entities: Vec<BlockEntity>,
    revisions: Vec<u64>,
    clock: u64,
}

static CLOCKS: AtomicU64 = AtomicU64::new(0);
const CLOCK_SPAN: u64 = 1 << 32;

impl Default for BlockEntities {
    fn default() -> BlockEntities {
        BlockEntities { index: OpenHashMap::default(), entities: Vec::new(), revisions: Vec::new(), clock: CLOCKS.fetch_add(CLOCK_SPAN, Ordering::Relaxed) }
    }
}

impl BlockEntities {
    pub fn get(&self, pos: Pos) -> Option<&BlockEntity> {
        self.find(pos).map(|at| &self.entities[at])
    }

    pub fn get_mut(&mut self, pos: Pos) -> Option<&mut BlockEntity> {
        let at = self.find(pos)?;
        self.revise(at);
        Some(&mut self.entities[at])
    }

    pub fn get_mut_unrevised(&mut self, pos: Pos, hint: usize) -> Option<(&mut BlockEntity, usize)> {
        let at = self.slot_of(pos, hint)?;
        Some((&mut self.entities[at], at))
    }

    pub fn get_hinted(&self, pos: Pos, hint: usize) -> Option<(&BlockEntity, usize, u64)> {
        let at = self.slot_of(pos, hint)?;
        Some((&self.entities[at], at, self.revisions[at]))
    }

    pub fn pair_mut_unrevised(&mut self, first: usize, second: usize) -> Option<(&mut BlockEntity, &mut BlockEntity)> {
        if first == second || first.max(second) >= self.entities.len() {
            return None;
        }
        let (low, high) = self.entities.split_at_mut(first.max(second));
        let (low, high) = (&mut low[first.min(second)], &mut high[0]);
        Some(if first < second { (low, high) } else { (high, low) })
    }

    pub fn revise(&mut self, at: usize) {
        self.clock += 1;
        self.revisions[at] = self.clock;
    }

    fn slot_of(&self, pos: Pos, hint: usize) -> Option<usize> {
        match self.entities.get(hint) {
            Some(entity) if entity.pos == pos => Some(hint),
            _ => self.find(pos),
        }
    }

    fn find(&self, pos: Pos) -> Option<usize> {
        self.index.get(&BlockPosKey(pos)).copied()
    }

    pub fn insert(&mut self, entity: BlockEntity) {
        let key = BlockPosKey(entity.pos);
        if let Some(&at) = self.index.get(&key) {
            self.entities[at] = entity;
            self.revise(at);
            return;
        }
        self.index.insert(key, self.entities.len());
        self.entities.push(entity);
        self.revisions.push(0);
        self.revise(self.entities.len() - 1);
    }

    pub fn remove(&mut self, pos: Pos) -> Option<BlockEntity> {
        let at = self.index.remove(&BlockPosKey(pos))?;
        let removed = self.entities.swap_remove(at);
        self.revisions.swap_remove(at);
        if let Some(moved) = self.entities.get(at)
            && let Some(slot) = self.index.get_mut(&BlockPosKey(moved.pos))
        {
            *slot = at;
        }
        Some(removed)
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &BlockEntity> {
        self.index.values().map(|&at| &self.entities[at])
    }

    pub fn in_save_order(&self) -> Vec<&BlockEntity> {
        let entities: Vec<&BlockEntity> = self.iter().collect();
        let hashes: Vec<i32> = entities.iter().map(|entity| BlockPosKey(entity.pos).java_hash()).collect();
        let capacity = grown_capacity(new_set_capacity(), entities.len());
        hash_map_order_in(&hashes, capacity)
            .into_iter()
            .map(|index| entities[index])
            .collect()
    }
}
