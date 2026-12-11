use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
#[cfg(feature = "gui")]
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use calcite_anvil::DEFAULT_DEFLATE_LEVEL;
use serde::{Deserialize, Serialize};

const FULL: u8 = 100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Area {
    NewTerrain,
    SavedWorld,
    Saving,
    Compression,
}

impl Area {
    pub const ALL: [Area; 4] = [Area::NewTerrain, Area::SavedWorld, Area::Saving, Area::Compression];

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Maximum,
    Balanced,
    Saver,
    Custom,
}

impl Mode {
    #[cfg(feature = "gui")]
    pub const ALL: [Mode; 4] = [Mode::Maximum, Mode::Balanced, Mode::Saver, Mode::Custom];
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Shares {
    pub new_terrain: u8,
    pub saved_world: u8,
    pub saving: u8,
    #[serde(default = "full_share")]
    pub compression: u8,
}

fn full_share() -> u8 {
    FULL
}

impl Shares {
    const FULL: Shares = Shares { new_terrain: FULL, saved_world: FULL, saving: FULL, compression: FULL };

    pub fn get(&self, area: Area) -> u8 {
        match area {
            Area::NewTerrain => self.new_terrain,
            Area::SavedWorld => self.saved_world,
            Area::Saving => self.saving,
            Area::Compression => self.compression,
        }
    }

    #[cfg(feature = "gui")]
    pub fn get_mut(&mut self, area: Area) -> &mut u8 {
        match area {
            Area::NewTerrain => &mut self.new_terrain,
            Area::SavedWorld => &mut self.saved_world,
            Area::Saving => &mut self.saving,
            Area::Compression => &mut self.compression,
        }
    }

