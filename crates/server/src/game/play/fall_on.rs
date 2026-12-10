use calcite_protocol::play;
use calcite_random::RandomSource;

use super::PlayListener;
use super::combat::Arena;
use super::sight::Signal;
use crate::game::fall_blocks::Trampled;
use crate::game::fall_rules::{EGG_CHANCE, FallOn, block_fall_sound, powder_snow_landing_is_loud, trampling_size, tramples};
use crate::game::push_up::lift_height;
use crate::game::send;

const HONEY_SLIDE: &str = "minecraft:block.honey_block.slide";
const HONEY_EVENT: u8 = 54;
pub(super) const SMALL_FALL: &str = "minecraft:entity.player.small_fall";
pub(super) const BIG_FALL: &str = "minecraft:entity.player.big_fall";

impl PlayListener {
    pub(super) fn fall_on_block(&mut self, fall: FallOn, pos: [i32; 3], arena: &mut Arena) {
        match fall {
            FallOn::Damage(impact) => {
                self.cause_fall_damage(&impact, arena);
            }
            FallOn::Honey(impact) => {
                self.play_sound_to_others(HONEY_SLIDE, 1.0, 1.0, arena.shared);
                let packet = play::entity_event(self.entity_id, HONEY_EVENT);
                send(arena.commands, packet.clone());
                self.signal(Signal::ToTrackers(packet));
                if self.cause_fall_damage(&impact, arena) {
                    self.play_honey_fall_sound(pos, arena);
                }
            }
            FallOn::Trample(impact) => {
                self.trample(pos, impact.distance, arena);
                self.cause_fall_damage(&impact, arena);
            }
            FallOn::Egg(impact) => {
                if !self.under_spawn_protection(arena.shared, pos) && arena.shared.world.levels[self.level].random.draw_shared(|random| random.next_int_bounded(EGG_CHANCE)) == 0 {
                    self.signal(Signal::CrackEgg(pos, None));
                }
                self.cause_fall_damage(&impact, arena);
            }
            FallOn::PowderSnow(distance) => {
                if let Some(big) = powder_snow_landing_is_loud(distance) {
                    self.play_sound_to_others(if big { BIG_FALL } else { SMALL_FALL }, 1.0, 1.0, arena.shared);
                }
            }
            FallOn::Nothing => {}
        }
    }

    fn trample(&mut self, pos: [i32; 3], distance: f64, arena: &mut Arena) {
        let roll = arena.shared.world.levels[self.level].random.draw_shared(|random| random.next_float());
        let size = self.dimensions(arena.shared);
        if !tramples(roll, distance) || self.under_spawn_protection(arena.shared, pos) || !trampling_size(size.width, size.height) {
            return;
        }
        let level = &arena.shared.world.levels[self.level];
        let state = level.block(pos);
        let area = self.bounding_box(arena.shared);
        if let Some(base) = state.block().base_block()
            && let Some(grown) = level.grown_shape(state, base.default_state(), pos)
            && area.intersects(&grown.bounds())
            && !self.is_spectator()
        {
            self.push_up(arena.commands, lift_height(&area, &grown));
        }
        self.signal(Signal::Trample(Trampled { pos, trampler: self.profile.id, lifted: true }));
    }

    fn play_honey_fall_sound(&mut self, pos: [i32; 3], arena: &Arena) {
        let Some(sound) = block_fall_sound(arena.shared.world.block_state(self.level, pos)) else {
            return;
        };
        self.play_event_to_others(sound.event, sound.volume, sound.pitch, arena.shared);
    }
}
