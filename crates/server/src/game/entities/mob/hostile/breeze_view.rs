use calcite_ai::brain::Seer;
use calcite_ai::brain::mobs::breeze::{BreezeSound, BreezeView, update_activity};
use calcite_ai::{Combatant, Controlled};
use calcite_data::effect_ids::LEVITATION;
use calcite_physics::FluidState;
use calcite_protocol::play::EntityValue;

use super::super::golem::Lob;
use super::super::view::MobCtx;
use super::super::voice::sound_id;
use super::Hostile;
use crate::game::entities::data::{POSE, SILENT};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::play::look_rotation;

const IRON_GOLEM: &str = "minecraft:iron_golem";
const WIND_CHARGE: &str = "minecraft:breeze_wind_charge";
const WATER: &str = "minecraft:water";
const SLIDE_SOUND: &str = "minecraft:entity.breeze.slide";
const CHARGE_SOUND: &str = "minecraft:entity.breeze.charge";
const JUMP_SOUND: &str = "minecraft:entity.breeze.jump";
const INHALE_SOUND: &str = "minecraft:entity.breeze.inhale";
const SHOOT_SOUND: &str = "minecraft:entity.breeze.shoot";
const SOUND_VOLUME: f32 = 1.0;
const SHOOT_VOLUME: f32 = 1.5;
const SOUND_PITCH: f32 = 1.0;
const FIRING_LIFT: f32 = 0.3;
const RIDING_AIM: f64 = 0.8;
const STANDING_AIM: f64 = 0.3;
const SHOT_POWER: f32 = 0.7;
const BASE_UNCERTAINTY: i32 = 5;
const UNCERTAINTY_PER_DIFFICULTY: i32 = 4;

impl MobCtx<'_> {
    fn breeze(&self) -> bool {
        matches!(self.hostile.as_deref(), Some(Hostile::Breeze(_)))
    }

    pub(in super::super) fn breeze_spares(&self, target: &Combatant) -> bool {
        self.breeze() && !target.player && self.store.get(target.glimpse.id).is_none_or(|entity| entity.definition().name != IRON_GOLEM)
    }

    fn own_sound(&mut self, sound: &str, volume: f32) {
        if self.data.boolean(SILENT) {
            return;
        }
        let step = Footstep { sound: sound_id(sound).into(), volume, pitch: SOUND_PITCH, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, self.sound_source));
    }

    fn riding(&self, id: i32) -> bool {
        match self.players.iter().find(|player| player.glimpse.id == id) {
            Some(player) => player.vehicle.is_some(),
            None => self.store.get(id).is_some_and(|entity| entity.vehicle.is_some()),
        }
    }

    fn firing_y(&self) -> f64 {
        self.me.body.position[1] + f64::from(self.me.size.height / 2.0) + f64::from(FIRING_LIFT)
    }
}

impl BreezeView for MobCtx<'_> {
    fn pose(&self) -> i32 {
        self.current_pose()
    }

    fn set_pose(&mut self, pose: i32) {
        self.synched.push((POSE, EntityValue::Pose(pose)));
    }

    fn play_breeze_sound(&mut self, sound: BreezeSound) {
        match sound {
            BreezeSound::Charge => {
                let source = self.sound_source;
                self.entity_sound_in(CHARGE_SOUND, source, SOUND_VOLUME, SOUND_PITCH);
            }
            BreezeSound::Slide => self.own_sound(SLIDE_SOUND, SOUND_VOLUME),
            BreezeSound::Jump => self.own_sound(JUMP_SOUND, SOUND_VOLUME),
            BreezeSound::Land => self.own_sound(super::breeze::LAND_SOUND, SOUND_VOLUME),
            BreezeSound::Inhale => self.own_sound(INHALE_SOUND, SOUND_VOLUME),
            BreezeSound::Shoot => self.own_sound(SHOOT_SOUND, SHOOT_VOLUME),
        }
    }

    fn look_at(&mut self, target: [f64; 3]) {
        let [x, _, z] = self.me.body.position;
        let [y_rot, x_rot] = look_rotation([x, self.me.eye_y(), z], target);
        self.me.set_x_rot(x_rot);
        self.me.set_y_rot(y_rot);
        let turned = self.me.y_rot();
        self.me.set_y_head_rot(turned);
        self.me.living.x_rot_o = self.me.x_rot();
        self.me.living.y_rot_o = turned;
        let head = self.me.body.head;
        self.me.living.y_head_rot_o = head;
        self.me.living.y_body_rot = head;
        self.me.living.y_body_rot_o = head;
    }

    fn shoot_wind_charge(&mut self, target: i32) {
        let Some(living) = self.living(target) else {
            return;
        };
        let Some(entity) = calcite_data::entity_type_id(WIND_CHARGE) else {
            return;
        };
        let aim = if self.riding(target) { RIDING_AIM } else { STANDING_AIM };
        let [tx, ty, tz] = living.glimpse.position;
        let [x, _, z] = self.me.body.position;
        let firing_y = self.firing_y();
        let direction = [tx - x, ty + f64::from(living.glimpse.size[1]) * aim - firing_y, tz - z];
        let uncertainty = (BASE_UNCERTAINTY - i32::from(self.me.world.difficulty) * UNCERTAINTY_PER_DIFFICULTY) as f32;
        let lob = Lob { entity, stack: None, position: [x, firing_y, z], direction, power: SHOT_POWER, uncertainty };
        self.effects.push(Effect::Lob(Box::new(lob)));
    }

    fn head_rotation_of(&self, id: i32) -> Option<f32> {
        match self.players.iter().find(|player| player.glimpse.id == id) {
            Some(player) => Some(player.head_rotation),
            None => self.store.get(id).map(|entity| entity.body.head),
        }
    }

    fn clip_colliders(&self, from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
        let context = self.collision_context();
        let hit = self.me.world.levels[self.me.level].clip_colliders_for(from, to, &context);
        (!hit.miss).then_some(hit.location)
    }

    fn air_or_water(&self, block: [i32; 3]) -> bool {
        let state = self.me.world.block_state(self.me.level, block);
        state.is_air() || FluidState::of(state).is_in(WATER)
    }

    fn dangerous(&self, block: [i32; 3]) -> bool {
        crate::game::spawning::is_block_dangerous(self.kind, self.me.world.block_state(self.me.level, block))
    }

    fn passenger(&self) -> bool {
        self.passenger
    }

    fn levitating(&self) -> bool {
        self.me.living.effects.amplifier(LEVITATION).is_some()
    }
}

pub fn after_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
}
