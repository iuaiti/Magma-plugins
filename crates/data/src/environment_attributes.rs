use crate::generated::ENVIRONMENT_ATTRIBUTES;
pub use crate::generated::environment_attribute_ids as ids;

#[derive(Debug)]
pub struct EnvironmentAttributeData {
    pub name: &'static str,
    pub kind: &'static str,
    pub syncable: bool,
    pub positional: bool,
    pub default: &'static str,
    pub range: Option<(f32, f32)>,
}

pub fn environment_attributes() -> &'static [EnvironmentAttributeData] {
    &ENVIRONMENT_ATTRIBUTES
}

pub fn environment_attribute(name: &str) -> Option<&'static EnvironmentAttributeData> {
    ENVIRONMENT_ATTRIBUTES.iter().find(|attribute| attribute.name == name)
}
