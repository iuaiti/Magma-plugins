use calcite_items::{EquipmentSlot, ItemStack, SoundRef};
use calcite_java::mth;
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::super::PlayListener;
use super::super::wear::Wear;
use super::sounds::registered;
use super::{Stage, UseOrigin, UseResult, cooldown_group};
use crate::game::send;
use crate::game::sounds::PLAYERS;

const SPYGLASS_USE: &str = "minecraft:item.spyglass.use";
const SPYGLASS_STOP: &str = "minecraft:item.spyglass.stop_using";
const INSTRUMENT_PLAY: &str = "minecraft:instrument_play";
const RECORDS: i32 = 2;
const RANGE_PER_VOLUME: f32 = 16.0;
const TICKS_PER_SECOND: f32 = 20.0;

pub fn instrument_ticks(seconds: f32) -> i32 {
    mth::floor(f64::from(seconds * TICKS_PER_SECOND))
}

impl PlayListener {
    pub(super) fn look_through_spyglass(&mut self, stack: &ItemStack, slot: EquipmentSlot, origin: &mut UseOrigin) -> UseResult {
        self.sound_for_others(registered(SPYGLASS_USE), PLAYERS, 1.0, 1.0, &mut origin.context());
        self.award_item_used(stack.item, origin.commands, origin.scores);
        self.start_using_item(slot, stack);
        UseResult::CONSUME
    }

    pub(super) fn stop_spyglass<'b>(&mut self, context: &mut impl Stage<'b>) {
        self.sound_for_others(registered(SPYGLASS_STOP), PLAYERS, 1.0, 1.0, context);
    }

    pub(super) fn play_instrument(&mut self, stack: &mut ItemStack, slot: EquipmentSlot, origin: &mut UseOrigin) -> UseResult {
        let Some(instrument) = stack.instrument() else {
            return UseResult::Fail;
        };
        let sound = match instrument.sound {
            SoundRef::Registered(id) => OwnedSound::Registered(id),
            SoundRef::Direct(name, range) => OwnedSound::Direct(name.to_owned(), range),
        };
        let (volume, use_duration, wear) = (instrument.range / RANGE_PER_VOLUME, instrument.use_duration, instrument.durability_damage);
        self.start_using_item(slot, stack);
        self.instrument_sound(&sound, volume, &mut origin.context());
        self.vibrate(INSTRUMENT_PLAY);
        if wear > 0 {
            self.hurt_and_break(stack, wear, slot, &mut Wear { shared: origin.shared, commands: origin.commands, scores: origin.scores });
        }
        if use_duration > 0.0 {
            let packet = self.add_cooldown(cooldown_group(stack), instrument_ticks(use_duration));
            send(origin.commands, packet);
        }
        self.award_item_used(stack.item, origin.commands, origin.scores);
        UseResult::CONSUME
    }

    fn instrument_sound<'b>(&mut self, sound: &OwnedSound, volume: f32, context: &mut impl Stage<'b>) {
        let seed = context.shared().world.levels[self.level].sound_seeds.borrow_mut().next_long();
        let packet = match sound {
            OwnedSound::Registered(id) => play::sound_entity(*id as i32, RECORDS, self.entity_id, volume, 1.0, seed),
            OwnedSound::Direct(name, range) => play::direct_sound_entity(name, *range, (RECORDS, self.entity_id), (volume, 1.0), seed)
                .expect("an identifier fits a sound packet"),
        };
        self.entity_sound_for_others(packet, volume, context);
    }
}

enum OwnedSound {
    Registered(u32),
    Direct(String, Option<f32>),
}
