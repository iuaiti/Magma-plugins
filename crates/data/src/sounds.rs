use std::sync::OnceLock;

use crate::BlockState;
use crate::generated::{SOUND_SET_KEYS, STATE_SOUND_SETS};
use crate::instruments::SoundEvent;
use crate::tag_flags;
use crate::tags::tagged;

const NO_SET: u16 = u16::MAX;
const REGISTRY: &str = "minecraft:block_sound_set";
const WOODEN: &str = "minecraft:sounds_wooden";

pub struct BlockSoundSet {
    pub volume: f32,
    pub pitch: f32,
    pub break_sound: Option<SoundEvent>,
    pub step_sound: Option<SoundEvent>,
    pub place_sound: Option<SoundEvent>,
    pub hit_sound: Option<SoundEvent>,
    pub fall_sound: Option<SoundEvent>,
}

pub static EMPTY_SOUND_SET: BlockSoundSet = BlockSoundSet {
    volume: 1.0,
    pitch: 1.0,
    break_sound: None,
    step_sound: None,
    place_sound: None,
    hit_sound: None,
    fall_sound: None,
};

static SOUND_SETS: OnceLock<Vec<Option<(u32, BlockSoundSet)>>> = OnceLock::new();

pub fn sound_set_keys() -> &'static [&'static str] {
    &SOUND_SET_KEYS
}

pub fn install_block_sound_sets(sets: Vec<Option<(u32, BlockSoundSet)>>) {
    assert_eq!(sets.len(), SOUND_SET_KEYS.len(), "one loaded sound set per key a block names");
    if SOUND_SETS.set(sets).is_err() {
        panic!("the block sound sets are installed once per process");
    }
}

impl BlockState {
    pub fn sounds(self) -> &'static BlockSoundSet {
        self.sound_set().map_or(&EMPTY_SOUND_SET, |(_, set)| set)
    }

    pub fn has_wooden_sounds(self) -> bool {
        self.sound_set().is_some_and(|(id, _)| tagged(REGISTRY, WOODEN, *id))
    }

    fn sound_set(self) -> Option<&'static (u32, BlockSoundSet)> {
        let set = STATE_SOUND_SETS[usize::from(self.id())];
        if set == NO_SET {
            return None;
        }
        SOUND_SETS.get().expect("the world registries are loaded before block sounds are read")[usize::from(set)].as_ref()
    }

    pub fn is_climbable(self) -> bool {
        self.tag_flag(tag_flags::CLIMBABLE)
    }

    pub fn has_inside_step_sound(self) -> bool {
        self.tag_flag(tag_flags::INSIDE_STEP_SOUND)
    }

    pub fn has_combination_step_sound(self) -> bool {
        self.tag_flag(tag_flags::COMBINATION_STEP_SOUND)
    }

    pub fn has_crystal_sound(self) -> bool {
        self.tag_flag(tag_flags::CRYSTAL_SOUND)
    }
}
