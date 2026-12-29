//! Vue Effets, à construire. En attendant, elle garde le choix de la chaîne de chaque source.

use egui::Ui;

use super::Cx;
use super::controls::control;
use super::voix::SOURCE_NAMES;

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    ui.spacing_mut().slider_width = 140.0;
    ui.heading("Chaîne d'effets de chaque source");
    for (source, name) in cx.params.sources().iter().zip(SOURCE_NAMES) {
        control(ui, cx.setter, name, source.chain);
    }
}
