use calcite_loot::validate::{Problem, report, tree_report};

use super::arguments::{SlotArgument, Value};
use super::message::{CommandError, failure};
use super::Chain;
use crate::log;

const UNREGISTERED: &str = "[unregistered]";

fn checked(value: &Value) -> Option<(Option<&str>, Vec<Problem>)> {
    match value {
        Value::Loot(found) => Some((found.name(), found.problems())),
        Value::SlotSource(found) => {
            let name = match found {
                SlotArgument::Named(id, _) => Some(id.as_str()),
                SlotArgument::Range(_) | SlotArgument::Inline(_) => None,
            };
            Some((name, found.problems()))
        }
        _ => None,
    }
}

pub fn validate_now(value: &Value) -> Result<(), CommandError> {
    let Some((name, problems)) = checked(value) else {
        return Ok(());
    };
    let errors: Vec<Problem> = problems.into_iter().filter(|problem| problem.error).collect();
    if errors.is_empty() {
        return Ok(());
    }
    log::warn(&format!("Failed to validate {}: {}", name.unwrap_or(UNREGISTERED), tree_report(&errors)));
    Err(failure("argument.resource.validation_failed", Vec::new()))
}

pub fn validate_deferred<'c>(id: &str, chains: impl IntoIterator<Item = &'c Chain>, thread: &str) -> Result<(), String> {
    let mut seen: Vec<&Value> = Vec::new();
    for chain in chains {
        for context in chain.modifiers.iter().chain([&chain.executable]) {
            for (_, argument) in context.arguments.iter() {
                if matches!(argument.value, Value::Loot(_) | Value::SlotSource(_)) && !seen.contains(&&argument.value) {
                    seen.push(&argument.value);
                }
            }
        }
    }
    let problems: Vec<Problem> = seen.into_iter().filter_map(checked).flat_map(|(_, problems)| problems).collect();
    if problems.is_empty() {
        return Ok(());
    }
    log::warn_from(thread, &format!("Found validation issues in '{id}': {}", tree_report(&problems)));
    if problems.iter().any(|problem| problem.error) {
        return Err(format!("Failed to validate function '{id}': {}", report(&problems)));
    }
    Ok(())
}
