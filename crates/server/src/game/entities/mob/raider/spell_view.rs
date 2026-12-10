use calcite_ai::{Glimpse, Spell, SpellcasterView, Targeting};
use calcite_data::effect_ids::{BLINDNESS, INVISIBILITY};
use calcite_data::entity_data_ids::SPELLCASTER_ILLAGER_DATA_SPELL_CASTING_ID;
use calcite_data::game_rule_ids::MOB_GRIEFING;
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::view::{MobCtx, entity_glimpse};
use super::super::visibility::visibility_percent;
use super::super::voice::sound_id;
use super::super::{health, state};
use super::fang_spell::fang_volley;
use super::spellcaster::{Spellcaster, cast_sound, prepare_sound};
use super::RaiderClass;
use crate::game::entities::data::SILENT;
use crate::game::entities::tick::Effect;
use crate::game::play::EffectInstance;
use crate::game::play::body::Footstep;
use crate::physics::Aabb;

const HOSTILE: i32 = super::super::monster::HOSTILE;
const VEX: &str = "minecraft:vex";
const SHEEP: &str = "minecraft:sheep";
const BLUE: usize = 11;
const VEX_COUNT_RANGE: f64 = 16.0;
const WOLOLO_HORIZONTAL: f64 = 16.0;
const WOLOLO_VERTICAL: f64 = 4.0;
const WOLOLO_TARGETING: Targeting = Targeting::non_combat().range(WOLOLO_HORIZONTAL);
const MIN_VISIBLE_DISTANCE: f64 = 2.0;
const VEXES: usize = 3;
const VEX_SPREAD: i32 = 5;
const VEX_OFFSET: i32 = -2;
const VEX_LIFE_BASE: i32 = 30;
const VEX_LIFE_SPREAD: i32 = 90;
const TICKS_PER_SECOND: i32 = 20;
const MIRROR_TICKS: i32 = 1200;
const BLINDNESS_TICKS: i32 = 400;
const NORMAL: f32 = 2.0;

pub struct VexSummons {
    pub origin: [i32; 3],
    pub offsets: [[i32; 2]; VEXES],
    pub lives: [i32; VEXES],
}

impl MobCtx<'_> {
    fn spellcaster(&self) -> Option<&Spellcaster> {
        match &self.raider.as_deref()?.class {
            RaiderClass::Evoker(caster) | RaiderClass::Illusioner(caster) => Some(caster),
            _ => None,
        }
    }

    fn spellcaster_mut(&mut self) -> Option<&mut Spellcaster> {
        match &mut self.raider.as_deref_mut()?.class {
            RaiderClass::Evoker(caster) | RaiderClass::Illusioner(caster) => Some(caster),
            _ => None,
        }
    }

    fn is_evoker(&self) -> bool {
        self.raider.as_deref().is_some_and(|raider| matches!(raider.class, RaiderClass::Evoker(_)))
    }

    fn play_own_sound(&mut self, name: &str) {
        if !self.data.boolean(SILENT) {
            let step = Footstep { sound: sound_id(name).into(), volume: 1.0, pitch: 1.0, position: self.me.body.position };
            self.effects.push(Effect::Sound(step, HOSTILE));
        }
    }

    fn nearby_of_kind(&self, name: &str, area: Aabb, within: f64) -> Vec<i32> {
        let [x, y, z] = self.me.body.position;
        self.store
            .search(&area)
            .into_iter()
            .filter(|&id| id != self.id)
            .filter_map(|id| self.store.get(id))
            .filter(|other| other.definition().name == name && health(&other.data) > 0.0)
            .filter(|other| {
                let [ox, oy, oz] = other.body.position;
                (ox - x).powi(2) + (oy - y).powi(2) + (oz - z).powi(2) <= within * within
            })
            .map(|other| other.id)
            .collect()
    }

    pub(in crate::game::entities::mob) fn spellcaster_ai_step(&mut self) {
        if let Some(caster) = self.spellcaster_mut()
            && caster.ticks > 0
        {
            caster.ticks -= 1;
        }
    }

    fn summon_vexes(&mut self) {
        let mut offsets = [[0; 2]; VEXES];
        let mut lives = [0; VEXES];
        for vex in 0..VEXES {
            let dx = VEX_OFFSET + self.random.next_int_bounded(VEX_SPREAD);
            let dz = VEX_OFFSET + self.random.next_int_bounded(VEX_SPREAD);
            offsets[vex] = [dx, dz];
            lives[vex] = TICKS_PER_SECOND * (VEX_LIFE_BASE + self.random.next_int_bounded(VEX_LIFE_SPREAD));
        }
        let origin = self.me.body.block_position();
        self.effects.push(Effect::SummonVexes(Box::new(VexSummons { origin, offsets, lives })));
    }

    fn cast_fangs(&mut self) {
        let Some(target) = self.target.and_then(|id| calcite_ai::MobView::glimpse(self, id)) else {
            return;
        };
        let volley = fang_volley(self.me.world, self.me.level, self.me.body.position, target.position);
        self.effects.push(Effect::Fangs(Box::new(volley)));
    }
}

