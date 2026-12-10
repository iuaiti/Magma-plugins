use calcite_math::JavaFloat;
use crate::generated::{ATTRIBUTE_SUPPLIERS, ATTRIBUTES};

pub struct AttributeDefinition {
    pub name: &'static str,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub syncable: bool,
}

impl AttributeDefinition {
    pub fn sanitize(&self, value: f64) -> f64 {
        if value.is_nan() {
            self.min
        } else {
            value.java_clamp(self.min, self.max)
        }
    }
}

pub fn attributes() -> &'static [AttributeDefinition] {
    &ATTRIBUTES
}

pub fn attribute_id(name: &str) -> Option<usize> {
    crate::memo::remembered(
        crate::memo::ATTRIBUTE_NAMES,
        name,
        |guess| ATTRIBUTES.get(guess).is_some_and(|attribute| attribute.name == name),
        || ATTRIBUTES.iter().position(|attribute| attribute.name == name),
    )
}

pub fn attribute_supplier(entity_type: usize) -> &'static [Option<f64>] {
    ATTRIBUTE_SUPPLIERS[entity_type]
}
