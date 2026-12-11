use eframe::egui::{self, RichText, Slider};

use super::theme::Theme;
use crate::gui::settings::{GuiSettings, Texts};
use crate::performance::{Area, Choice, Mode, Performance};

pub fn show(ui: &mut egui::Ui, theme: &Theme, settings: &GuiSettings, performance: &Performance) {
    let texts = &settings.texts;
    let limits = performance.settings();
    let choice = performance.choice();
    let mut next = choice;
    ui.label(RichText::new(&texts.performance).font(theme.bold(theme.layout.text_size)).color(theme.text));
    ui.horizontal(|ui| {
        for mode in Mode::ALL {
            ui.selectable_value(&mut next.mode, mode, mode_name(texts, mode));
        }
    });
    let shown = limits.shares(&choice);
    let mut moved = shown;
    for area in Area::ALL {
        let (name, effect) = area_texts(texts, area);
        ui.horizontal(|ui| {
            let slider = Slider::new(moved.get_mut(area), limits.min_share..=100)
                .step_by(f64::from(limits.step))
                .custom_formatter(|value, _| texts.share_value.replace("{percent}", &format!("{value:.0}")))
                .text(name);
            ui.add(slider);
            ui.label(RichText::new(effect).font(theme.small()).color(theme.dim));
        });
    }
    if moved != shown {
        next = Choice { mode: Mode::Custom, custom: moved };
    }
    if next != choice {
        performance.choose(next);
    }
}

fn mode_name(texts: &Texts, mode: Mode) -> &str {
    match mode {
        Mode::Maximum => &texts.mode_maximum,
        Mode::Balanced => &texts.mode_balanced,
        Mode::Saver => &texts.mode_saver,
        Mode::Custom => &texts.mode_custom,
    }
}

fn area_texts(texts: &Texts, area: Area) -> (&str, &str) {
    match area {
        Area::NewTerrain => (&texts.new_terrain, &texts.new_terrain_effect),
        Area::SavedWorld => (&texts.saved_world, &texts.saved_world_effect),
        Area::Saving => (&texts.saving, &texts.saving_effect),
        Area::Compression => (&texts.compression, &texts.compression_effect),
    }
}
