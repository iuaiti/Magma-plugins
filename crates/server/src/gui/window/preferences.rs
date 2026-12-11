use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Align, Align2, Layout, RichText, Slider};

use super::{buttons, performance};
use crate::gui::settings::{GuiSettings, Preferences};
use super::theme::Theme;
use crate::performance::Performance;

const PERCENT: f64 = 100.0;

pub struct Store {
    path: PathBuf,
    current: Preferences,
    performance: Arc<Performance>,
    open: bool,
}

impl Store {
    pub fn load(settings: &GuiSettings, performance: Arc<Performance>) -> Store {
        let path = PathBuf::from(&settings.preferences_file);
        let defaults = settings.preferences.clone();
        let current = match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Preferences>(&text).map_err(|error| error.to_string()).and_then(|loaded| loaded.validate(settings).map(|()| loaded)) {
                Ok(loaded) => loaded,
                Err(error) => {
                    crate::log::warn(&format!("Ignoring {}: {error}", path.display()));
                    defaults
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => defaults,
            Err(error) => {
                crate::log::warn(&format!("Couldn't read {}: {error}", path.display()));
                defaults
            }
        };
        Store { path, current, performance, open: false }
    }

    pub fn current(&self) -> &Preferences {
        &self.current
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn show(&mut self, context: &egui::Context, theme: &Theme, settings: &GuiSettings) -> bool {
        if !self.open {
            return false;
        }
        let texts = &settings.texts;
        let gap = f32::from(theme.layout.gap);
        let mut next = self.current.clone();
        let mut open = true;
        egui::Window::new(&texts.settings)
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, [-gap, theme.layout.header_height + gap])
            .frame(theme.card())
            .show(context, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&texts.settings).font(theme.bold(theme.layout.text_size)).color(theme.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if buttons::icon_button(ui, theme, &theme.icons.close, &texts.close, None).clicked() {
                            open = false;
                        }
                    });
                });
                ui.add_space(gap / 2.0);
                ui.checkbox(&mut next.player_actions, &texts.player_actions);
                ui.checkbox(&mut next.confirm, &texts.confirm_actions);
                let slider = Slider::new(&mut next.zoom, settings.zoom_min..=settings.zoom_max)
                    .step_by(f64::from(settings.zoom_step))
                    .custom_formatter(|value, _| texts.text_size_value.replace("{percent}", &format!("{:.0}", value * PERCENT)))
                    .custom_parser(|text| text.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse::<f64>().ok().map(|percent| percent / PERCENT))
                    .text(&texts.text_size);
                ui.add(slider);
                ui.add_space(gap / 2.0);
                performance::show(ui, theme, settings, &self.performance);
            });
        self.open = open;
        if next == self.current {
            return false;
        }
        self.current = next;
        self.save();
        true
    }

    fn save(&self) {
        let written = toml::to_string(&self.current).map_err(|error| error.to_string()).and_then(|text| fs::write(&self.path, text).map_err(|error| error.to_string()));
        if let Err(error) = written {
            crate::log::warn(&format!("Couldn't save {}: {error}", self.path.display()));
        }
    }
}
