use calcite_ai::brain::mobs::sniffer::{DIGGING, FEELING_HAPPY, RISING, SCENTING, SNIFFING, SnifferView, head_block_of, update_activity};
use calcite_data::GameEvent;
use calcite_data::entity_data_ids::{SNIFFER_DATA_DROP_SEED_AT_TICK, SNIFFER_DATA_STATE};
use calcite_loot::{EntityParams, loot_table};
use calcite_protocol::play::{self, EntityValue};
use calcite_random::{LegacyRandom, RandomSource};

use super::sniffer::{self, EGG_PLOP_PITCH, EGG_PLOP_SPREAD, is_sniffer};
use super::view::{Brood, MobCtx};
use super::voice::sound_id;
use crate::game::entities::aftermath::roll_entity_loot;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::game_event_on;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::NEUTRAL;
use crate::world::World;
use crate::world::interaction::block_center;

const DIGGABLE: &str = "minecraft:sniffer_diggable_block";
const DIGGING_TABLE: &str = "minecraft:gameplay/sniffer_digging";
const ENTITY_ACTION: &str = "minecraft:entity_action";
const DIGGING_EVENT: u8 = 63;
const DROP_SEED_OFFSET: i32 = 120;
const DIGGING_EVENT_PERIOD: i32 = 10;
const VOLUME: f32 = 1.0;
const PITCH: f32 = 1.0;
const BABY_SCENTING_PITCH: f32 = 1.3;

impl MobCtx<'_> {
    fn current_sniffer_state(&self) -> i32 {
        let synched = self.synched.iter().rev().find(|(slot, _)| *slot == SNIFFER_DATA_STATE);
        match synched {
            Some((_, EntityValue::Id(_, state))) => *state,
            _ => sniffer::state(self.data),
        }
    }

    fn sniffer_sound(&mut self, sound: &str, pitch: f32) {
        if self.data.boolean(SILENT) {
            return;
        }
        let step = Footstep { sound: sound_id(sound).into(), volume: VOLUME, pitch, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, NEUTRAL));
    }

    fn set_sniffer_state(&mut self, state: i32) {
        self.synched.push((SNIFFER_DATA_STATE, sniffer::state_value(state)));
        self.refit_to(sniffer::dimensions_in(self.adult_size(), self.baby, state));
    }

    pub(super) fn sniffer_egg(&mut self) -> Brood {
        let pitch = (self.random.next_float() - self.random.next_float()) * EGG_PLOP_SPREAD + EGG_PLOP_PITCH;
        let at = self.me.body.position;
        let plop = (!self.data.boolean(SILENT)).then(|| sniffer::plop(at, pitch));
        Brood::SnifferEgg { at, plop }
    }
}

impl SnifferView for MobCtx<'_> {
    fn sniffer_state(&self) -> i32 {
        self.current_sniffer_state()
    }

    fn transition_to(&mut self, state: i32) {
        match state {
            FEELING_HAPPY => self.sniffer_sound("minecraft:entity.sniffer.happy", PITCH),
            SNIFFING => self.sniffer_sound("minecraft:entity.sniffer.sniffing", PITCH),
            RISING => self.sniffer_sound("minecraft:entity.sniffer.digging_stop", PITCH),
            _ => {}
        }
        self.set_sniffer_state(state);
        match state {
            SCENTING => {
                let pitch = if self.baby { BABY_SCENTING_PITCH } else { PITCH };
                self.sniffer_sound("minecraft:entity.sniffer.scenting", pitch);
            }
            DIGGING => {
                self.synched.push((SNIFFER_DATA_DROP_SEED_AT_TICK, EntityValue::Int(self.tick_count + DROP_SEED_OFFSET)));
                self.effects.push(Effect::ToTrackers(play::entity_event(self.id, DIGGING_EVENT)));
            }
            _ => {}
        }
    }

    fn passenger(&self) -> bool {
        self.passenger
    }

    fn diggable(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).is_in_tag(DIGGABLE)
    }

    fn within_border(&self, block: [i32; 3]) -> bool {
        self.block_within_border(block)
    }

    fn on_pos(&self) -> [i32; 3] {
        self.me.body.on_pos()
    }
}

pub fn may_mate(mob: &MobCtx, partner: i32) -> bool {
    if calcite_data::entity_types()[mob.kind].name != sniffer::SNIFFER {
        return true;
    }
    let partner_state = mob.store.get(partner).filter(|entity| is_sniffer(entity)).map(|entity| sniffer::state(&entity.data));
    sniffer::can_mate_in(mob.current_sniffer_state()) && partner_state.is_some_and(sniffer::can_mate_in)
}

pub fn after_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
}

fn head_block(entity: &Entity) -> [i32; 3] {
    let [y_rot, x_rot] = entity.body.rotation;
    head_block_of(entity.body.position, x_rot, y_rot)
}

pub fn tick_start(entity: &Entity, (world, level): (&World, usize), level_random: &mut LegacyRandom, effects: &mut Vec<Effect>) {
    if !is_sniffer(entity) || sniffer::state(&entity.data) != DIGGING {
        return;
    }
    let head = head_block(entity);
    if entity.tick_count % DIGGING_EVENT_PERIOD == 0 {
        effects.push(game_event_on(entity, GameEvent::named(ENTITY_ACTION), block_center(head), None));
    }
    if entity.data.int(SNIFFER_DATA_DROP_SEED_AT_TICK) == entity.tick_count {
        drop_seed(entity, head, (world, level), level_random, effects);
    }
}

fn drop_seed(entity: &Entity, head: [i32; 3], (world, level): (&World, usize), level_random: &mut LegacyRandom, effects: &mut Vec<Effect>) {
    if let Some(table) = loot_table(DIGGING_TABLE) {
        let params = EntityParams { this: super::loot_facts(entity, &world.levels[level]), texts: entity.loot_texts.clone(), ..EntityParams::default() };
        let at = head.map(f64::from);
        let drops = crate::uncaught::uncaught(roll_entity_loot(world, level, &table, (entity.body.position, None, &params), level_random));
        effects.extend(drops.into_iter().map(|stack| Effect::DropAt(stack, at)));
    }
    if !entity.data.boolean(SILENT) {
        let step = Footstep { sound: sound_id("minecraft:entity.sniffer.drop_seed").into(), volume: VOLUME, pitch: PITCH, position: entity.body.position };
        effects.push(Effect::Sound(step, NEUTRAL));
    }
}
