use crate::{FloatExpr, IntExpr, IntProvider, LootFloat, ScoreHolder};

use super::conditions::{can_pass, condition, constant_checked};
use super::{Checker, FLOATS, INTS, Scope, target_param};

type Validate<T> = fn(&mut Checker<'_>, &Scope, &T);

pub fn int(checker: &mut Checker<'_>, scope: &Scope, value: &IntProvider) {
    if let IntProvider::Expr(expr) = value {
        int_expr(checker, scope, expr);
    }
}

pub fn float(checker: &mut Checker<'_>, scope: &Scope, value: &LootFloat) {
    if let LootFloat::Expr(expr) = value {
        float_expr(checker, scope, expr);
    }
}

fn pair<A, B>(checker: &mut Checker<'_>, scope: &Scope, (first, left): (&str, &A), (second, right): (&str, &B), validate: (Validate<A>, Validate<B>)) {
    validate.0(checker, &scope.field(first), left);
    validate.1(checker, &scope.field(second), right);
}

fn inputs<T>(checker: &mut Checker<'_>, scope: &Scope, values: &[T], validate: Validate<T>) {
    let inputs = scope.field("inputs");
    for (index, value) in values.iter().enumerate() {
        validate(checker, &inputs.index(index), value);
    }
    checker.at_least(&inputs, values.len(), 1);
}

fn weighted<T>(checker: &mut Checker<'_>, scope: &Scope, values: &[(T, i32)], validate: Validate<T>) {
    for (index, (value, _)) in values.iter().enumerate() {
        validate(checker, &scope.indexed("distribution", index), value);
    }
}

fn branches<T>(checker: &mut Checker<'_>, scope: &Scope, test: &crate::LootCondition, (on_true, on_false): (&T, &T), validate: Validate<T>) {
    condition(checker, &scope.field("condition"), test);
    let constant = constant_checked(checker, scope, test);
    if constant != Some(false) {
        validate(checker, &scope.field("on_true"), on_true);
    }
    if constant != Some(true) {
        validate(checker, &scope.field("on_false"), on_false);
    }
}

fn cases<T>(checker: &mut Checker<'_>, scope: &Scope, cases: &[(crate::LootCondition, T)], default: &T, validate: Validate<T>) {
    for (index, (test, value)) in cases.iter().enumerate() {
        let case = scope.indexed("cases", index);
        if can_pass(checker, &case, "condition", test) {
            validate(checker, &case.field("value"), value);
        }
    }
    validate(checker, &scope.field("default"), default);
}

fn int_expr(checker: &mut Checker<'_>, scope: &Scope, expr: &IntExpr) {
    let ints: (Validate<IntProvider>, Validate<IntProvider>) = (int, int);
    match expr {
        IntExpr::Uniform(min, max) => pair(checker, scope, ("min", min), ("max", max), ints),
        IntExpr::Binomial(n, p) => pair(checker, scope, ("n", n), ("p", p), (int, float)),
        IntExpr::Abs(input) | IntExpr::Negate(input) => int(checker, &scope.field("input"), input),
        IntExpr::FromFloat(input) => float(checker, &scope.field("input"), input),
        IntExpr::Average(values) | IntExpr::Max(values) | IntExpr::Min(values) | IntExpr::Product(values) | IntExpr::Sum(values) => {
            inputs(checker, scope, values, int);
        }
        IntExpr::Difference(left, right)
        | IntExpr::FloorMod(left, right)
        | IntExpr::FloorDiv(left, right)
        | IntExpr::Mod(left, right)
        | IntExpr::Quotient(left, right) => pair(checker, scope, ("left", left), ("right", right), ints),
        IntExpr::Power(base, exponent) => pair(checker, scope, ("base", base), ("exponent", exponent), ints),
        IntExpr::Conditional { condition, on_true, on_false } => branches(checker, scope, condition, (on_true, on_false), int),
        IntExpr::Dispatch { cases: found, default } => cases(checker, scope, found, default, int),
        IntExpr::Weighted(values) => weighted(checker, scope, values, int),
        IntExpr::Reference(id) => {
            let data = checker.data;
            checker.reference(scope, INTS, id, |checker, scope| {
                if let Some((_, found)) = data.ints.iter().find(|(name, _)| **name == **id) {
                    int(checker, scope, found);
                }
            });
        }
        IntExpr::Score { holder, fallback, .. } => {
            if let ScoreHolder::Context(target) = holder {
                checker.uses(&scope.field("target"), &[target_param(*target)]);
            }
            int(checker, &scope.field("fallback"), fallback);
        }
        IntExpr::Storage { fallback, .. } => int(checker, &scope.field("fallback"), fallback),
        IntExpr::EnvironmentAttribute(attribute) => attribute_origin(checker, scope, *attribute),
    }
}

fn float_expr(checker: &mut Checker<'_>, scope: &Scope, expr: &FloatExpr) {
    let floats: (Validate<LootFloat>, Validate<LootFloat>) = (float, float);
    match expr {
        FloatExpr::Uniform(min, max) => pair(checker, scope, ("min", min), ("max", max), floats),
        FloatExpr::Abs(input)
        | FloatExpr::Ceil(input)
        | FloatExpr::Cos(input)
        | FloatExpr::Floor(input)
        | FloatExpr::Negate(input)
        | FloatExpr::Round(input)
        | FloatExpr::Sin(input)
        | FloatExpr::Sqrt(input)
        | FloatExpr::Truncate(input) => float(checker, &scope.field("input"), input),
        FloatExpr::FromInt(input) => int(checker, &scope.field("input"), input),
        FloatExpr::Average(values)
        | FloatExpr::Length(values)
        | FloatExpr::Max(values)
        | FloatExpr::Min(values)
        | FloatExpr::Product(values)
        | FloatExpr::Sum(values) => inputs(checker, scope, values, float),
        FloatExpr::Difference(left, right) | FloatExpr::Mod(left, right) | FloatExpr::Quotient(left, right) => {
            pair(checker, scope, ("left", left), ("right", right), floats);
        }
        FloatExpr::Power(base, exponent) => pair(checker, scope, ("base", base), ("exponent", exponent), floats),
        FloatExpr::Conditional { condition, on_true, on_false } => branches(checker, scope, condition, (on_true, on_false), float),
        FloatExpr::Dispatch { cases: found, default } => cases(checker, scope, found, default, float),
        FloatExpr::Weighted(values) => weighted(checker, scope, values, float),
        FloatExpr::Reference(id) => {
            let data = checker.data;
            checker.reference(scope, FLOATS, id, |checker, scope| {
                if let Some((_, found)) = data.floats.iter().find(|(name, _)| **name == **id) {
                    float(checker, scope, found);
                }
            });
        }
        FloatExpr::Storage { fallback, .. } => float(checker, &scope.field("fallback"), fallback),
        FloatExpr::EnvironmentAttribute(attribute) => attribute_origin(checker, scope, *attribute),
        FloatExpr::EnchantmentLevel(_) => checker.uses(scope, &[super::ENCHANTMENT_LEVEL]),
    }
}

pub fn attribute_origin(checker: &mut Checker<'_>, scope: &Scope, attribute: usize) {
    if calcite_data::environment_attributes()[attribute].positional {
        checker.uses(scope, &[super::ORIGIN]);
    }
}