    fn validate(&self, settings: &PerformanceSettings) -> Result<(), String> {
        for area in Area::ALL {
            let share = self.get(area);
            if !(settings.min_share..=FULL).contains(&share) {
                return Err(format!("every share must be between {} and {FULL}, not {share}", settings.min_share));
            }
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Choice {
    pub mode: Mode,
    pub custom: Shares,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct PerformanceSettings {
    pub file: String,
    pub header: Vec<String>,
    pub min_share: u8,
    pub step: u8,
    pub compression_levels: [u8; 2],
    pub maximum: Shares,
    pub balanced: Shares,
    pub saver: Shares,
}

impl PerformanceSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.min_share == 0 || self.min_share > FULL || self.step == 0 || self.header.is_empty() {
            return Err(format!("performance min-share must be between 1 and {FULL}, step above 0 and header not empty"));
        }
        let [lowest, full] = self.compression_levels;
        if !(1..=12).contains(&lowest) || !(lowest..=12).contains(&full) {
            return Err("performance compression-levels must be two deflate levels from 1 to 12, the first not above the second".to_owned());
        }
        if self.maximum != Shares::FULL {
            return Err(format!("performance maximum must give every area {FULL}"));
        }
        for preset in [&self.maximum, &self.balanced, &self.saver] {
            preset.validate(self)?;
        }
        Ok(())
    }

    pub fn shares(&self, choice: &Choice) -> Shares {
        match choice.mode {
            Mode::Maximum => self.maximum,
            Mode::Balanced => self.balanced,
            Mode::Saver => self.saver,
            Mode::Custom => choice.custom,
        }
    }

    fn default_choice(&self) -> Choice {
        Choice { mode: Mode::Maximum, custom: self.maximum }
    }
}

pub struct Performance {
    shares: [AtomicU8; 4],
    compression: DeflateLevels,
    #[cfg(feature = "gui")]
    editing: Editing,
}

#[cfg(feature = "gui")]
struct Editing {
    settings: PerformanceSettings,
    path: PathBuf,
    choice: Mutex<Choice>,
}

#[cfg(feature = "gui")]
impl Editing {
    fn unlimited() -> Editing {
        let maximum = Shares::FULL;
        let compression_levels = [DEFAULT_DEFLATE_LEVEL; 2];
        Editing {
            settings: PerformanceSettings {
                file: String::new(),
                header: Vec::new(),
                min_share: FULL,
                step: 1,
                compression_levels,
                maximum,
                balanced: maximum,
                saver: maximum,
            },
            path: PathBuf::new(),
            choice: Mutex::new(Choice { mode: Mode::Maximum, custom: maximum }),
        }
    }
}

impl Performance {
    pub fn load(settings: &PerformanceSettings) -> Performance {
        let path = PathBuf::from(&settings.file);
        let choice = match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Choice>(&text).map_err(|error| error.to_string()).and_then(|loaded| loaded.custom.validate(settings).map(|()| loaded)) {
                Ok(loaded) => loaded,
                Err(error) => {
                    crate::log::warn(&format!("Ignoring {}: {error}", path.display()));
                    settings.default_choice()
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => settings.default_choice(),
            Err(error) => {
                crate::log::warn(&format!("Couldn't read {}: {error}", path.display()));
                settings.default_choice()
            }
        };
        let shares = settings.shares(&choice);
        Performance {
            shares: Area::ALL.map(|area| AtomicU8::new(shares.get(area))),
            compression: DeflateLevels { min_share: settings.min_share, levels: settings.compression_levels },
            #[cfg(feature = "gui")]
            editing: Editing { settings: settings.clone(), path, choice: Mutex::new(choice) },
        }
    }

    pub fn unlimited() -> Performance {
        Performance {
            shares: Area::ALL.map(|_| AtomicU8::new(FULL)),
            compression: DeflateLevels { min_share: FULL, levels: [DEFAULT_DEFLATE_LEVEL; 2] },
            #[cfg(feature = "gui")]
            editing: Editing::unlimited(),
        }
    }

    pub fn share(&self, area: Area) -> u8 {
        self.shares[area.index()].load(Ordering::Relaxed)
    }

    pub fn deflate_level(&self) -> u8 {
        self.compression.level(self.share(Area::Compression))
    }
}

struct DeflateLevels {
    min_share: u8,
    levels: [u8; 2],
}

impl DeflateLevels {
    fn level(&self, share: u8) -> u8 {
        let [lowest, full] = self.levels.map(u32::from);
        let span = u32::from(FULL.saturating_sub(self.min_share));
        if span == 0 {
            return full as u8;
        }
        let above = u32::from(share.clamp(self.min_share, FULL) - self.min_share);
        (lowest + ((full - lowest) * above + span / 2) / span) as u8
    }
}

#[cfg(feature = "gui")]
impl Performance {
    pub fn settings(&self) -> &PerformanceSettings {
        &self.editing.settings
    }

    pub fn choice(&self) -> Choice {
        *self.editing.choice.lock().expect("no thread panics while it holds the performance choice")
    }

    pub fn choose(&self, choice: Choice) {
        let shares = self.editing.settings.shares(&choice);
        for area in Area::ALL {
            self.shares[area.index()].store(shares.get(area), Ordering::Relaxed);
        }
        *self.editing.choice.lock().expect("no thread panics while it holds the performance choice") = choice;
        self.save(&choice);
    }

    fn save(&self, choice: &Choice) {
        let Editing { settings, path, .. } = &self.editing;
        let written = toml::to_string(choice).map_err(|error| error.to_string()).and_then(|body| {
            let header: String = settings.header.iter().map(|line| format!("# {line}\n")).collect();
            fs::write(path, format!("{header}\n{body}")).map_err(|error| error.to_string())
        });
        if let Err(error) = written {
            crate::log::warn(&format!("Couldn't save {}: {error}", path.display()));
        }
    }
}

pub fn limit(threads: usize, share: u8) -> usize {
    if share >= FULL {
        return usize::MAX;
    }
    ((threads * usize::from(share) + usize::from(FULL / 2)) / usize::from(FULL)).max(1)
}

pub fn rest_after(worked: std::time::Duration, share: u8) -> std::time::Duration {
    if share >= FULL || share == 0 {
        return std::time::Duration::ZERO;
    }
    worked * u32::from(FULL - share) / u32::from(share)
}
