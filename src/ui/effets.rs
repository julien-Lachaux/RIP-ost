//! Vue Effets, à construire.

use egui::Ui;

use super::Cx;

pub fn show(ui: &mut Ui, _cx: &mut Cx) {
    ui.label(
        "Les effets se règlent pour l'instant depuis l'automation de ton logiciel de musique.",
    );
}