impl SpellcasterView for MobCtx<'_> {
    fn spell_ticks(&self) -> i32 {
        self.spellcaster().map_or(0, |caster| caster.ticks)
    }

    fn set_spell_ticks(&mut self, ticks: i32) {
        if let Some(caster) = self.spellcaster_mut() {
            caster.ticks = ticks;
        }
    }

    fn set_spell(&mut self, spell: Spell) {
        if let Some(caster) = self.spellcaster_mut() {
            caster.spell = spell;
        }
        self.synched.push((SPELLCASTER_ILLAGER_DATA_SPELL_CASTING_ID, EntityValue::Byte(spell.id() as u8)));
    }

    fn play_prepare_sound(&mut self, spell: Spell) {
        if let Some(sound) = prepare_sound(spell) {
            self.play_own_sound(sound);
        }
    }

    fn play_cast_sound(&mut self) {
        let sound = cast_sound(self.is_evoker());
        self.play_own_sound(sound);
    }

    fn perform_spell(&mut self, spell: Spell) {
        match spell {
            Spell::SummonVex => self.summon_vexes(),
            Spell::Fangs => self.cast_fangs(),
            Spell::Wololo => {
                if let Some(sheep) = self.spellcaster().and_then(|caster| caster.wololo) {
                    self.effects.push(Effect::Wololo(sheep));
                }
            }
            Spell::Disappear => self.effects.push(Effect::Afflict(self.id, Box::new(EffectInstance::new(INVISIBILITY, MIRROR_TICKS, 0, false, true)))),
            Spell::Blindness => {
                if let Some(target) = self.target {
                    self.effects.push(Effect::Afflict(target, Box::new(EffectInstance::new(BLINDNESS, BLINDNESS_TICKS, 0, false, true))));
                }
            }
            Spell::None => {}
        }
    }

    fn vexes_nearby(&self) -> usize {
        let area = self.nearby_box([VEX_COUNT_RANGE; 3]);
        self.nearby_of_kind(VEX, area, VEX_COUNT_RANGE.max(MIN_VISIBLE_DISTANCE)).len()
    }

    fn blue_sheep_nearby(&mut self) -> Vec<i32> {
        let area = self.nearby_box([WOLOLO_HORIZONTAL, WOLOLO_VERTICAL, WOLOLO_HORIZONTAL]);
        let viewer = self.kind;
        let blue: Vec<(Glimpse, f64)> = self
            .store
            .search(&area)
            .into_iter()
            .filter_map(|id| self.store.get(id))
            .filter(|sheep| sheep.definition().name == SHEEP && health(&sheep.data) > 0.0 && super::super::sheep::color(&sheep.data) == BLUE)
            .map(|sheep| (entity_glimpse(sheep), state(sheep).map_or(1.0, |mob| visibility_percent(sheep, mob, Some(viewer)))))
            .collect();
        blue.into_iter().filter(|(sheep, visibility)| WOLOLO_TARGETING.test(self, sheep, true, *visibility)).map(|(sheep, _)| sheep.id).collect()
    }

    fn wololo_target(&self) -> Option<i32> {
        self.spellcaster().and_then(|caster| caster.wololo)
    }

    fn set_wololo_target(&mut self, sheep: Option<i32>) {
        if let Some(caster) = self.spellcaster_mut() {
            caster.wololo = sheep;
        }
    }

    fn mob_griefing(&self) -> bool {
        self.me.world.rules.boolean(MOB_GRIEFING)
    }

    fn invisible_by_effect(&self) -> bool {
        self.me.living.effects.get(INVISIBILITY).is_some()
    }

    fn harder_than_normal(&self) -> bool {
        let block = self.me.body.block_position();
        self.me.world.effective_difficulty(self.me.level, block) > NORMAL
    }
}
