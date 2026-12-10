use crate::outbox::Outbox;
use calcite_data::BlockState;
use calcite_items::{EquipmentSlot, ItemStack};
use calcite_protocol::play::{BlockHit, Sound};
use calcite_random::RandomSource;


use super::PlayListener;
use super::block_item::Used;
use super::scores::Scores;
use super::wear::Wear;
use crate::game::Shared;
use crate::game::sounds::{BLOCKS, PLAYERS, sound_id};
use crate::world::blocks::{Pos, UPDATE_ALL, UPDATE_ALL_IMMEDIATE};
use crate::world::game_events::{BLOCK_CHANGE, BLOCK_PLACE, Context};
use crate::world::interaction::{block_center, can_light, with_bool};

const FLINT_SOUND: &str = "minecraft:item.flintandsteel.use";
const CHARGE_SOUND: &str = "minecraft:item.firecharge.use";
const LIT: &str = "lit";
const FLINT_PITCH: f32 = 0.8;
const FLINT_PITCH_SPREAD: f32 = 0.4;
const CHARGE_PITCH_SPREAD: f32 = 0.2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Igniter {
    FlintAndSteel,
    FireCharge,
}

impl PlayListener {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ignite(
        &mut self,
        igniter: Igniter,
        stack: &mut ItemStack,
        hit: BlockHit,
        slot: EquipmentSlot,
        commands: &Outbox,
        shared: &mut Shared,
        scores: &mut Scores,
    ) -> Used {
        let forward = self.looking().direction();
        let level = &mut shared.world.levels[self.level];
        let state = level.block(hit.pos);
        let (pos, lit) = if can_light(state) {
            (hit.pos, with_bool(state, LIT, true))
        } else {
            let pos = hit.direction.relative(hit.pos);
            if !level.can_place_fire(pos, forward) {
                return Used::Fail;
            }
            (pos, BlockState::AIR)
        };
        self.ignite_at(igniter, (pos, hit.pos), lit, commands, shared);
        match igniter {
            Igniter::FlintAndSteel => {
                if lit.is_air() {
                    self.placed_block(pos, stack, commands, shared, scores.board);
                }
                self.hurt_and_break(stack, 1, slot, &mut Wear { shared, commands, scores });
            }
            Igniter::FireCharge => stack.count -= 1,
        }
        Used::Success { to_self: false }
    }

    fn ignite_at(&mut self, igniter: Igniter, (pos, clicked): (Pos, Pos), lit: BlockState, commands: &Outbox, shared: &mut Shared) {
        let source = self.vibration_source();
        if igniter == Igniter::FireCharge || !lit.is_air() {
            self.igniter_sound(igniter, pos, commands, shared);
        }
        let level = &mut shared.world.levels[self.level];
        let mut effects = Vec::new();
        let placed = if lit.is_air() { level.fire_state(pos) } else { lit };
        let flags = if igniter == Igniter::FlintAndSteel { UPDATE_ALL_IMMEDIATE } else { UPDATE_ALL };
        level.set_block(pos, placed, flags);
        let (event, at) = match (lit.is_air(), igniter) {
            (false, _) => (BLOCK_CHANGE, pos),
            (true, Igniter::FlintAndSteel) => (BLOCK_PLACE, clicked),
            (true, Igniter::FireCharge) => (BLOCK_PLACE, pos),
        };
        level.block_game_event(event, at, Context::of(Some(source), None));
        level.drain_events(&mut effects);
        self.apply_effects(commands, effects);
        if igniter == Igniter::FlintAndSteel && lit.is_air() {
            self.igniter_sound(igniter, pos, commands, shared);
        }
    }

    pub(super) fn igniter_sound(&mut self, igniter: Igniter, pos: Pos, commands: &Outbox, shared: &mut Shared) {
        let level = &mut shared.world.levels[self.level];
        let (event, source, pitch) = match igniter {
            Igniter::FlintAndSteel => (FLINT_SOUND, PLAYERS, level.random.next_float() * FLINT_PITCH_SPREAD + FLINT_PITCH),
            Igniter::FireCharge => {
                let pitch = (level.random.next_float() - level.random.next_float()) * CHARGE_PITCH_SPREAD + 1.0;
                (CHARGE_SOUND, BLOCKS, pitch)
            }
        };
        let seed = level.sound_seeds.borrow_mut().next_long();
        let sound = Sound { source, position: block_center(pos), volume: 1.0, pitch, seed };
        self.play_sound_at(sound_id(event), &sound, false, commands);
    }
}
