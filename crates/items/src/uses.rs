use calcite_math::JavaFloat;
use crate::components::id_of;
use crate::stack::ItemStack;
use crate::value::Value;

const CONSUMABLE: &str = "minecraft:consumable";
const DEATH_PROTECTION: &str = "minecraft:death_protection";
const FOOD: &str = "minecraft:food";
const USE_EFFECTS: &str = "minecraft:use_effects";
const INTERACT_VIBRATIONS_FIELD: usize = 1;
const USE_COOLDOWN: &str = "minecraft:use_cooldown";
const USE_REMAINDER: &str = "minecraft:use_remainder";
const BLOCKS_ATTACKS: &str = "minecraft:blocks_attacks";
const DAMAGE_TYPE: &str = "minecraft:damage_type";
const KINETIC_WEAPON: &str = "minecraft:kinetic_weapon";
const BLOCK_TRANSFORMER: &str = "minecraft:block_transformer";
const POTION_CONTENTS: &str = "minecraft:potion_contents";
const POTION_DURATION_SCALE: &str = "minecraft:potion_duration_scale";
const SUSPICIOUS_STEW_EFFECTS: &str = "minecraft:suspicious_stew_effects";
const OMINOUS_BOTTLE_AMPLIFIER: &str = "minecraft:ominous_bottle_amplifier";
const POTION_FIELD: usize = 0;
const CUSTOM_COLOR_FIELD: usize = 1;
const CUSTOM_EFFECTS_FIELD: usize = 2;
const CUSTOM_NAME_FIELD: usize = 3;
const TICKS_PER_SECOND: f32 = 20.0;
const EFFECTS_START_FRACTION: f32 = 0.21875;
const EFFECTS_INTERVAL: i32 = 4;
const APPLY_EFFECTS: u16 = 0;
const REMOVE_EFFECTS: u16 = 1;
const CLEAR_ALL_EFFECTS: u16 = 2;
const TELEPORT_RANDOMLY: u16 = 3;
const PLAY_SOUND: u16 = 4;
pub const DRINK_ANIMATION: u16 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConsumeListener {
    Food,
    Potion,
    Stew,
    OminousBottle,
}

const CONSUME_LISTENERS: [(&str, ConsumeListener); 4] = [
    (FOOD, ConsumeListener::Food),
    (POTION_CONTENTS, ConsumeListener::Potion),
    (SUSPICIOUS_STEW_EFFECTS, ConsumeListener::Stew),
    (OMINOUS_BOTTLE_AMPLIFIER, ConsumeListener::OminousBottle),
];

#[derive(Clone, Copy)]
pub enum SoundRef<'a> {
    Registered(u32),
    Direct(&'a str, Option<f32>),
}

pub struct Consumable<'a> {
    pub consume_seconds: f32,
    pub animation: u16,
    pub sound: Option<SoundRef<'a>>,
    pub has_consume_particles: bool,
    pub effects: &'a [Value],
}

pub enum EffectSet<'a> {
    Tag(&'a str),
    Direct(Vec<u32>),
}

pub enum ConsumeEffect<'a> {
    ApplyEffects { effects: &'a [Value], probability: f32 },
    RemoveEffects(EffectSet<'a>),
    ClearAllEffects,
    TeleportRandomly { diameter: f32, directional: bool },
    PlaySound(SoundRef<'a>),
}

pub struct BlocksAttacks<'a> {
    pub block_delay_seconds: f32,
    pub disable_cooldown_scale: f32,
    reductions: &'a [Value],
    item_damage: &'a Value,
    bypassed_by: &'a Value,
    pub block_sound: Option<SoundRef<'a>>,
    pub disabled_sound: Option<SoundRef<'a>>,
}

impl BlocksAttacks<'_> {
    pub fn block_delay_ticks(&self) -> i32 {
        calcite_java::round_float(self.block_delay_seconds * TICKS_PER_SECOND)
    }

    pub fn disable_ticks(&self, base_seconds: f32) -> i32 {
        let seconds = base_seconds * self.disable_cooldown_scale;
        if seconds > 0.0 { calcite_java::round_float(seconds * TICKS_PER_SECOND) } else { 0 }
    }

    pub fn bypassed_by(&self, damage_type: u32) -> bool {
        damage_types_contain(self.bypassed_by, damage_type).unwrap_or(false)
    }

    pub fn blocked_damage(&self, damage_type: u32, dealt: f32, angle: f64) -> Option<f32> {
        let blocked: f32 = self.reductions.iter().map(|reduction| reduce(reduction, damage_type, dealt, angle)).sum();
        (blocked > 0.0).then(|| blocked.min(dealt))
    }

    pub fn item_damage(&self, dealt: f32) -> i32 {
        let (threshold, base, factor) = (float(self.item_damage.field(0)), float(self.item_damage.field(1)), float(self.item_damage.field(2)));
        if dealt < threshold { 0 } else { (base + factor * dealt).floor() as i32 }
    }
}

