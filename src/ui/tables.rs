//! Vue Tables : choix de l'oscillateur, puis écran d'édition de sa wavetable.

use egui::Ui;

use super::Cx;
use super::controls::panel;
use crate::wave_view::WaveEditor;
use crate::wavetables::WavetableSlot;

#[derive(Default)]
pub struct State {
    editor: Option<WaveEditor>,
}

impl State {
    /// Ouvre l'éditeur par-dessus la vue en cours, qui revient à sa fermeture.
    pub fn open(&mut self, osc: usize, slot: &WavetableSlot) {
        self.editor = Some(WaveEditor::new(osc, slot));
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let osc = &cx.params.osc;
    if let Some(editor) = &mut cx.state.tables.editor {
        if editor.show(ui, &osc[editor.osc].wavetable) {
            cx.state.tables.editor = None;
            cx.state.voix.refresh();
        }
        return;
    }
    panel(ui, |ui| {
        for o in 0..osc.len() {
            if ui
                .button(format!("Éditer la wavetable de l'oscillateur {}", o + 1))
                .clicked()
            {
                cx.open_tables(o);
            }
        }
    });
}
