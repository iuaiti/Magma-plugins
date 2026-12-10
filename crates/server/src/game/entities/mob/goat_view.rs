
use calcite_ai::brain::behaviors::{JumpSound, JumperView, RamView};
use calcite_ai::brain::mobs::goat::{GoatView, RamSound, update_activity};
use calcite_ai::brain::{BrainMob, Living};
use calcite_ai::{CombatTargeting, CombatView};
use calcite_data::attribute_ids::{ATTACK_DAMAGE, GRAVITY, JUMP_STRENGTH};
use calcite_data::damage_type_ids::MOB_ATTACK_NO_AGGRO;
use calcite_data::game_rule_ids::MOB_GRIEFING;
use calcite_protocol::play::{self, EntityValue};
use calcite_random::{LegacyRandom, RandomSource};

use super::frog;
use super::goat::{self, LONG_JUMPING_POSE};
use super::view::MobCtx;
use super::voice::sound_id;
use crate::game::entities::data::{NO_GRAVITY, POSE};
use crate::game::entities::effect::Heard;
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Afflicted, Footstep};
use crate::game::sounds::NEUTRAL;
use crate::game::entity_collisions::no_hard_collision;
use crate::physics::{Aabb, no_collision_for};
use crate::world::interaction::{hits_border, within_bounds};

const STANDING_POSE: i32 = 0;
const HONEY_BLOCK: &str = "minecraft:honey_block";
const SNAPS_GOAT_HORN: &str = "minecraft:snaps_goat_horn";
const FROG_PREFER_JUMP_TO: &str = "minecraft:frog_prefer_jump_to";
const ARMOR_STAND: &str = "minecraft:armor_stand";
const BORDER_MARGIN: f64 = 1.0e-5f32 as f64;
const VOICE_SPREAD: f32 = 0.2;
const ADULT_PITCH: f32 = 1.0;
const BABY_PITCH: f32 = 1.5;
const SOUND_VOLUME: f32 = 1.0;
const LANDING_VOLUME: f32 = 2.0;
const SOUND_PITCH: f32 = 1.0;
const HORN_SPREAD: (f32, f32) = (-0.2, 0.2);
const HORN_LIFT: (f32, f32) = (0.3, 0.7);

fn between(random: &mut LegacyRandom, (min, max): (f32, f32)) -> f64 {
    f64::from(random.next_float() * (max - min) + min)
}

pub struct Ram {
    pub target: i32,
    pub kind: usize,
    pub damage: f32,
    pub power: f64,
    pub direction: [f64; 3],
    pub shield_check: bool,
    pub position: [f64; 3],
}

impl MobCtx<'_> {
    pub(super) fn entity_sound(&mut self, sound: &str, volume: f32, pitch: f32) {
        self.entity_sound_in(sound, NEUTRAL, volume, pitch);
    }

    pub(super) fn entity_sound_in(&mut self, sound: &str, source: i32, volume: f32, pitch: f32) {
        let step = Footstep { sound: sound_id(sound).into(), volume, pitch, position: self.me.body.position };
        self.effects.push(Effect::Heard(Heard { sound: step, source, entity: true, except: None }));
    }

    fn screams(&self) -> bool {
        goat::screaming(self.data)
    }

    pub fn goat_ram_targetable(&mut self, target: i32) -> bool {
        let Some(living) = calcite_ai::brain::Seer::living(self, target) else {
            return false;
        };
        let Some(combatant) = CombatView::combatant(self, target) else {
            return false;
        };
        let selected = self.rammable(&living);
        CombatTargeting::new().test(self, &combatant, |_| selected)
    }

    fn rammable(&self, living: &Living) -> bool {
        let goat = calcite_data::entity_type_id(goat::GOAT).map(|kind| kind as u32);
        Some(living.kind) != goat && self.chargeable(living)
    }

    pub(super) fn chargeable(&self, living: &Living) -> bool {
        let armor_stand = calcite_data::entity_type_id(ARMOR_STAND).map(|kind| kind as u32);
        let griefing = self.me.world.rules.boolean(MOB_GRIEFING);
        let glimpse = living.glimpse;
        let area = Aabb::of_body(glimpse.position, glimpse.size[0], glimpse.size[1]);
        let border = &self.me.world.levels[self.me.level].border;
        let inside = within_bounds(border, area.min[0], area.min[2]) && within_bounds(border, area.max[0] - BORDER_MARGIN, area.max[2] - BORDER_MARGIN);
        (griefing || Some(living.kind) != armor_stand) && inside
    }

    fn block_named(&self, block: [i32; 3], name: &str) -> bool {
        self.me.world.block_state(self.me.level, block).block().name() == name
    }
}

