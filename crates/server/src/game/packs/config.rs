use std::sync::LazyLock;

use serde::Deserialize;

const BUILT_IN: &str = include_str!("../../../data/datapacks.toml");

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct PackConfig {
    pub feature_flags: Vec<String>,
    pub default_features: Vec<String>,
    pub game_test_excluded_features: Vec<String>,
    pub default_enabled: Vec<String>,
    pub last_pre_minor_format: i32,
    pub vanilla_id: String,
    pub folder: String,
    pub folder_prefix: String,
    pub metadata_file: String,
    pub data_folder: String,
    pub function_folder: String,
    pub function_suffix: String,
    pub function_registry: String,
    pub tag_folder: String,
    pub tag_suffix: String,
    pub json_suffix: String,
    pub load_tag: String,
    pub tick_tag: String,
}

pub static PACKS: LazyLock<PackConfig> = LazyLock::new(|| {
    let config: PackConfig = toml::from_str(BUILT_IN).unwrap_or_else(|error| panic!("data/datapacks.toml is broken: {error}"));
    assert!(
        config.feature_flags.len() <= 64,
        "data/datapacks.toml lists more feature flags than a set can hold"
    );
    for name in config.default_features.iter().chain(&config.game_test_excluded_features) {
        assert!(
            config.feature_flags.contains(name),
            "data/datapacks.toml has an unknown feature {name}"
        );
    }
    config
});
