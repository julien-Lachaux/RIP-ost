//! Vue Modulation, à construire. En attendant, elle garde les enveloppes et le jeu.

use egui::Ui;

use super::Cx;
use super::controls::control;
use crate::modulation::params::EnvParams;

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let (p, setter) = (cx.params, cx.setter);
    ui.spacing_mut().slider_width = 140.0;
    let env = |ui: &mut Ui, name: &str, env: &EnvParams| {
        ui.heading(name);
        control(ui, setter, "Attaque", &env.attack);
        control(ui, setter, "Déclin", &env.decay);
        control(ui, setter, "Maintien", &env.sustain);
        control(ui, setter, "Relâche", &env.release);
    };
    ui.columns(3, |columns| {
        env(&mut columns[0], "Oscillateurs", &p.env);
        env(&mut columns[1], "Filtres", &p.filter_env);
        let ui = &mut columns[2];
        ui.heading("Jeu");
        control(ui, setter, "Mode", &p.mono);
        control(ui, setter, "Glissando", &p.glide);
        control(ui, setter, "Gain", &p.gain);
    });
}