fn reduce(reduction: &Value, damage_type: u32, dealt: f32, angle: f64) -> f32 {
    let limit = calcite_java::mth::DEG_TO_RAD * float(reduction.field(0));
    if angle > f64::from(limit) || damage_types_contain(reduction.field(1), damage_type) == Some(false) {
        return 0.0;
    }
    (float(reduction.field(2)) + float(reduction.field(3)) * dealt).java_clamp(0.0, dealt)
}

pub fn optional_sound(field: &Value) -> Option<SoundRef<'_>> {
    (!field.is_absent()).then(|| sound_ref(field))
}

fn damage_types_contain(set: &Value, damage_type: u32) -> Option<bool> {
    match set {
        Value::Named(tag) => Some(crate::registries::tag_entries(DAMAGE_TYPE, tag).is_some_and(|entries| entries.contains(&damage_type))),
        Value::List(entries) => Some(entries.contains(&Value::Reference(damage_type))),
        _ => None,
    }
}

pub struct Food {
    pub nutrition: i32,
    pub saturation: f32,
    pub can_always_eat: bool,
}

pub struct PotionContents<'a> {
    pub potion: Option<u32>,
    pub custom_color: Option<i32>,
    pub custom_effects: &'a [Value],
    pub custom_name: Option<&'a str>,
}

impl<'a> PotionContents<'a> {
    pub fn of(value: &'a Value) -> PotionContents<'a> {
        PotionContents {
            potion: match value.field(POTION_FIELD) {
                Value::Reference(potion) => Some(*potion),
                _ => None,
            },
            custom_color: match value.field(CUSTOM_COLOR_FIELD) {
                Value::Int(color) => Some(*color),
                _ => None,
            },
            custom_effects: match value.field(CUSTOM_EFFECTS_FIELD) {
                Value::List(effects) => effects,
                _ => &[],
            },
            custom_name: match value.field(CUSTOM_NAME_FIELD) {
                Value::String(name) => Some(name),
                _ => None,
            },
        }
    }
}

pub struct StewEffect {
    pub effect: u32,
    pub duration: i32,
}

pub struct UseCooldown<'a> {
    pub seconds: f32,
    pub group: Option<&'a str>,
}

pub fn sound_ref(value: &Value) -> SoundRef<'_> {
    match value {
        Value::Reference(id) => SoundRef::Registered(*id),
        Value::Inline(sound) => match (sound.field(0), sound.field(1)) {
            (Value::String(name), Value::Float(range)) => SoundRef::Direct(name, Some(*range)),
            (Value::String(name), _) => SoundRef::Direct(name, None),
            _ => unreachable!("an inline sound has an id"),
        },
        _ => unreachable!("a sound is a holder"),
    }
}

pub(crate) fn float(value: &Value) -> f32 {
    match value {
        Value::Float(value) => *value,
        _ => unreachable!("a float field holds a float"),
    }
}

pub(crate) fn int(value: &Value) -> i32 {
    match value {
        Value::Int(value) => *value,
        _ => unreachable!("an int field holds an int"),
    }
}

fn boolean(value: &Value) -> bool {
    match value {
        Value::Bool(value) => *value,
        _ => unreachable!("a boolean field holds a boolean"),
    }
}

impl Consumable<'_> {
    pub fn consume_ticks(&self) -> i32 {
        (self.consume_seconds * TICKS_PER_SECOND) as i32
    }

    pub fn should_emit_particles_and_sounds(&self, remaining: i32) -> bool {
        let used_for = self.consume_ticks() - remaining;
        let wait = (self.consume_ticks() as f32 * EFFECTS_START_FRACTION) as i32;
        used_for > wait && remaining % EFFECTS_INTERVAL == 0
    }

    pub fn drinks(&self) -> bool {
        self.animation == DRINK_ANIMATION
    }

    pub fn consume_effects(&self) -> impl Iterator<Item = ConsumeEffect<'_>> {
        self.effects.iter().map(consume_effect)
    }
}

fn consume_effect(effect: &Value) -> ConsumeEffect<'_> {
    let Value::Choice(kind, body) = effect else {
        unreachable!("a consume effect is a dispatch");
    };
    match *kind {
        APPLY_EFFECTS => ConsumeEffect::ApplyEffects {
            effects: match body.field(0) {
                Value::List(effects) => effects,
                _ => unreachable!("effects are a list"),
            },
            probability: float(body.field(1)),
        },
        REMOVE_EFFECTS => ConsumeEffect::RemoveEffects(match body.field(0) {
            Value::Named(tag) => EffectSet::Tag(tag),
            Value::List(entries) => EffectSet::Direct(
                entries
                    .iter()
                    .map(|entry| match entry {
                        Value::Reference(id) => *id,
                        _ => unreachable!("a holder set lists references"),
                    })
                    .collect(),
            ),
            _ => unreachable!("a holder set is a tag or a list"),
        }),
        CLEAR_ALL_EFFECTS => ConsumeEffect::ClearAllEffects,
        TELEPORT_RANDOMLY => ConsumeEffect::TeleportRandomly {
            diameter: float(body.field(0)),
            directional: boolean(body.field(1)),
        },
        PLAY_SOUND => ConsumeEffect::PlaySound(sound_ref(body.field(0))),
        _ => unreachable!("vanilla has five consume effect types"),
    }
}

