use crate::world::block_entities::ReleaseStatus;
use std::sync::LazyLock;

use calcite_data::{BlockState, BucketKind, FluidType, bucket, empty_bucket};
use calcite_items::{ItemStack, Patch};
use calcite_random::RandomSource;

use super::super::Level;
use super::super::blocks::{UPDATE_ALL, item_named, named, sound_event};
use super::super::fluids::{Emptying, FLUID_PICKUP, Poured};
use super::super::game_events::Context;
use super::super::interaction::{Effect, ParticleEffect, has_tag, is_water_potion, value, water_bottle};
use super::{Outcome, Source};

const BEEHIVES: &str = "minecraft:beehives";
const FLUID_PLACE: &str = "minecraft:fluid_place";
const HONEY_LEVEL: &str = "honey_level";
const FULL_HONEY: i32 = 5;
const CONVERTIBLE_TO_MUD: &str = "minecraft:convertible_to_mud";
const SPLASHES: i32 = 5;
const SPLASH_SPEED: f32 = 1.0;

static POWDER_SNOW: LazyLock<BlockState> = LazyLock::new(|| named("minecraft:powder_snow").default_state());
static MUD: LazyLock<BlockState> = LazyLock::new(|| named("minecraft:mud").default_state());
static EMPTY_POWDER_SNOW: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:item.bucket.empty_powder_snow"));
static BOTTLE_EMPTY: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:item.bottle.empty"));
static SPLASH: LazyLock<i32> = LazyLock::new(|| calcite_data::particle_id("minecraft:splash"));
static POWDER_SNOW_BUCKET: LazyLock<u32> = LazyLock::new(|| item_named("minecraft:powder_snow_bucket"));
static HONEY_BOTTLE: LazyLock<u32> = LazyLock::new(|| item_named("minecraft:honey_bottle"));
static GLASS_BOTTLE: LazyLock<u32> = LazyLock::new(|| item_named("minecraft:glass_bottle"));

pub(super) fn full_hive(state: BlockState) -> bool {
    has_tag(state, BEEHIVES) && value(state, HONEY_LEVEL).and_then(|level| level.parse::<i32>().ok()).is_some_and(|level| level >= FULL_HONEY)
}

fn single(item: u32) -> ItemStack {
    ItemStack::new(item, 1, Patch::default())
}

pub enum Pouring {
    Fluid(FluidType),
    Solid,
    Mob,
    Not,
}

pub fn pouring(stack: &ItemStack) -> Pouring {
    if stack.item == *POWDER_SNOW_BUCKET {
        return Pouring::Solid;
    }
    match bucket(stack.item) {
        Some(filled) if matches!(filled.kind, BucketKind::Mob { .. }) => Pouring::Mob,
        Some(filled) if !filled.fluid.is_empty() => Pouring::Fluid(filled.fluid),
        _ => Pouring::Not,
    }
}

impl Level {
    pub fn pour_bucket(&mut self, source: Source, stack: &mut ItemStack) -> Outcome {
        let poured = match pouring(stack) {
            Pouring::Fluid(fluid) => self.pour_fluid(source, fluid),
            Pouring::Solid => self.pour_powder_snow(source),
            Pouring::Mob | Pouring::Not => false,
        };
        if !poured {
            return Outcome::Failure;
        }
        self.consume_with_remainder(source, stack, single(empty_bucket()))
    }

    fn pour_fluid(&mut self, source: Source, fluid: FluidType) -> bool {
        let emptying = Emptying { fluid, shift: false, creative: false, source: None, quiet: false };
        let mut effects = Vec::new();
        if self.empty_bucket(&emptying, source.target(), None, &mut effects).is_none() {
            return false;
        }
        for effect in effects {
            self.queue_effect(effect);
        }
        true
    }

    fn pour_powder_snow(&mut self, source: Source) -> bool {
        let target = source.target();
        if !self.is_in_world_bounds(target) || !self.is_empty_block(target) {
            return false;
        }
        self.set_block(target, *POWDER_SNOW, UPDATE_ALL);
        self.block_game_event(FLUID_PLACE, target, Context::default());
        self.play_sound(*EMPTY_POWDER_SNOW, target, 1.0, 1.0);
        true
    }

    pub fn pour_mob_bucket(&mut self, source: Source, fluid: FluidType) -> Option<Poured> {
        if fluid.is_empty() {
            return Some(Poured::Placed);
        }
        let emptying = Emptying { fluid, shift: false, creative: false, source: None, quiet: true };
        let mut effects = Vec::new();
        let poured = self.empty_bucket(&emptying, source.target(), None, &mut effects)?;
        for effect in effects {
            self.queue_effect(effect);
        }
        Some(poured)
    }

    pub fn fill_bucket(&mut self, source: Source, stack: &mut ItemStack) -> Outcome {
        let target = source.target();
        let state = self.block(target);
        let Some(pickup) = state.block().bucket_pickup() else {
            return Outcome::Failure;
        };
        let Some(filled) = self.pickup_block(target, state, false) else {
            return Outcome::Failure;
        };
        if let Some(sound) = pickup.sound {
            self.play_sound(sound, target, 1.0, 1.0);
        }
        self.block_game_event(FLUID_PICKUP, target, Context::default());
        self.consume_with_remainder(source, stack, single(filled))
    }

    pub fn fill_bottle(&mut self, source: Source, stack: &mut ItemStack) -> Outcome {
        let target = source.target();
        let state = self.block(target);
        if full_hive(state) {
            self.reset_honey(state, target);
            self.release_hive(target, state, ReleaseStatus::Released, None);
            return self.take_liquid(source, stack, single(*HONEY_BOTTLE));
        }
        if state.fluid().is_water() {
            return self.take_liquid(source, stack, water_bottle());
        }
        Outcome::Failure
    }

    fn take_liquid(&mut self, source: Source, stack: &mut ItemStack, filled: ItemStack) -> Outcome {
        self.block_game_event(FLUID_PICKUP, source.pos, Context::default());
        self.consume_with_remainder(source, stack, filled)
    }

    pub fn convert_to_mud(&mut self, source: Source, stack: &mut ItemStack) -> Outcome {
        let target = source.target();
        if !is_water_potion(stack) || !has_tag(self.block(target), CONVERTIBLE_TO_MUD) {
            return Outcome::Failure;
        }
        let [x, y, z] = source.pos.map(f64::from);
        for _ in 0..SPLASHES {
            let position = [x + self.random.next_double(), y + 1.0, z + self.random.next_double()];
            self.queue_effect(Effect::Particle(ParticleEffect { kind: *SPLASH, position, spread: [0.0; 3], speed: SPLASH_SPEED, count: 1 }));
        }
        self.play_sound(*BOTTLE_EMPTY, source.pos, 1.0, 1.0);
        self.block_game_event(FLUID_PLACE, source.pos, Context::default());
        self.set_block(target, *MUD, UPDATE_ALL);
        self.consume_with_remainder(source, stack, single(*GLASS_BOTTLE))
    }
}
