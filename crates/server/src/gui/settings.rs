use calcite_mark::Mark;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct GuiSettings {
    pub title: String,
    pub closing_title: String,
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub min_height: f32,
    pub icon_pixels: u32,
    pub file_icon_pixels: Vec<u32>,
    pub log_lines: usize,
    pub command_history: usize,
    pub suggestions_shown: usize,
    pub preferences_file: String,
    pub folder_opener_windows: String,
    pub folder_opener_macos: String,
    pub folder_opener_unix: String,
    pub zoom_min: f32,
    pub zoom_max: f32,
    pub zoom_step: f32,
    pub preferences: Preferences,
    pub commands: Commands,
    pub stats: StatsSettings,
    pub texts: Texts,
    pub layout: Layout,
    pub icons: Icons,
    pub fonts: Fonts,
    pub colours: Colours,
    pub mark: Mark,
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Preferences {
    pub player_actions: bool,
    pub confirm: bool,
    pub zoom: f32,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Commands {
    pub kick: String,
    pub ban: String,
    pub op: String,
    pub deop: String,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct StatsSettings {
    pub interval_millis: u64,
    pub samples: usize,
    pub headroom: f32,
    pub memory_floor_mb: f32,
    pub tick_floor_millis: f32,
    pub warn_millis: f32,
    pub budget_millis: f32,
    pub player_list_ticks: u32,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Texts {
    pub brand: String,
    pub starting: String,
    pub running: String,
    pub stopping: String,
    pub join: String,
    pub copy: String,
    pub copied: String,
    pub memory: String,
    pub memory_value: String,
    pub memory_detail: String,
    pub tick: String,
    pub tick_value: String,
    pub tick_detail: String,
    pub players: String,
    pub nobody: String,
    pub console: String,
    pub command_hint: String,
    pub uptime_hours: String,
    pub uptime_minutes: String,
    pub settings: String,
    pub open_folder: String,
    pub stop: String,
    pub confirm: String,
    pub search_players: String,
    pub search_log: String,
    pub kick: String,
    pub ban: String,
    pub op: String,
    pub deop: String,
    pub copy_name: String,
    pub operator: String,
    pub player_actions: String,
    pub confirm_actions: String,
    pub text_size: String,
    pub text_size_value: String,
    pub close: String,
    pub performance: String,
    pub mode_maximum: String,
    pub mode_balanced: String,
    pub mode_saver: String,
    pub mode_custom: String,
    pub share_value: String,
    pub new_terrain: String,
    pub new_terrain_effect: String,
    pub saved_world: String,
    pub saved_world_effect: String,
    pub saving: String,
    pub saving_effect: String,
    pub compression: String,
    pub compression_effect: String,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Layout {
    pub side_width: f32,
    pub gap: i8,
    pub padding: i8,
    pub corner: u8,
    pub header_height: f32,
    pub header_mark: f32,
    pub graph_height: f32,
    pub graph_line: f32,
    pub text_size: f32,
    pub small_size: f32,
    pub value_size: f32,
    pub brand_size: f32,
    pub log_size: f32,
    pub icon_size: f32,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Icons {
    pub grid: f32,
    pub stroke: f32,
    pub stop: Vec<IconShape>,
    pub copy: Vec<IconShape>,
    pub folder: Vec<IconShape>,
    pub settings: Vec<IconShape>,
    pub kick: Vec<IconShape>,
    pub ban: Vec<IconShape>,
    pub op: Vec<IconShape>,
    pub deop: Vec<IconShape>,
    pub close: Vec<IconShape>,
}

#[derive(Deserialize, Clone)]
#[serde(tag = "shape", rename_all = "kebab-case", deny_unknown_fields)]
pub enum IconShape {
    Line {
        points: Vec<[f32; 2]>,
        #[serde(default)]
        closed: bool,
        width: Option<f32>,
    },
    Circle {
        center: [f32; 2],
        radius: f32,
        #[serde(default)]
        fill: bool,
    },
    Rect {
        rect: [f32; 4],
        #[serde(default)]
        corner: f32,
        #[serde(default)]
        fill: bool,
    },
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Fonts {
    pub text: Vec<String>,
    pub bold: Vec<String>,
    pub log: Vec<String>,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Colours {
    pub ground: u32,
    pub card: u32,
    pub border: u32,
    pub well: u32,
    pub text: u32,
    pub dim: u32,
    pub accent: u32,
    pub warn: u32,
    pub error: u32,
}

impl GuiSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.width <= 0.0 || self.height <= 0.0 || self.min_width <= 0.0 || self.min_height <= 0.0 {
            return Err("gui sizes must be above 0".to_owned());
        }
        let stats = &self.stats;
        if stats.interval_millis == 0 || stats.player_list_ticks == 0 || stats.samples < 2 || self.log_lines == 0 {
            return Err("gui intervals and log-lines must be above 0 and samples above 1".to_owned());
        }
        if stats.headroom < 1.0 || stats.memory_floor_mb <= 0.0 || stats.tick_floor_millis <= 0.0 || stats.budget_millis <= 0.0 {
            return Err("gui stats headroom must be at least 1 and its floors and budget above 0".to_owned());
        }
        if self.zoom_min <= 0.0 || self.zoom_step <= 0.0 || self.zoom_max < self.zoom_min {
            return Err("gui zoom-min and zoom-step must be above 0 and zoom-max at least zoom-min".to_owned());
        }
        self.preferences.validate(self)?;
        let layout = &self.layout;
        let sizes = [layout.icon_size, self.icons.grid, self.icons.stroke, layout.side_width, layout.header_height, layout.header_mark, layout.graph_height, layout.text_size, layout.small_size, layout.value_size, layout.brand_size, layout.log_size];
        if sizes.iter().any(|&size| size <= 0.0) || layout.gap < 0 || layout.padding < 0 {
            return Err("gui layout sizes must be above 0".to_owned());
        }
        self.mark.validate()?;
        for &pixels in self.file_icon_pixels.iter().chain([&self.icon_pixels]) {
            calcite_mark::validate_pixels(pixels)?;
        }
        Ok(())
    }
}

impl Preferences {
    pub fn validate(&self, settings: &GuiSettings) -> Result<(), String> {
        if !(settings.zoom_min..=settings.zoom_max).contains(&self.zoom) {
            return Err(format!("zoom must be between {} and {}", settings.zoom_min, settings.zoom_max));
        }
        Ok(())
    }
}
