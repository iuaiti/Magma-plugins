use calcite_ai::{MobView, VexView};
use calcite_data::entity_data_ids::VEX_DATA_FLAGS_ID;
use calcite_protocol::play::EntityValue;

use super::super::state;
use super::super::view::MobCtx;
use super::super::voice::sound_id;
use super::Hostile;
use super::vex::Vex;
use crate::game::entities::data::SILENT;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::physics::{Aabb, Dimensions};

const CHARGE_SOUND: &str = "minecraft:entity.vex.charge";
const CHARGING: u8 = 1;
const HOSTILE: i32 = super::super::monster::HOSTILE;

impl MobCtx<'_> {
    fn vex(&self) -> Option<&Vex> {
        match self.hostile.as_deref() {
            Some(Hostile::Vex(vex)) => Some(vex),
            _ => None,
        }
    }

    fn glimpse_area(&self, id: i32) -> Option<Aabb> {
        let glimpse = self.glimpse(id)?;
        let [width, height] = glimpse.size;
        Some(Dimensions { width, height, eye_height: 0.0 }.area(glimpse.position))
    }

    fn vex_flags(&self) -> u8 {
        let pending = self.synched.iter().rev().find(|(slot, _)| *slot == VEX_DATA_FLAGS_ID);
        match pending {
            Some((_, EntityValue::Byte(flags))) => *flags,
            _ => self.data.byte(VEX_DATA_FLAGS_ID),
        }
    }

    fn own_area(&self) -> Aabb {
        self.me.size.area(self.me.body.position)
    }
}

impl VexView for MobCtx<'_> {
    fn charging(&self) -> bool {
        self.vex_flags() & CHARGING != 0
    }

    fn set_charging(&mut self, charging: bool) {
        let flags = self.vex_flags();
        let flags = if charging { flags | CHARGING } else { flags & !CHARGING };
        self.synched.push((VEX_DATA_FLAGS_ID, EntityValue::Byte(flags)));
    }

    fn play_charge_sound(&mut self) {
        if !self.data.boolean(SILENT) {
            let step = Footstep { sound: sound_id(CHARGE_SOUND).into(), volume: 1.0, pitch: 1.0, position: self.me.body.position };
            self.effects.push(Effect::Sound(step, HOSTILE));
        }
    }

    fn bound_origin(&self) -> Option<[i32; 3]> {
        self.vex().and_then(|vex| vex.bound)
    }

    fn empty_block(&self, block: [i32; 3]) -> bool {
        self.me.world.block_state(self.me.level, block).is_air()
    }

    fn touches(&self, target: i32) -> bool {
        self.glimpse_area(target).is_some_and(|area| self.own_area().intersects(&area))
    }

    fn owner_target(&self) -> Option<i32> {
        let owner = self.vex()?.owner?;
        let id = self.store.entity_with_uuid(owner)?;
        state(self.store.get(id)?)?.target
    }

    fn bounding_size(&self) -> f64 {
        self.own_area().size()
    }

    fn set_delta_movement(&mut self, delta: [f64; 3]) {
        self.me.body.delta = delta;
    }
}
