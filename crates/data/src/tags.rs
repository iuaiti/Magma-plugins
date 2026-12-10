use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};

use crate::BlockState;
use crate::generated::TAGS;

const BLOCK_REGISTRY: &str = "minecraft:block";

pub struct TagSet {
    registries: Vec<RegistryTagSet>,
}

#[derive(Clone)]
pub struct RegistryTagSet {
    pub registry: &'static str,
    pub tags: Vec<NamedTag>,
}

#[derive(Clone)]
pub struct NamedTag {
    pub name: String,
    pub entries: Vec<u32>,
}

impl TagSet {
    pub fn new(mut registries: Vec<RegistryTagSet>) -> TagSet {
        registries.retain(|registry| !registry.tags.is_empty());
        registries.sort_by_key(|registry| registry.registry);
        for registry in &mut registries {
            registry.tags.sort_by(|left, right| left.name.cmp(&right.name));
        }
        TagSet { registries }
    }

    pub fn built_in() -> TagSet {
        TagSet::new(
            TAGS.iter()
                .map(|registry| RegistryTagSet {
                    registry: registry.registry,
                    tags: registry
                        .tags
                        .iter()
                        .map(|tag| NamedTag {
                            name: tag.name.to_owned(),
                            entries: tag.entries.to_vec(),
                        })
                        .collect(),
                })
                .collect(),
        )
    }

    pub fn registries(&self) -> &[RegistryTagSet] {
        &self.registries
    }

    pub fn networked(&self) -> Vec<&RegistryTagSet> {
        self.registries.iter().filter(|registry| crate::registries::is_networked(registry.registry)).collect()
    }

    pub fn registry(&self, registry: &str) -> Option<&RegistryTagSet> {
        self.registries.iter().find(|candidate| candidate.registry == registry)
    }

    pub fn get(&self, registry: &str, tag: &str) -> Option<&[u32]> {
        TAG_MEMO.with(|memo| {
            let slot = memo.slot(registry.as_ptr() as usize, tag);
            let guess = slot.get();
            let (set, index) = ((guess >> SET_SHIFT) as usize, (guess & INDEX_MASK) as usize);
            if let Some(found) = self
                .registries
                .get(set)
                .filter(|found| found.registry == registry)
                .and_then(|found| found.tags.get(index))
                && found.name == tag
            {
                return Some(found.entries.as_slice());
            }
            let set = self
                .registries
                .iter()
                .position(|candidate| candidate.registry == registry)?;
            let tags = &self.registries[set].tags;
            let index = tags
                .binary_search_by(|candidate| candidate.name.as_str().cmp(tag))
                .ok()?;
            if set < 1 << (32 - SET_SHIFT) && index <= INDEX_MASK as usize {
                slot.set((set as u32) << SET_SHIFT | index as u32);
            }
            Some(tags[index].entries.as_slice())
        })
    }

    pub fn names(&self, registry: &str) -> impl Iterator<Item = &str> {
        self.registry(registry).into_iter().flat_map(|tags| tags.tags.iter().map(|tag| tag.name.as_str()))
    }
}

const SET_SHIFT: u32 = 24;
const INDEX_MASK: u32 = (1 << SET_SHIFT) - 1;

thread_local! {
    static TAG_MEMO: crate::memo::Memo = const { crate::memo::Memo::new() };
}

static CURRENT: LazyLock<RwLock<Arc<TagSet>>> =
    LazyLock::new(|| RwLock::new(Arc::new(TagSet::built_in())));

static GENERATION: AtomicU64 = AtomicU64::new(1);

pub fn tag_generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

thread_local! {
    static SEEN: RefCell<(u64, Arc<TagSet>)> = RefCell::new((0, Arc::new(TagSet { registries: Vec::new() })));
}

pub fn tagged(registry: &str, tag: &str, id: u32) -> bool {
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        let generation = tag_generation();
        if seen.0 != generation {
            *seen = (generation, tags());
        }
        seen.1.get(registry, tag).is_some_and(|entries| entries.contains(&id))
    })
}

pub fn tags() -> Arc<TagSet> {
    Arc::clone(&CURRENT.read().expect("the tag set lock is never poisoned"))
}

pub struct LiveTag {
    registry: &'static str,
    name: Box<str>,
    generation: AtomicU64,
    members: Box<[AtomicBool]>,
}

impl LiveTag {
    pub fn new(registry: &'static str, name: &str) -> LiveTag {
        let size = if registry == BLOCK_REGISTRY {
            crate::Block::count()
        } else {
            crate::registry(registry).map_or(0, |entries| entries.entries.len())
        };
        let tag = LiveTag {
            registry,
            name: name.into(),
            generation: AtomicU64::new(0),
            members: (0..size).map(|_| AtomicBool::new(false)).collect(),
        };
        tag.refresh(tag_generation());
        tag
    }

    fn refresh(&self, generation: u64) {
        let mut held = vec![false; self.members.len()];
        for &id in tags().get(self.registry, &self.name).unwrap_or(&[]) {
            if let Some(member) = held.get_mut(id as usize) {
                *member = true;
            }
        }
        for (member, held) in self.members.iter().zip(held) {
            member.store(held, Ordering::Relaxed);
        }
        self.generation.store(generation, Ordering::Relaxed);
    }

    pub fn contains(&self, id: usize) -> bool {
        let generation = tag_generation();
        if self.generation.load(Ordering::Relaxed) != generation {
            self.refresh(generation);
        }
        self.members.get(id).is_some_and(|member| member.load(Ordering::Relaxed))
    }
}

impl BlockState {
    pub fn is_in_tag(self, tag: &str) -> bool {
        tagged(BLOCK_REGISTRY, tag, u32::from(self.block().id()))
    }
}

pub fn restore_tags(tags: Arc<TagSet>) {
    crate::damage_types::refresh_damage_tags(&tags);
    crate::tag_flags::refresh_tag_flags(&tags);
    crate::dimensions::refresh_dimension_tags(&tags);
    *CURRENT.write().expect("the tag set lock is never poisoned") = tags;
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn install_tags(tags: TagSet) {
    crate::damage_types::refresh_damage_tags(&tags);
    crate::tag_flags::refresh_tag_flags(&tags);
    crate::dimensions::refresh_dimension_tags(&tags);
    *CURRENT.write().expect("the tag set lock is never poisoned") = Arc::new(tags);
    GENERATION.fetch_add(1, Ordering::Relaxed);
}
