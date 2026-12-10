use crate::{LootCondition, LootData};

use super::{
    BLOCK_ENTITY, BLOCK_STATE, DAMAGE_SOURCE, ENCHANTMENT_ACTIVE, EXPLOSION_RADIUS, LAST_DAMAGE_PLAYER, ORIGIN, Scope, TOOL, target_param,
};

struct Evaluation<'d> {
    data: &'d LootData,
    allowed: &'static [String],
    visiting: Vec<*const LootCondition>,
}

pub fn constant(data: &LootData, scope: &Scope, condition: &LootCondition) -> Option<bool> {
    let mut evaluation = Evaluation { data, allowed: scope.allowed, visiting: Vec::new() };
    let resolved = evaluation.resolve(condition)?;
    evaluation.visiting.push(resolved);
    evaluation.value(resolved)
}

fn and(left: Option<bool>, right: Option<bool>) -> Option<bool> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left && right),
        (Some(false), _) | (_, Some(false)) => Some(false),
        _ => None,
    }
}

fn or(left: Option<bool>, right: Option<bool>) -> Option<bool> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left || right),
        (Some(true), _) | (_, Some(true)) => Some(true),
        _ => None,
    }
}

impl<'d> Evaluation<'d> {
    fn resolve<'c>(&self, condition: &'c LootCondition) -> Option<&'c LootCondition>
    where
        'd: 'c,
    {
        match condition {
            LootCondition::Reference(id) => {
                let (_, found) = self.data.predicates.iter().find(|(name, _)| **name == **id)?;
                self.resolve(found)
            }
            direct => Some(direct),
        }
    }

    fn nested(&mut self, term: &LootCondition) -> Result<Option<bool>, ()> {
        let resolved = self.resolve(term).ok_or(())?;
        let pointer: *const LootCondition = resolved;
        if self.visiting.contains(&pointer) {
            return Err(());
        }
        self.visiting.push(pointer);
        let value = self.value(resolved);
        self.visiting.pop();
        Ok(value)
    }

    fn requires(&self, params: &[&str]) -> Option<bool> {
        match params.iter().all(|param| self.allowed.iter().any(|allowed| allowed == param)) {
            true => None,
            false => Some(false),
        }
    }

    fn value(&mut self, condition: &LootCondition) -> Option<bool> {
        match condition {
            LootCondition::AllOf(terms) => {
                let mut result = Some(true);
                for term in terms {
                    result = and(result, self.nested(term).ok()?);
                }
                result
            }
            LootCondition::AnyOf(terms) => {
                let mut result = Some(false);
                for term in terms {
                    result = or(result, self.nested(term).ok()?);
                }
                result
            }
            LootCondition::Inverted(term) => self.nested(term).ok()?.map(|value| !value),
            LootCondition::SurvivesExplosion => match self.allowed.iter().any(|allowed| allowed == EXPLOSION_RADIUS) {
                true => None,
                false => Some(true),
            },
            LootCondition::MatchBlock(block) if block.nbt.is_some() || !block.components.is_empty() || !block.predicates.is_empty() => {
                self.requires(&[BLOCK_STATE, BLOCK_ENTITY])
            }
            LootCondition::MatchBlock(_) => self.requires(&[BLOCK_STATE]),
            LootCondition::MatchTool(_) => self.requires(&[TOOL]),
            LootCondition::Location { .. } => self.requires(&[ORIGIN]),
            LootCondition::EntityPresent => self.requires(&[super::THIS_ENTITY]),
            LootCondition::Entity { target, .. } | LootCondition::EntityUnchecked(target) | LootCondition::EntityScores { target, .. } => {
                self.requires(&[target_param(*target)])
            }
            LootCondition::KilledByPlayer => self.requires(&[LAST_DAMAGE_PLAYER]),
            LootCondition::DamageSource(_) => self.requires(&[ORIGIN, DAMAGE_SOURCE]),
            LootCondition::EnchantmentActive(_) => self.requires(&[ENCHANTMENT_ACTIVE]),
            LootCondition::EnvironmentAttribute { attribute, .. } if calcite_data::environment_attributes()[*attribute].positional => self.requires(&[ORIGIN]),
            LootCondition::Reference(_) => None,
            LootCondition::EnvironmentAttribute { .. }
            | LootCondition::TableBonus { .. }
            | LootCondition::RandomChance(_)
            | LootCondition::RandomChanceWithEnchantedBonus { .. }
            | LootCondition::Weather { .. }
            | LootCondition::IntValue { .. }
            | LootCondition::FloatValue { .. }
            | LootCondition::TimeCheck { .. } => None,
        }
    }
}
