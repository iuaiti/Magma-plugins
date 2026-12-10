use calcite_math::JavaFloat;
use crate::outbox::Outbox;
use calcite_data::attribute_ids::{ATTACK_DAMAGE, ATTACK_KNOCKBACK, ATTACK_SPEED, ENTITY_INTERACTION_RANGE, MOVEMENT_SPEED, SWEEPING_DAMAGE_RATIO};
use calcite_items::{EquipmentSlot, ItemStack, Patch, Value};


use super::scores::Scores;
use super::stats::Custom;
use super::{CREATIVE, PlayListener};
use crate::config::Play;
use crate::game::enchanted::WeaponKnockback;
use crate::physics::Aabb;

const TICKS_PER_SECOND: f64 = 20.0;
const MINIMUM_ATTACK_CHARGE: &str = "minecraft:minimum_attack_charge";
const ATTACK_RANGE: &str = "minecraft:attack_range";
const PIERCING_WEAPON: &str = "minecraft:piercing_weapon";
const BASE_SCALE: f32 = 0.2;
const CHARGED_SCALE: f32 = 0.8;
const FULL_STRENGTH: f32 = 0.9;
const STRENGTH_PARTIAL: f32 = 0.5;
const KNOCKBACK_SLOWDOWN: f64 = 0.6;
const STAT_SCALE: f32 = 10.0;
const ATTACK_EXHAUSTION: f32 = 0.1;
const SWORDS: &str = "minecraft:swords";
const ITEMS: &str = "minecraft:item";
const SWEEP_SPEED: f64 = 2.5;

#[derive(Default)]
pub struct Attacking {
    strength_ticker: i32,
    last_main_hand: Option<ItemStack>,
}

impl Attacking {
    pub fn tick(&mut self, main_hand: Option<&ItemStack>) {
        self.strength_ticker += 1;
        let same = |left: Option<&ItemStack>, right: Option<&ItemStack>| match (left, right) {
            (None, None) => true,
            (Some(left), Some(right)) => left.item == right.item,
            (Some(stack), None) | (None, Some(stack)) => stack.is_empty(),
        };
        let matches = match (self.last_main_hand.as_ref(), main_hand) {
            (Some(left), Some(right)) => left == right,
            (left, right) => same(left, right),
        };
        if !matches {
            if !same(self.last_main_hand.as_ref(), main_hand) {
                self.reset();
            }
            self.last_main_hand = main_hand.cloned();
        }
    }

    pub fn reset(&mut self) {
        self.strength_ticker = 0;
    }
}

pub struct AttackRange {
    min_reach: f32,
    max_reach: f32,
    min_creative_reach: f32,
    max_creative_reach: f32,
    pub(in crate::game) hitbox_margin: f32,
    mob_factor: f32,
}

impl AttackRange {
    pub(in crate::game) fn of(weapon: &ItemStack) -> Option<AttackRange> {
        let float = |value: &Value| match value {
            Value::Float(value) => *value,
            _ => 0.0,
        };
        let Some(Value::Record(fields)) = weapon.component(ATTACK_RANGE) else {
            return None;
        };
        let [min, max, min_creative, max_creative, margin, mob_factor] = &fields[..] else {
            return None;
        };
        Some(AttackRange {
            min_reach: float(min),
            max_reach: float(max),
            min_creative_reach: float(min_creative),
            max_creative_reach: float(max_creative),
            hitbox_margin: float(margin),
            mob_factor: float(mob_factor),
        })
    }

    pub(in crate::game) fn of_reach(reach: f32) -> AttackRange {
        AttackRange { min_reach: 0.0, max_reach: reach, min_creative_reach: 0.0, max_creative_reach: reach, hitbox_margin: 0.0, mob_factor: 1.0 }
    }

    pub(in crate::game) fn mob_reach(&self) -> (f32, f32) {
        (self.min_reach * self.mob_factor, self.max_reach * self.mob_factor)
    }
}

impl PlayListener {
    pub fn weapon(&self) -> ItemStack {
        self.inventory
            .item_by_slot(EquipmentSlot::MainHand)
            .cloned()
            .unwrap_or_else(|| ItemStack::new(0, 0, Patch::default()))
    }

    fn attack_strength_delay(&self) -> f32 {
        (1.0 / self.attributes.value(ATTACK_SPEED) * TICKS_PER_SECOND) as f32
    }

    pub fn attack_strength_scale(&self) -> f32 {
        let scale = (self.attacking.strength_ticker as f32 + STRENGTH_PARTIAL) / self.attack_strength_delay();
        scale.java_clamp(0.0, 1.0)
    }

