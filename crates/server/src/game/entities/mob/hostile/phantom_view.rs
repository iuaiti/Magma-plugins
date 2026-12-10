use calcite_ai::{PhantomPhase, PhantomView};
use calcite_data::entity_is;
use calcite_world::HeightmapKind;

use super::Hostile;
use super::phantom::Phantom;
use super::super::view::MobCtx;
use super::super::voice::sound_id;
use crate::game::entities::data::SILENT;
use crate::game::entities::flying::alive;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const SWOOP_SOUND: &str = "minecraft:entity.phantom.swoop";
const SWOOP_VOLUME: f32 = 10.0;
const BITE_EVENT: i32 = 1039;
const CAT_CLASS: &str = "Cat";
const CAT_REACH: f64 = 16.0;
const HOSTILE: i32 = super::super::monster::HOSTILE;

impl MobCtx<'_> {
    fn phantom(&self) -> Option<&Phantom> {
        match self.hostile.as_deref() {
            Some(Hostile::Phantom(phantom)) => Some(phantom),
            _ => None,
        }
    }

    fn phantom_mut(&mut self) -> Option<&mut Phantom> {
        match self.hostile.as_deref_mut() {
            Some(Hostile::Phantom(phantom)) => Some(phantom),
            _ => None,
        }
    }
}

impl PhantomView for MobCtx<'_> {
    fn phase(&self) -> PhantomPhase {
        self.phantom().map_or(PhantomPhase::Circle, |phantom| phantom.phase)
    }

    fn set_phase(&mut self, phase: PhantomPhase) {
        if let Some(phantom) = self.phantom_mut() {
            phantom.phase = phase;
        }
    }

    fn anchor(&self) -> Option<[i32; 3]> {
        self.phantom().and_then(|phantom| phantom.anchor)
    }

    fn set_anchor(&mut self, anchor: [i32; 3]) {
        if let Some(phantom) = self.phantom_mut() {
            phantom.anchor = Some(anchor);
        }
    }

    fn move_target(&self) -> [f64; 3] {
        self.phantom().map_or([0.0; 3], |phantom| phantom.move_target)
    }

    fn set_move_target(&mut self, target: [f64; 3]) {
        if let Some(phantom) = self.phantom_mut() {
            phantom.move_target = target;
        }
    }

    fn sea_level(&self) -> i32 {
        self.me.world.levels[self.me.level].sea_level
    }

    fn motion_blocking_height(&self, x: i32, z: i32) -> i32 {
        self.me.world.levels[self.me.level].height(HeightmapKind::MotionBlocking, x, z)
    }

    fn empty_block(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).is_air()
    }

    fn play_swoop_sound(&mut self, pitch: f32) {
        if !self.data.boolean(SILENT) {
            let step = Footstep { sound: sound_id(SWOOP_SOUND).into(), volume: SWOOP_VOLUME, pitch, position: self.me.body.position };
            self.effects.push(Effect::Sound(step, HOSTILE));
        }
    }

    fn bite_event(&mut self) {
        if !self.data.boolean(SILENT) {
            self.effects.push(Effect::LevelEvent(BITE_EVENT, self.me.body.block_position(), 0));
        }
    }

    fn horizontal_collision(&self) -> bool {
        self.me.body.horizontal_collision()
    }

    fn hurt_recently(&self) -> bool {
        self.me.living.hurt_time > 0
    }

    fn scare_cats(&mut self) -> bool {
        let area = self.nearby_box([CAT_REACH; 3]);
        let cats: Vec<i32> = self
            .store
            .search(&area)
            .into_iter()
            .filter(|&id| self.store.get(id).is_some_and(|entity| entity_is(entity.kind, CAT_CLASS) && alive(entity)))
            .collect();
        self.effects.extend(cats.iter().map(|&cat| Effect::Hiss(cat)));
        !cats.is_empty()
    }

    fn set_delta_movement(&mut self, delta: [f64; 3]) {
        self.me.body.delta = delta;
    }
}
