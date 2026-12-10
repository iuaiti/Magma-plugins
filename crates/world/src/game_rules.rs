use std::io;
use std::path::Path;

use calcite_data::{GameRuleKind, game_rules, identifier};
use calcite_nbt::{Compound, Tag};

use crate::saved_data::write_saved_data;
use crate::saved_maps::{Parsed, decode_map, dispatched_key_error, identifier_key};

pub const GAME_RULES_FILE: &str = "game_rules";
const REGISTRY: &str = "ResourceKey[minecraft:root / minecraft:game_rule]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleValue {
    Bool(bool),
    Int(i32),
}

impl RuleValue {
    pub fn serialize(self) -> String {
        match self {
            RuleValue::Bool(value) => value.to_string(),
            RuleValue::Int(value) => value.to_string(),
        }
    }

    pub fn command_result(self) -> i32 {
        match self {
            RuleValue::Bool(value) => i32::from(value),
            RuleValue::Int(value) => value,
        }
    }

    fn to_tag(self) -> Tag {
        match self {
            RuleValue::Bool(value) => Tag::Byte(i8::from(value)),
            RuleValue::Int(value) => Tag::Int(value),
        }
    }

    fn default_of(kind: GameRuleKind) -> RuleValue {
        match kind {
            GameRuleKind::Bool { default } => RuleValue::Bool(default),
            GameRuleKind::Int(rule) => RuleValue::Int(rule.default),
        }
    }

    fn read(kind: GameRuleKind, tag: &Tag) -> Result<RuleValue, String> {
        match kind {
            GameRuleKind::Bool { .. } => calcite_codec::boolean(tag).into_result().map(RuleValue::Bool),
            GameRuleKind::Int(rule) => rule.check(calcite_codec::int(tag).into_result()?).map(RuleValue::Int),
        }
    }
}

fn rule_id(key: &str) -> Result<usize, String> {
    let name = identifier_key(key)?;
    game_rules()
        .iter()
        .position(|rule| identifier::parse(rule.name).as_deref() == Some(name.as_str()))
        .ok_or_else(|| format!("Unknown registry key in {REGISTRY}: {name}"))
}

pub struct GameRules {
    values: Vec<Option<RuleValue>>,
    dirty: bool,
}

impl GameRules {
    pub fn load(saved: Option<&Compound>) -> Parsed<GameRules> {
        let empty = Compound::new();
        let saved = saved.unwrap_or(&empty);
        let mut values: Vec<Option<RuleValue>> = vec![None; game_rules().len()];
        let (entries, problem) = decode_map(saved, |key, tag| {
            let id = rule_id(key).map_err(dispatched_key_error)?;
            RuleValue::read(game_rules()[id].kind, tag).map(|value| (id, value))
        });
        for (id, value) in entries {
            values[id] = Some(value);
        }
        let mut dirty = false;
        for (value, rule) in values.iter_mut().zip(game_rules()) {
            if !rule.enabled {
                dirty |= value.take().is_some();
            } else if value.is_none() {
                *value = Some(RuleValue::default_of(rule.kind));
                dirty = true;
            }
        }
        Parsed { value: GameRules { values, dirty }, problem }
    }

    pub fn set_features(&mut self, features: &[&str]) {
        for (value, rule) in self.values.iter_mut().zip(game_rules()) {
            match (rule.available_with(features), value.is_some()) {
                (true, false) => {
                    *value = Some(RuleValue::default_of(rule.kind));
                    self.dirty = true;
                }
                (false, true) => {
                    *value = None;
                    self.dirty = true;
                }
                _ => {}
            }
        }
    }

    pub fn get(&self, id: usize) -> Option<RuleValue> {
        self.values[id]
    }

    pub fn boolean(&self, id: usize) -> bool {
        matches!(self.values[id], Some(RuleValue::Bool(true)))
    }

    pub fn int(&self, id: usize) -> i32 {
        match self.values[id] {
            Some(RuleValue::Int(value)) => value,
            _ => 0,
        }
    }

    pub fn set(&mut self, id: usize, value: RuleValue) {
        self.values[id] = Some(value);
        self.dirty = true;
    }

    pub fn save_if_dirty(&mut self, folder: &Path) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        self.dirty = false;
        let mut data = Compound::new();
        for (value, rule) in self.values.iter().zip(game_rules()) {
            if let Some(value) = value {
                data.insert(format!("minecraft:{}", rule.name), value.to_tag());
            }
        }
        write_saved_data(folder, GAME_RULES_FILE, data)
    }
}
