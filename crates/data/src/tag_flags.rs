use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::tags::{TagSet, tags};

#[derive(Clone, Copy)]
pub(crate) struct TagFlag(u32);

pub(crate) const FENCES: TagFlag = TagFlag(1);
pub(crate) const WOODEN_FENCES: TagFlag = TagFlag(1 << 1);
pub(crate) const WALLS: TagFlag = TagFlag(1 << 2);
pub(crate) const WALL_POST_OVERRIDE: TagFlag = TagFlag(1 << 3);
pub(crate) const SNOW: TagFlag = TagFlag(1 << 4);
pub(crate) const HEIGHTMAP_MOTION: TagFlag = TagFlag(1 << 5);
pub(crate) const HEIGHTMAP_MOTION_NO_LEAVES: TagFlag = TagFlag(1 << 6);
pub(crate) const CLIMBABLE: TagFlag = TagFlag(1 << 7);
pub(crate) const INVALID_SPAWN_INSIDE: TagFlag = TagFlag(1 << 8);
pub(crate) const FIRE: TagFlag = TagFlag(1 << 9);
pub(crate) const CAMPFIRES: TagFlag = TagFlag(1 << 10);
pub(crate) const INSIDE_STEP_SOUND: TagFlag = TagFlag(1 << 11);
pub(crate) const COMBINATION_STEP_SOUND: TagFlag = TagFlag(1 << 12);
pub(crate) const CRYSTAL_SOUND: TagFlag = TagFlag(1 << 13);
pub(crate) const WASHED_AWAY: TagFlag = TagFlag(1 << 14);
pub(crate) const PUSH_UP: TagFlag = TagFlag(1 << 15);
pub(crate) const DRAG_DOWN: TagFlag = TagFlag(1 << 16);
pub(crate) const CAUSES_SUFFOCATION: TagFlag = TagFlag(1 << 17);
pub(crate) const SHULKER_BOXES: TagFlag = TagFlag(1 << 18);
pub(crate) const RAILS: TagFlag = TagFlag(1 << 19);
pub(crate) const FALL_DAMAGE_RESETTING: TagFlag = TagFlag(1 << 20);
pub(crate) const WATER: TagFlag = TagFlag(1);
pub(crate) const LAVA: TagFlag = TagFlag(1 << 1);
pub(crate) const BUBBLE_COLUMN_CAN_OCCUPY: TagFlag = TagFlag(1 << 2);
pub(crate) const SWIMMABLE: TagFlag = TagFlag(1 << 3);
pub(crate) const ENTITY_FLOATABLE: TagFlag = TagFlag(1 << 4);
pub(crate) const POWDER_SNOW_WALKABLE: TagFlag = TagFlag(1);
pub(crate) const FREEZE_IMMUNE: TagFlag = TagFlag(1 << 1);
pub(crate) const BURN_IN_DAYLIGHT: TagFlag = TagFlag(1 << 2);
pub(crate) const ILLAGER_FRIENDS: TagFlag = TagFlag(1 << 3);

const BLOCK_TAGS: [(&str, TagFlag); 21] = [
    ("minecraft:fences", FENCES),
    ("minecraft:wooden_fences", WOODEN_FENCES),
    ("minecraft:walls", WALLS),
    ("minecraft:wall_post_override", WALL_POST_OVERRIDE),
    ("minecraft:snow", SNOW),
    ("minecraft:blocks_motion_in_heightmap", HEIGHTMAP_MOTION),
    ("minecraft:blocks_motion_in_heightmap_no_leaves", HEIGHTMAP_MOTION_NO_LEAVES),
    ("minecraft:climbable", CLIMBABLE),
    ("minecraft:invalid_spawn_inside", INVALID_SPAWN_INSIDE),
    ("minecraft:fire", FIRE),
    ("minecraft:campfires", CAMPFIRES),
    ("minecraft:inside_step_sound_blocks", INSIDE_STEP_SOUND),
    ("minecraft:combination_step_sound_blocks", COMBINATION_STEP_SOUND),
    ("minecraft:crystal_sound_blocks", CRYSTAL_SOUND),
    ("minecraft:washed_away_by_fluids", WASHED_AWAY),
    ("minecraft:enables_bubble_column_push_up", PUSH_UP),
    ("minecraft:enables_bubble_column_drag_down", DRAG_DOWN),
    ("minecraft:causes_suffocation", CAUSES_SUFFOCATION),
    ("minecraft:shulker_boxes", SHULKER_BOXES),
    ("minecraft:rails", RAILS),
    ("minecraft:fall_damage_resetting", FALL_DAMAGE_RESETTING),
];
const FLUID_TAGS: [(&str, TagFlag); 5] = [
    ("minecraft:water", WATER),
    ("minecraft:lava", LAVA),
    ("minecraft:bubble_column_can_occupy", BUBBLE_COLUMN_CAN_OCCUPY),
    ("minecraft:swimmable", SWIMMABLE),
    ("minecraft:entity_floatable", ENTITY_FLOATABLE),
];
const ENTITY_TYPE_TAGS: [(&str, TagFlag); 4] = [
    ("minecraft:powder_snow_walkable_mobs", POWDER_SNOW_WALKABLE),
    ("minecraft:immune_to_freezing", FREEZE_IMMUNE),
    ("minecraft:burn_in_daylight", BURN_IN_DAYLIGHT),
    ("minecraft:illager_friends", ILLAGER_FRIENDS),
];

pub(crate) struct TagFlags {
    registry: &'static str,
    tagged: &'static [(&'static str, TagFlag)],
    table: OnceLock<Box<[AtomicU32]>>,
}

pub(crate) static BLOCK_FLAGS: TagFlags = TagFlags { registry: "minecraft:block", tagged: &BLOCK_TAGS, table: OnceLock::new() };
pub(crate) static FLUID_FLAGS: TagFlags = TagFlags { registry: "minecraft:fluid", tagged: &FLUID_TAGS, table: OnceLock::new() };
pub(crate) static ENTITY_TYPE_FLAGS: TagFlags = TagFlags { registry: "minecraft:entity_type", tagged: &ENTITY_TYPE_TAGS, table: OnceLock::new() };

impl TagFlags {
    fn computed(&self, set: &TagSet) -> Vec<u32> {
        let count = crate::registry(self.registry).map_or(0, |entries| entries.entries.len());
        let mut flags = vec![0u32; count];
        for (tag, flag) in self.tagged {
            for &member in set.get(self.registry, tag).unwrap_or_default() {
                if let Some(slot) = flags.get_mut(member as usize) {
                    *slot |= flag.0;
                }
            }
        }
        flags
    }

    fn table(&self) -> &[AtomicU32] {
        self.table.get_or_init(|| self.computed(&tags()).into_iter().map(AtomicU32::new).collect())
    }

    pub(crate) fn has(&self, id: usize, flag: TagFlag) -> bool {
        self.table().get(id).is_some_and(|flags| flags.load(Ordering::Relaxed) & flag.0 != 0)
    }

    fn refresh(&self, set: &TagSet) {
        let table = self.table();
        for (slot, flags) in table.iter().zip(self.computed(set)) {
            slot.store(flags, Ordering::Relaxed);
        }
    }
}

pub(crate) fn refresh_tag_flags(set: &TagSet) {
    BLOCK_FLAGS.refresh(set);
    FLUID_FLAGS.refresh(set);
    ENTITY_TYPE_FLAGS.refresh(set);
}

impl crate::BlockState {
    pub(crate) fn tag_flag(self, flag: TagFlag) -> bool {
        BLOCK_FLAGS.has(usize::from(self.block().id()), flag)
    }
}
