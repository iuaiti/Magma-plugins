use crate::FluidState;

const SOURCE: &str = "source";
const LEVEL: &str = "level";
const MIN_LEVEL: i32 = 1;
const MAX_LEVEL: i32 = 8;

#[derive(Clone, Copy, Debug)]
pub enum ValueMatch {
    Exact(&'static str),
    Range(Option<&'static str>, Option<&'static str>),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FluidStateTest(pub &'static [(&'static str, ValueMatch)]);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PropertyValue {
    Flag(bool),
    Level(i32),
}

impl PropertyValue {
    fn parse_like(self, text: &str) -> Option<PropertyValue> {
        match self {
            PropertyValue::Flag(_) => match text {
                "true" => Some(PropertyValue::Flag(true)),
                "false" => Some(PropertyValue::Flag(false)),
                _ => None,
            },
            PropertyValue::Level(_) => text.parse::<i32>().ok().filter(|level| (MIN_LEVEL..=MAX_LEVEL).contains(level)).map(PropertyValue::Level),
        }
    }
}

fn property(state: FluidState, name: &str) -> Option<PropertyValue> {
    if state.is_empty() {
        return None;
    }
    match name {
        SOURCE => Some(PropertyValue::Flag(state.is_source())),
        LEVEL => Some(PropertyValue::Level(i32::from(state.amount()))),
        _ => None,
    }
}

impl FluidStateTest {
    pub fn matches(&self, state: FluidState) -> bool {
        self.0.iter().all(|(name, test)| {
            let Some(actual) = property(state, name) else {
                return false;
            };
            match test {
                ValueMatch::Exact(expected) => actual.parse_like(expected) == Some(actual),
                ValueMatch::Range(min, max) => {
                    let above = min.is_none_or(|min| actual.parse_like(min).is_some_and(|min| actual >= min));
                    above && max.is_none_or(|max| actual.parse_like(max).is_some_and(|max| actual <= max))
                }
            }
        })
    }
}
