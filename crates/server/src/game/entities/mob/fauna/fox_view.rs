use calcite_ai::{CombatView, Combatant, FOX_CROUCHING, FOX_DEFENDING, FOX_FACEPLANTED, FOX_INTERESTED, FOX_POUNCING, FOX_SLEEPING, FoxSound, FoxView, MobView, Owner, SunView};
use calcite_data::entity_data_ids::FOX_DATA_FLAGS_ID;
use calcite_data::{BlockState, entity_is};
use calcite_protocol::play::EntityValue;

use super::super::hostility::mob_combatant;
use super::super::view::MobCtx;
use super::super::state;
use super::fox::{self, MAX_CROUCH};
use super::keeper::{Sight, resolve};
use super::pet::is_tame;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::world::interaction::{is_true, value};

const ALERT_INFLATE: [f64; 3] = [12.0, 6.0, 12.0];
const ITEM_INFLATE: [f64; 3] = [8.0; 3];
const PATH_STEPS: i32 = 6;
const PATH_HEIGHT: i32 = 4;
const SWEET_BERRY_BUSH: &str = "minecraft:sweet_berry_bush";
const RIPE_AGE: i32 = 2;
const SNOW: &str = "minecraft:snow";
const ALERTING: [&str; 3] = ["Chicken", "Rabbit", "Monster"];

fn ripe(state: BlockState) -> bool {
    if state.block().name() == SWEET_BERRY_BUSH {
        return value(state, "age").and_then(|age| age.parse::<i32>().ok()).is_some_and(|age| age >= RIPE_AGE);
    }
    is_true(state, "berries")
}

impl MobCtx<'_> {
    fn fox_sleeping(entity: &Entity) -> bool {
        crate::game::entities::mob_sleep::is_sleeping(entity)
    }

    fn alerts(&self, entity: &Entity) -> bool {
        if entity_is(entity.kind, fox::CLASS_NAME) {
            return false;
        }
        if ALERTING.iter().any(|class| entity_is(entity.kind, class)) {
            return true;
        }
        let pet = state(entity).and_then(|mob| mob.kind.pet()).is_some();
        if pet {
            return !is_tame(&entity.data);
        }
        !self.trusts(entity.id) && !Self::fox_sleeping(entity)
    }

    fn fox_sound_effect(&mut self, name: &str) {
        if self.data.boolean(SILENT) {
            return;
        }
        let step = Footstep { sound: sound_id(name).into(), volume: 1.0, pitch: 1.0, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, NEUTRAL));
    }

    pub fn pause_fox_controls(&mut self) {
        let still = !self.can_move();
        let sleeping = self.has(FOX_SLEEPING);
        let tilted = [FOX_POUNCING, FOX_CROUCHING, FOX_INTERESTED, FOX_FACEPLANTED].into_iter().any(|flag| self.has(flag));
        self.controls.move_paused = still;
        self.controls.look_paused = sleeping;
        self.me.keeps_x_rot = tilted;
    }

    pub fn fox_set_target(&mut self, target: Option<i32>) {
        if self.fox_crouch.is_some() && target.is_none() && self.has(FOX_DEFENDING) {
            self.set_fox_flag(FOX_DEFENDING, false);
        }
    }
}

