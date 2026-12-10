use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use calcite_data::{Block, LiveTag};

const BLOCK_REGISTRY: &str = "minecraft:block";
const FLUID_REGISTRY: &str = "minecraft:fluid";

pub struct BlockTag(LiveTag);

impl BlockTag {
    pub fn load(name: &str) -> BlockTag {
        BlockTag(LiveTag::new(BLOCK_REGISTRY, name))
    }

    pub fn contains(&self, block: Block) -> bool {
        self.0.contains(usize::from(block.id()))
    }
}

pub fn fluid_tag(name: &str) -> Vec<u32> {
    calcite_data::tags().get(FLUID_REGISTRY, name).map(<[u32]>::to_vec).unwrap_or_default()
}

#[derive(Debug)]
pub struct LiveIds {
    registry: &'static str,
    name: Box<str>,
    generation: AtomicU64,
    ids: RwLock<Arc<[u32]>>,
}

impl LiveIds {
    pub fn load(registry: &'static str, name: &str) -> LiveIds {
        let live = LiveIds { registry, name: name.into(), generation: AtomicU64::new(0), ids: RwLock::new(Arc::from([])) };
        live.refresh(calcite_data::tag_generation());
        live
    }

    fn refresh(&self, generation: u64) {
        let ids: Arc<[u32]> = calcite_data::tags().get(self.registry, &self.name).unwrap_or(&[]).into();
        *self.ids.write().expect("the tag ids lock is never poisoned") = ids;
        self.generation.store(generation, Ordering::Relaxed);
    }

    pub fn ids(&self) -> Arc<[u32]> {
        let generation = calcite_data::tag_generation();
        if self.generation.load(Ordering::Relaxed) != generation {
            self.refresh(generation);
        }
        Arc::clone(&self.ids.read().expect("the tag ids lock is never poisoned"))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum IdSet<T: 'static> {
    Listed(&'static [T]),
    Tagged { ids: &'static LiveIds, member: fn(u32) -> T },
}

impl<T: Clone> IdSet<T> {
    pub fn tagged(registry: &'static str, name: &str, member: fn(u32) -> T) -> IdSet<T> {
        IdSet::Tagged { ids: Box::leak(Box::new(LiveIds::load(registry, name))), member }
    }

    pub fn is_tagged(&self) -> bool {
        matches!(self, IdSet::Tagged { .. })
    }

    pub fn members(&self) -> Cow<'static, [T]> {
        match self {
            IdSet::Listed(listed) => Cow::Borrowed(listed),
            IdSet::Tagged { ids, member } => Cow::Owned(ids.ids().iter().map(|&id| member(id)).collect()),
        }
    }
}
