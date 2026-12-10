use calcite_ai::{ItemUserView, MobWatcherView, SeenMob, TraderView, WandererView};
use calcite_items::{EquipmentSlot, ItemStack};

use super::view::{MobCtx, entity_glimpse};
use super::visibility::visibility_percent;
use super::state;
use crate::game::entities::data::SILENT;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

impl TraderView for MobCtx<'_> {
    fn trading_player(&self) -> Option<i32> {
        self.trader.as_deref().and_then(|trader| trader.trading_player)
    }

    fn stop_trading(&mut self) {
        if let Some(trader) = self.trader.as_deref_mut() {
            trader.trading_player = None;
        }
    }

    fn hurt_recently(&self) -> bool {
        self.me.living.hurt_time > 0
    }
}

impl WandererView for MobCtx<'_> {
    fn wander_target(&self) -> Option<[i32; 3]> {
        self.trader.as_deref().and_then(|trader| trader.wander_target)
    }

    fn set_wander_target(&mut self, target: Option<[i32; 3]>) {
        if let Some(trader) = self.trader.as_deref_mut() {
            trader.wander_target = target;
        }
    }
}

impl ItemUserView<ItemStack, u32> for MobCtx<'_> {
    fn hold_in_main_hand(&mut self, item: Option<&ItemStack>) {
        self.held = Some(item.cloned());
        self.effects.push(Effect::Wield(EquipmentSlot::MainHand, item.cloned()));
    }

    fn play_sound(&mut self, sound: &u32, volume: f32, pitch: f32) {
        if self.data.boolean(SILENT) {
            return;
        }
        let step = Footstep { sound: (*sound).into(), volume, pitch, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, self.sound_source));
    }
}

impl MobWatcherView for MobCtx<'_> {
    fn mobs_nearby(&self, inflate: [f64; 3]) -> Vec<SeenMob> {
        let area = self.nearby_box(inflate);
        self.store
            .search(&area)
            .into_iter()
            .filter_map(|id| {
                let entity = self.store.get(id)?;
                let mob = state(entity).filter(|mob| mob.kind.is_mob())?;
                let glimpse = entity_glimpse(entity);
                Some(SeenMob { glimpse, seen_by_anyone: glimpse.alive, visibility: visibility_percent(entity, mob, Some(self.kind)) })
            })
            .collect()
    }
}