impl FoxView for MobCtx<'_> {
    fn fox_flags(&self) -> u8 {
        match self.pending(FOX_DATA_FLAGS_ID) {
            EntityValue::Byte(flags) => *flags,
            _ => 0,
        }
    }

    fn set_fox_flag(&mut self, flag: u8, on: bool) {
        let flags = self.fox_flags();
        self.synched.push(fox::flag_value(flags, flag, on));
    }

    fn jumping(&self) -> bool {
        self.me.living.jumping
    }

    fn input_idle(&self) -> bool {
        let living = &self.me.living;
        living.xxa == 0.0 && living.yya == 0.0 && living.zza == 0.0
    }

    fn thundering(&self) -> bool {
        self.me.world.levels[self.me.level].is_thundering()
    }

    fn in_powder_snow(&self) -> bool {
        self.in_powder_snow
    }

    fn has_shelter(&self) -> bool {
        let [x, y, z] = self.me.body.position;
        let top = y + f64::from(self.me.size.height);
        let block = [x.floor() as i32, top.floor() as i32, z.floor() as i32];
        !self.can_see_sky(block) && self.walk_target_value(block) >= 0.0
    }

    fn alertables(&self) -> Vec<Combatant> {
        let area = self.nearby_box(ALERT_INFLATE);
        let mut found = Vec::new();
        for id in self.store.search_with_players(&area) {
            if let Some(player) = self.players.iter().find(|player| player.glimpse.id == id) {
                let alerting = !player.spectator && !player.creative && !self.trusts(id) && !self.keeper_sleeping(id) && !player.discrete;
                if alerting {
                    found.push(Combatant::of_player(player));
                }
                continue;
            }
            let Some(entity) = self.store.get(id).filter(|entity| entity.id != self.id && state(entity).is_some()) else {
                continue;
            };
            if !entity.bounding_box().intersects(&area) || !self.alerts(entity) {
                continue;
            }
            found.extend(mob_combatant(entity, Some(self.kind)));
        }
        found
    }

    fn trusted(&self) -> Vec<Owner> {
        let sight = Sight { keepers: self.keepers, players: self.players, strays: &[], store: self.store, game_time: self.game_time() };
        fox::trusted(self.data).into_iter().filter_map(|uuid| resolve(uuid, &sight)).collect()
    }

    fn trusts(&self, id: i32) -> bool {
        self.uuid_of(id).is_some_and(|uuid| fox::trusted(self.data).contains(&uuid))
    }

    fn discrete(&self, id: i32) -> bool {
        self.players.iter().find(|player| player.glimpse.id == id).is_some_and(|player| player.discrete)
    }

    fn hurt_something(&self, id: i32) -> bool {
        match self.keepers.iter().find(|keeper| keeper.id == id) {
            Some(keeper) => keeper.hurt.is_some(),
            None => self.store.get(id).and_then(state).is_some_and(|mob| mob.combat.hurt_mob.is_some()),
        }
    }

    fn path_clear(&self, target: [f64; 3]) -> bool {
        let [x, y, z] = self.me.body.position;
        let (zdiff, xdiff) = (target[2] - z, target[0] - x);
        let slope = zdiff / xdiff;
        let level = &self.me.world.levels[self.me.level];
        for step in 0..PATH_STEPS {
            let fraction = f64::from(step as f32 / PATH_STEPS as f32);
            let dz = if slope == 0.0 { 0.0 } else { zdiff * fraction };
            let dx = if slope == 0.0 { xdiff * fraction } else { dz / slope };
            for height in 1..PATH_HEIGHT {
                let block = [(x + dx).floor() as i32, (y + f64::from(height)).floor() as i32, (z + dz).floor() as i32];
                if !level.block(block).block().is_replaceable() {
                    return false;
                }
            }
        }
        true
    }

    fn on_snow(&self) -> bool {
        self.me.world.levels[self.me.level].block(self.me.body.block_position()).block().name() == SNOW
    }

    fn mouth_empty(&self) -> bool {
        self.equipment.get(calcite_items::EquipmentSlot::MainHand).is_none_or(calcite_items::ItemStack::is_empty)
    }

    fn loose_items(&self) -> Vec<i32> {
        let area = self.nearby_box(ITEM_INFLATE);
        self.store
            .search(&area)
            .into_iter()
            .filter(|&id| {
                self.store.get(id).is_some_and(|entity| match &entity.behavior {
                    Behavior::Item(item) => !entity.removed && item.pickup_delay == 0 && entity.bounding_box().intersects(&area),
                    _ => false,
                })
            })
            .collect()
    }

    fn ripe_berries(&self, block: [i32; 3]) -> bool {
        ripe(self.me.world.levels[self.me.level].block(block))
    }

    fn pick_berries(&mut self, block: [i32; 3]) {
        self.effects.push(Effect::PickBerries(block));
    }

    fn fox_sound(&mut self, sound: FoxSound) {
        let name = match sound {
            FoxSound::Aggro => "minecraft:entity.fox.aggro",
            FoxSound::Sniff => "minecraft:entity.fox.sniff",
            FoxSound::Bite => "minecraft:entity.fox.bite",
        };
        self.fox_sound_effect(name);
    }

    fn clear_partner_states(&mut self, partner: i32) {
        self.effects.push(Effect::CalmFox(partner));
    }

    fn fully_crouched(&self) -> bool {
        self.fox_crouch.as_deref().is_some_and(|crouch| *crouch == MAX_CROUCH)
    }

    fn reset_crouch(&mut self) {
        if let Some(crouch) = self.fox_crouch.as_deref_mut() {
            *crouch = 0.0;
        }
    }
}

impl MobCtx<'_> {
    fn keeper_sleeping(&self, id: i32) -> bool {
        self.keepers.iter().find(|keeper| keeper.id == id).is_some_and(|keeper| keeper.sleeping)
    }
}