    pub fn full_strength(&self) -> bool {
        self.attack_strength_scale() > FULL_STRENGTH
    }

    pub fn base_damage_scale(&self) -> f32 {
        let scale = self.attack_strength_scale();
        BASE_SCALE + scale * scale * CHARGED_SCALE
    }

    pub fn attack_damage(&self) -> f32 {
        self.attributes.value(ATTACK_DAMAGE) as f32
    }

    pub fn weapon_knockback<'a>(&self, weapon: &'a ItemStack, bonus: f32) -> WeaponKnockback<'a> {
        WeaponKnockback { weapon: Some(weapon), base: self.attributes.value(ATTACK_KNOCKBACK) as f32, bonus }
    }

    pub fn on_attack(&mut self) {
        self.attacking.strength_ticker = 0;
    }

    pub fn reset_attack_strength(&mut self) {
        self.attacking.reset();
    }

    pub fn tick_attacking(&mut self) {
        let main_hand = self.inventory.item_by_slot(EquipmentSlot::MainHand).cloned();
        self.attacking.tick(main_hand.as_ref());
    }

    pub fn cannot_attack_with(&self, weapon: &ItemStack, tolerance: i32) -> bool {
        let required = match weapon.component(MINIMUM_ATTACK_CHARGE) {
            Some(Value::Float(required)) => *required,
            _ => 0.0,
        };
        let optimistic = (self.attacking.strength_ticker + tolerance) as f32 / self.attack_strength_delay();
        required > 0.0 && optimistic < required
    }

    pub fn pierces(weapon: &ItemStack) -> bool {
        weapon.component(PIERCING_WEAPON).is_some()
    }

    pub(in crate::game) fn attack_range(&self, weapon: &ItemStack) -> AttackRange {
        AttackRange::of(weapon).unwrap_or_else(|| AttackRange::of_reach(self.attributes.value(ENTITY_INTERACTION_RANGE) as f32))
    }

    pub fn within_attack_range(&self, weapon: &ItemStack, target: &Aabb, eye: [f64; 3], buffer: f64) -> bool {
        let range = self.attack_range(weapon);
        let (min, max) = self.reach(&range);
        let distance = target.distance_to_sqr(eye).sqrt();
        let margin = f64::from(range.hitbox_margin);
        distance >= f64::from(min) - margin - buffer && distance <= f64::from(max) + margin + buffer
    }

    pub(in crate::game) fn reach(&self, range: &AttackRange) -> (f32, f32) {
        if self.game_mode == CREATIVE { (range.min_creative_reach, range.max_creative_reach) } else { (range.min_reach, range.max_reach) }
    }

    pub fn sprinting(&self) -> bool {
        self.entity_data.sprinting()
    }

    pub fn slow_after_knockback(&mut self, settings: &Play) {
        let delta = &mut self.movement.body.delta;
        delta[0] *= KNOCKBACK_SLOWDOWN;
        delta[2] *= KNOCKBACK_SLOWDOWN;
        self.set_sprinting(false, settings);
    }

    pub fn sweeps(&self) -> bool {
        let [x, _, z] = self.movement.known_movement();
        let limit = f64::from(self.attributes.value(MOVEMENT_SPEED) as f32) * SWEEP_SPEED;
        let sword = self.inventory.item_by_slot(EquipmentSlot::MainHand).is_some_and(|stack| calcite_data::tags().get(ITEMS, SWORDS).is_some_and(|members| members.contains(&stack.item)));
        self.movement.body.on_ground && x * x + z * z < limit * limit && sword
    }

    pub fn sweeping_damage_ratio(&self) -> f32 {
        self.attributes.value(SWEEPING_DAMAGE_RATIO) as f32
    }

    pub fn hurt_enemy(&mut self, weapon: &ItemStack, commands: &Outbox, scores: &mut Scores) -> Option<i32> {
        let wear = weapon.weapon_wear()?;
        self.award_item_used(weapon.item, commands, scores);
        Some(wear)
    }

    pub fn finish_hit(&mut self, dealt: Option<f32>, commands: &Outbox, scores: &mut Scores) {
        if let Some(dealt) = dealt {
            self.award_stat(Custom::DamageDealt, calcite_java::round_float(dealt * STAT_SCALE), commands, scores);
        }
        self.food.cause_exhaustion(ATTACK_EXHAUSTION, self.abilities.invulnerable());
    }
}
