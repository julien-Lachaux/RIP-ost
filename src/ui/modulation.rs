//! Vue Modulation, à construire.

use egui::Ui;

use super::Cx;

pub fn show(ui: &mut Ui, _cx: &mut Cx) {
    ui.label(
        "La modulation se règle pour l'instant depuis l'automation de ton logiciel de musique.",
    );
}
