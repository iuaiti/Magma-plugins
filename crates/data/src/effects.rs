use crate::generated::{MOB_EFFECTS, POTION_NAMES, POTIONS, SUSPICIOUS_EFFECTS};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EffectKind {
    Plain,
    Regeneration,
    Poison,
    Wither,
    Heal,
    Harm,
    Hunger,
    Saturation,
    Absorption,
    BadOmen,
    RaidOmen,
    WindCharged,
    Weaving,
    Oozing,
    Infested,
    Freezing,
}

pub struct EffectModifier {
    pub attribute: usize,
    pub id: &'static str,
    pub amount: f64,
    pub operation: u8,
}

pub struct MobEffectDefinition {
    pub name: &'static str,
    pub kind: EffectKind,
    pub instantaneous: bool,
    pub sound: Option<&'static str>,
    pub particle: i32,
    pub colored: bool,
    pub plain_color: i32,
    pub ambient_color: i32,
    pub modifiers: &'static [EffectModifier],
}

pub struct PotionEffect {
    pub effect: usize,
    pub duration: i32,
    pub amplifier: i32,
    pub ambient: bool,
    pub visible: bool,
    pub show_icon: bool,
}

pub struct SuspiciousEffect {
    pub effect: u32,
    pub duration: i32,
}

pub fn suspicious_effects(item: u32) -> Option<&'static [SuspiciousEffect]> {
    SUSPICIOUS_EFFECTS.binary_search_by_key(&item, |(holder, _)| *holder).ok().map(|index| SUSPICIOUS_EFFECTS[index].1)
}

pub fn potion_effects(potion: u32) -> &'static [PotionEffect] {
    POTIONS[potion as usize]
}

pub fn potion_name(potion: u32) -> &'static str {
    POTION_NAMES[potion as usize]
}

pub fn mob_effects() -> &'static [MobEffectDefinition] {
    &MOB_EFFECTS
}

pub fn mob_effect_id(name: &str) -> Option<usize> {
    crate::memo::remembered(crate::memo::MOB_EFFECT_NAMES, name, |guess| MOB_EFFECTS.get(guess).is_some_and(|effect| effect.name == name), || MOB_EFFECTS.iter().position(|effect| effect.name == name))
}
