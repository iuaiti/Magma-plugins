use calcite_ai::{Combatant, ShulkerView};
use calcite_data::attribute_ids::ARMOR;
use calcite_data::{GameEvent, entity_is};
use calcite_physics::CollisionContext;
use calcite_random::RandomSource;

use super::super::hostility::mob_combatant;
use super::super::monster::HOSTILE;
use super::super::view::MobCtx;
use super::super::voice::sound_id;
use super::shulker::{attach_face, peek_value};
use super::shulker_life::{Footing, ShulkerAct, bounding_box, shulker_of, size};
use super::view::GolemCtx;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::physics::Aabb;
use crate::world::game_events::{Context, Source};

const COVERED: &str = "minecraft:covered";
const COVERED_ARMOR: f64 = 20.0;
const ADD_VALUE: u8 = 0;
const OPEN_SOUND: &str = "minecraft:entity.shulker.open";
const CLOSE_SOUND: &str = "minecraft:entity.shulker.close";
const SHOOT_SOUND: &str = "minecraft:entity.shulker.shoot";
const OPEN_EVENT: &str = "minecraft:container_open";
const CLOSE_EVENT: &str = "minecraft:container_close";
const SHOOT_VOLUME: f32 = 2.0;
const SHOOT_PITCH_SPREAD: f32 = 0.2;
const ENEMY: &str = "Enemy";

pub struct ShulkerCtx {
    pub on_team: bool,
    pub context: CollisionContext,
    pub area: Aabb,
    pub size: f32,
}

pub fn shulker_ctx(entity: &Entity) -> Option<ShulkerCtx> {
    let shulker = shulker_of(entity)?;
    Some(ShulkerCtx { on_team: shulker.on_team, context: entity.collision_context(), area: bounding_box(entity)?, size: size(entity) })
}

pub fn look_up(data: &SynchedData) -> u8 {
    attach_face(data).opposite() as u8
}

impl MobCtx<'_> {
    fn shulker(&self) -> Option<&ShulkerCtx> {
        match self.golem.as_ref()? {
            GolemCtx::Shulker(shulker) => Some(shulker),
            _ => None,
        }
    }

    fn shulker_sound(&mut self, sound: &str, volume: f32, pitch: f32) {
        if self.data.boolean(SILENT) {
            return;
        }
        let step = Footstep { sound: sound_id(sound).into(), volume, pitch, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, HOSTILE));
    }

    fn shulker_event(&mut self, event: &str) {
        let source = Source { uuid: self.uuid, spectator: false, stepping_carefully: false, dampens_vibrations: false, projectile_owner: None, player: None, last_damager: None, stale: false };
        self.effects.push(Effect::GameEvent(GameEvent::named(event), self.me.body.position, Context::of(Some(source), None)));
    }
}

impl ShulkerView for MobCtx<'_> {
    fn set_raw_peek(&mut self, amount: i32) {
        let attributes = &mut self.me.living.attributes;
        attributes.remove_modifier(ARMOR, COVERED);
        if amount == 0 {
            attributes.add_permanent_modifier(ARMOR, COVERED, COVERED_ARMOR, ADD_VALUE);
            self.shulker_sound(CLOSE_SOUND, 1.0, 1.0);
            self.shulker_event(CLOSE_EVENT);
        } else {
            self.shulker_sound(OPEN_SOUND, 1.0, 1.0);
            self.shulker_event(OPEN_EVENT);
        }
        self.synched.push(peek_value(amount));
    }

    fn can_stay(&self) -> bool {
        let Some(shulker) = self.shulker() else {
            return false;
        };
        let footing = Footing {
            world: self.me.world,
            level: self.me.level,
            store: self.store,
            id: self.id,
            root: self.vehicle.map_or(self.id, |vehicle| self.store.root_vehicle(vehicle)),
            position: self.me.body.position,
            context: shulker.context.clone(),
            size: shulker.size,
        };
        footing.can_stay_at(self.me.body.block_position(), attach_face(self.data))
    }

    fn shoot_bullet(&mut self, target: i32) {
        if let Some(from) = self.shulker().map(|shulker| shulker.area.center()) {
            self.effects.push(Effect::Shulker(Box::new(ShulkerAct::Shoot { target, from })));
        }
        let pitch = (self.random.next_float() - self.random.next_float()) * SHOOT_PITCH_SPREAD + 1.0;
        self.shulker_sound(SHOOT_SOUND, SHOOT_VOLUME, pitch);
    }

    fn on_team(&self) -> bool {
        self.shulker().is_some_and(|shulker| shulker.on_team)
    }

    fn attach_axis(&self) -> usize {
        attach_face(self.data).axis()
    }

    fn own_box(&self) -> [[f64; 3]; 2] {
        self.shulker().map_or([[0.0; 3]; 2], |shulker| [shulker.area.min, shulker.area.max])
    }

    fn enemies_in(&self, [low, high]: [[f64; 3]; 2]) -> Vec<Combatant> {
        let area = Aabb::new(low, high);
        self.store
            .search(&area)
            .into_iter()
            .filter(|&id| id != self.id)
            .filter_map(|id| self.store.get(id))
            .filter(|entity| entity_is(entity.kind, ENEMY))
            .filter_map(|entity| mob_combatant(entity, Some(self.kind)))
            .collect()
    }
}