impl ItemStack {
    pub fn is_same_item(&self, other: &ItemStack) -> bool {
        self.item == other.item
    }

    pub fn consume(&mut self, amount: i32, infinite: bool) {
        if !infinite {
            self.count -= amount;
        }
    }

    pub fn consumable(&self) -> Option<Consumable<'_>> {
        let value = self.component(CONSUMABLE)?;
        Some(Consumable {
            consume_seconds: float(value.field(0)),
            animation: match value.field(1) {
                Value::Enum(animation) => *animation,
                _ => unreachable!("an animation is an enum"),
            },
            sound: optional_sound(value.field(2)),
            has_consume_particles: boolean(value.field(3)),
            effects: match value.field(4) {
                Value::List(effects) => effects,
                _ => unreachable!("consume effects are a list"),
            },
        })
    }

    pub fn death_effects(&self) -> Option<impl Iterator<Item = ConsumeEffect<'_>>> {
        match self.component(DEATH_PROTECTION)?.field(0) {
            Value::List(effects) => Some(effects.iter().map(consume_effect)),
            _ => unreachable!("death effects are a list"),
        }
    }

    pub fn interact_vibrations(&self) -> bool {
        !self.is_empty() && self.component(USE_EFFECTS).is_some_and(|value| boolean(value.field(INTERACT_VIBRATIONS_FIELD)))
    }

    pub fn food(&self) -> Option<Food> {
        let value = self.component(FOOD)?;
        Some(Food {
            nutrition: int(value.field(0)),
            saturation: float(value.field(1)),
            can_always_eat: boolean(value.field(2)),
        })
    }

    pub fn use_cooldown(&self) -> Option<UseCooldown<'_>> {
        let value = self.component(USE_COOLDOWN)?;
        Some(UseCooldown {
            seconds: float(value.field(0)),
            group: match value.field(1) {
                Value::String(group) => Some(group),
                _ => None,
            },
        })
    }

    pub fn use_remainder(&self) -> Option<ItemStack> {
        self.component(USE_REMAINDER).map(ItemStack::from_template)
    }

    pub fn potion_contents(&self) -> Option<PotionContents<'_>> {
        self.component(POTION_CONTENTS).map(PotionContents::of)
    }

    pub fn potion_duration_scale(&self) -> f32 {
        self.component(POTION_DURATION_SCALE).map_or(1.0, float)
    }

    pub fn suspicious_stew_effects(&self) -> Option<Vec<StewEffect>> {
        let Value::List(entries) = self.component(SUSPICIOUS_STEW_EFFECTS)? else {
            unreachable!("stew effects are a list");
        };
        Some(
            entries
                .iter()
                .map(|entry| StewEffect {
                    effect: match entry.field(0) {
                        Value::Reference(effect) => *effect,
                        _ => unreachable!("a stew effect names its effect"),
                    },
                    duration: int(entry.field(1)),
                })
                .collect(),
        )
    }

    pub fn ominous_bottle_amplifier(&self) -> Option<i32> {
        self.component(OMINOUS_BOTTLE_AMPLIFIER).map(int)
    }

    pub fn consume_listeners(&self) -> Vec<ConsumeListener> {
        let ids = CONSUME_LISTENERS.map(|(name, listener)| (id_of(name).expect("vanilla has the consume listener components"), listener));
        let mut listeners: Vec<ConsumeListener> = self
            .patch
            .0
            .iter()
            .filter(|(_, value)| value.is_some())
            .filter_map(|(id, _)| ids.iter().find(|(listener_id, _)| listener_id == id).map(|(_, listener)| *listener))
            .collect();
        for (id, listener) in ids {
            if !listeners.contains(&listener) && self.component_by_id(id).is_some() {
                listeners.push(listener);
            }
        }
        listeners
    }

    pub fn block_transformer(&self) -> Option<u32> {
        match self.component(BLOCK_TRANSFORMER)? {
            Value::Reference(transformer) => Some(*transformer),
            _ => None,
        }
    }

    pub fn blocks_attacks(&self) -> bool {
        self.component(BLOCKS_ATTACKS).is_some()
    }

    pub fn attack_blocking(&self) -> Option<BlocksAttacks<'_>> {
        let value = self.component(BLOCKS_ATTACKS)?;
        Some(BlocksAttacks {
            block_delay_seconds: float(value.field(0)),
            disable_cooldown_scale: float(value.field(1)),
            reductions: match value.field(2) {
                Value::List(reductions) => reductions,
                _ => &[],
            },
            item_damage: value.field(3),
            bypassed_by: value.field(4),
            block_sound: optional_sound(value.field(5)),
            disabled_sound: optional_sound(value.field(6)),
        })
    }

    pub fn is_kinetic_weapon(&self) -> bool {
        self.component(KINETIC_WEAPON).is_some()
    }
}

impl UseCooldown<'_> {
    pub fn ticks(&self) -> i32 {
        (self.seconds * TICKS_PER_SECOND) as i32
    }
}
