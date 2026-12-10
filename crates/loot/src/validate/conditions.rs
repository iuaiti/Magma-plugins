use crate::{LootCondition, RangeTest};

use super::constant::constant;
use super::numbers::{float, int};
use super::{Checker, PREDICATES, Scope};

pub fn condition(checker: &mut Checker<'_>, scope: &Scope, condition: &LootCondition) {
    match condition {
        LootCondition::AllOf(terms) | LootCondition::AnyOf(terms) => {
            let terms_scope = scope.field("terms");
            for (index, term) in terms.iter().enumerate() {
                self::condition(checker, &terms_scope.index(index), term);
            }
        }
        LootCondition::Inverted(term) => self::condition(checker, &scope.field("term"), term),
        LootCondition::Reference(id) => predicate(checker, scope, id),
        LootCondition::IntValue { value, range } => {
            int(checker, &scope.field("value"), value);
            bounds(checker, &scope.field("range"), range, int);
        }
        LootCondition::FloatValue { value, range } => {
            float(checker, &scope.field("value"), value);
            bounds(checker, &scope.field("range"), range, float);
        }
        LootCondition::EntityScores { scores, .. } => {
            for (name, range) in scores {
                bounds(checker, &scope.keyed("scores", name), range, int);
            }
        }
        LootCondition::TimeCheck { range, .. } => bounds(checker, &scope.field("value"), range, int),
        LootCondition::SurvivesExplosion
        | LootCondition::MatchBlock(_)
        | LootCondition::TableBonus { .. }
        | LootCondition::RandomChance(_)
        | LootCondition::Location { .. }
        | LootCondition::EntityPresent
        | LootCondition::EntityUnchecked(_)
        | LootCondition::MatchTool(_)
        | LootCondition::KilledByPlayer
        | LootCondition::Entity { .. }
        | LootCondition::DamageSource(_)
        | LootCondition::RandomChanceWithEnchantedBonus { .. }
        | LootCondition::Weather { .. }
        | LootCondition::EnchantmentActive(_)
        | LootCondition::EnvironmentAttribute { .. } => {}
    }
}

pub fn constant_checked(checker: &mut Checker<'_>, scope: &Scope, condition: &LootCondition) -> Option<bool> {
    let value = constant(checker.data, scope, condition);
    match value {
        Some(false) => checker.warn_each(scope, format!("Condition is always false in context {}", scope.label)),
        Some(true) => checker.warn_each(scope, format!("Condition is always true in context {}", scope.label)),
        None => {}
    }
    value
}

pub fn can_pass(checker: &mut Checker<'_>, scope: &Scope, name: &str, found: &LootCondition) -> bool {
    self::condition(checker, &scope.field(name), found);
    constant_checked(checker, scope, found) != Some(false)
}

pub fn optional_can_pass(checker: &mut Checker<'_>, scope: &Scope, found: Option<&LootCondition>) -> bool {
    found.is_none_or(|found| can_pass(checker, scope, "condition", found))
}

pub fn value(checker: &mut Checker<'_>, scope: &Scope, found: &LootCondition) {
    match found {
        LootCondition::Reference(id) => named(checker, scope, id),
        direct => condition(checker, scope, direct),
    }
}

fn predicate(checker: &mut Checker<'_>, scope: &Scope, id: &str) {
    checker.reference(scope, PREDICATES, id, |checker, scope| named(checker, scope, id));
}

fn named(checker: &mut Checker<'_>, scope: &Scope, id: &str) {
    let data = checker.data;
    if let Some((_, found)) = data.predicates.iter().find(|(name, _)| &**name == id) {
        condition(checker, scope, found);
    }
}

fn bounds<T>(checker: &mut Checker<'_>, scope: &Scope, range: &RangeTest<T>, validate: fn(&mut Checker<'_>, &Scope, &T)) {
    match range {
        RangeTest::Point(value) => validate(checker, scope, value),
        RangeTest::Line { min, max } => {
            if let Some(min) = min {
                validate(checker, &scope.field("min"), min);
            }
            if let Some(max) = max {
                validate(checker, &scope.field("max"), max);
            }
        }
    }
}
