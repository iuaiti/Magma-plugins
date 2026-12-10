use crate::generated::GAME_RULES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameRuleKind {
    Bool { default: bool },
    Int(IntRule),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntRule {
    pub default: i32,
    pub min: Option<i32>,
    pub max: Option<i32>,
}

impl IntRule {
    pub fn lowest(self) -> i32 {
        self.min.unwrap_or(i32::MIN)
    }

    pub fn highest(self) -> i32 {
        self.max.unwrap_or(i32::MAX)
    }

    pub fn admits(self, value: i32) -> bool {
        (self.lowest()..=self.highest()).contains(&value)
    }

    pub fn check(self, value: i32) -> Result<i32, String> {
        if self.admits(value) {
            return Ok(value);
        }
        let lower = self.min.map_or_else(|| "(-\u{221e}".to_owned(), |min| format!("[{min}"));
        let upper = self.max.map_or_else(|| "+\u{221e})".to_owned(), |max| format!("{max}]"));
        Err(format!("Value must be within range {lower}..{upper}: {value}"))
    }
}

#[derive(Debug)]
pub struct GameRuleDefinition {
    pub name: &'static str,
    pub kind: GameRuleKind,
    pub enabled: bool,
    pub features: &'static [&'static str],
}

impl GameRuleDefinition {
    pub fn available_with(&self, features: &[&str]) -> bool {
        self.features.iter().all(|feature| features.contains(feature))
    }
}

pub fn game_rules() -> &'static [GameRuleDefinition] {
    &GAME_RULES
}