impl JumperView for MobCtx<'_> {
    fn on_honey(&self) -> bool {
        let block = self.me.body.position.map(|axis| axis.floor() as i32);
        self.block_named(block, HONEY_BLOCK)
    }

    fn jump_strength(&self) -> f64 {
        self.me.living.attributes.value(JUMP_STRENGTH)
    }

    fn jump_boost_power(&self) -> f32 {
        Afflicted::of(&self.me.living.effects).jump_boost
    }

    fn gravity(&self) -> f64 {
        let weightless = self.me.no_gravity.unwrap_or_else(|| self.data.boolean(NO_GRAVITY));
        if weightless { 0.0 } else { self.me.living.attributes.value(GRAVITY) }
    }

    fn set_delta_movement(&mut self, delta: [f64; 3]) {
        self.me.body.delta = delta;
    }

    fn set_discard_friction(&mut self, discard: bool) {
        self.me.living.discard_friction = discard;
    }

    fn set_long_jumping(&mut self, long_jumping: bool) {
        let pose = if long_jumping { LONG_JUMPING_POSE } else { STANDING_POSE };
        self.synched.push((POSE, EntityValue::Pose(pose)));
        if calcite_data::entity_types()[self.kind].name == goat::GOAT {
            self.refit_to(goat::posed(self.adult_size(), self.baby, pose));
        }
    }

    fn long_jumping_size(&self) -> [f32; 2] {
        let definition = &calcite_data::entity_types()[self.kind];
        if definition.name == frog::FROG {
            return [definition.width, definition.height];
        }
        let adult = crate::physics::Dimensions { width: definition.width, height: definition.height, eye_height: definition.eye_height };
        let size = goat::long_jumping(adult, self.baby);
        [size.width, size.height]
    }

    fn no_collision(&self, [min_x, min_y, min_z, max_x, max_y, max_z]: [f64; 6]) -> bool {
        let area = Aabb { min: [min_x, min_y, min_z], max: [max_x, max_y, max_z] };
        let border = &self.me.world.levels[self.me.level].border;
        let inside = !hits_border(border, self.me.body.position, &area);
        let context = self.collision_context();
        let root = self.vehicle.map_or(self.id, |vehicle| self.store.root_vehicle(vehicle));
        no_collision_for(self.me.world, self.me.level, area, &context) && no_hard_collision(self.store, &area, Some(root)) && inside
    }

    fn solid_render(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).is_solid_render()
    }

    fn path_with_length(&mut self, target: [i32; 3], accuracy: i32, max_length: i32) -> Option<bool> {
        let created = self.navigate(|path, view, cache, walker| path.create_path_with_length(view, Some(cache), walker, target, accuracy, max_length));
        created.map(|path| path.can_reach())
    }

    fn play_jump_sound(&mut self, sound: JumpSound) {
        if calcite_data::entity_types()[self.kind].name == frog::FROG {
            return match sound {
                JumpSound::Takeoff => self.entity_sound("minecraft:entity.frog.long_jump", SOUND_VOLUME, SOUND_PITCH),
                JumpSound::Landing => self.entity_sound("minecraft:entity.frog.step", LANDING_VOLUME, SOUND_PITCH),
            };
        }
        match sound {
            JumpSound::Takeoff if self.screams() => self.entity_sound("minecraft:entity.goat.screaming.long_jump", SOUND_VOLUME, SOUND_PITCH),
            JumpSound::Takeoff => self.entity_sound("minecraft:entity.goat.long_jump", SOUND_VOLUME, SOUND_PITCH),
            JumpSound::Landing => self.entity_sound("minecraft:entity.goat.step", LANDING_VOLUME, SOUND_PITCH),
        }
    }

    fn shuffle_angles(&mut self, angles: &mut [i32]) {
        super::collections_random::collections_shuffle(angles);
    }

    fn prefers_jump_to(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).is_in_tag(FROG_PREFER_JUMP_TO)
    }
}

impl RamView for MobCtx<'_> {
    fn broadcast_event(&mut self, event: u8) {
        self.effects.push(Effect::ToTrackers(play::entity_event(self.id, event)));
    }

    fn play_prepare_ram_sound(&mut self) {
        let base = if self.baby { BABY_PITCH } else { ADULT_PITCH };
        let pitch = (self.random.next_float() - self.random.next_float()) * VOICE_SPREAD + base;
        let sound = if self.screams() { "minecraft:entity.goat.screaming.prepare_ram" } else { "minecraft:entity.goat.prepare_ram" };
        self.entity_sound(sound, SOUND_VOLUME, pitch);
    }
}

impl GoatView for MobCtx<'_> {
    fn screaming(&self) -> bool {
        self.screams()
    }

    fn ram_targets(&mut self) -> Vec<i32> {
        let candidates = self.living_near(0.0);
        candidates.into_iter().filter(|&id| self.goat_ram_targetable(id)).collect()
    }

    fn ram(&mut self, target: i32, speed_factor: f32, force: f64, direction: [f64; 3]) {
        let damage = self.me.living.attributes.value(ATTACK_DAMAGE) as f32;
        let ram = Ram { target, kind: MOB_ATTACK_NO_AGGRO.get(), damage, power: f64::from(speed_factor) * force, direction, shield_check: true, position: self.me.body.position };
        self.strike(Effect::Ram(Box::new(ram)));
    }

    fn snaps_goat_horn(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).is_in_tag(SNAPS_GOAT_HORN)
    }

    fn drop_horn(&mut self) -> bool {
        if self.baby {
            return false;
        }
        let (left, right) = goat::horns(self.data);
        let drop_left = match (left, right) {
            (false, false) => return false,
            (false, true) => false,
            (true, false) => true,
            (true, true) => self.random.next_boolean(),
        };
        self.synched.push((goat::horn_slot(drop_left), EntityValue::Bool(false)));
        let horn = goat::create_horn(self.uuid, self.screams());
        let delta = [between(self.random, HORN_SPREAD), between(self.random, HORN_LIFT), between(self.random, HORN_SPREAD)];
        self.effects.push(Effect::Toss(horn, self.me.body.position, delta));
        true
    }

    fn play_ram_sound(&mut self, sound: RamSound) {
        let name = match (sound, self.screams()) {
            (RamSound::Impact, true) => "minecraft:entity.goat.screaming.ram_impact",
            (RamSound::Impact, false) => "minecraft:entity.goat.ram_impact",
            (RamSound::HornBreak, _) => "minecraft:entity.goat.horn_break",
        };
        self.entity_sound(name, SOUND_VOLUME, SOUND_PITCH);
    }
}

pub fn after_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
}
