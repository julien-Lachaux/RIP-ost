//! Vue Voix : sources, filtres, enveloppes et jeu, répartis en pages.

use std::time::Duration;

use egui::{Button, ComboBox, Ui};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{control, file_menu, menu_item, panel, set, tab};
use super::knob::Knob;
use crate::banks::BANKS;
use crate::dsp::{FILTERS, Wavetable};
use crate::filter::FilterType;
use crate::modulation::Dest;
use crate::modulation::params::EnvParams;
use crate::noise::Sample;
use crate::params::{FilterChoice, SynthParams};
use crate::theme;
use crate::wave_view::waveform;
use crate::wavetables;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Page {
    #[default]
    Oscillators,
    SubNoise,
    Filters,
    Envelopes,
}

pub const PAGES: [(Page, &str); 4] = [
    (Page::Oscillators, "Oscillateurs"),
    (Page::SubNoise, "Sub et bruits"),
    (Page::Filters, "Filtres"),
    (Page::Envelopes, "Enveloppes et jeu"),
];

const SOURCE_NAMES: [&str; crate::dsp::SOURCES] = [
    "Oscillateur 1",
    "Oscillateur 2",
    "Oscillateur 3",
    "Sub",
    "Bruit 1",
    "Bruit 2",
];

#[derive(Default)]
pub struct State {
    pub page: Page,
    /// Fichiers proposés, relus à chaque ouverture d'un menu.
    wavetables: Vec<String>,
    samples: Vec<String>,
}

impl State {
    /// Relit les dossiers de l'utilisateur.
    pub fn refresh(&mut self) {
        self.wavetables = wavetables::list::<Wavetable>();
        self.samples = wavetables::list::<Sample>();
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    panel(ui, |ui| pages(ui, cx));
}

fn pages(ui: &mut Ui, cx: &mut Cx) {
    let (params, setter) = (cx.params, cx.setter);
    ui.spacing_mut().slider_width = 140.0;
    ui.horizontal(|ui| {
        for (page, name) in PAGES {
            if tab(ui, cx.state.voix.page == page, name).clicked() {
                cx.state.voix.page = page;
            }
        }
    });
    ui.separator();
    match cx.state.voix.page {
        Page::Oscillators => oscillators(ui, cx),
        Page::SubNoise => sub_and_noises(ui, params, setter, &mut cx.state.voix.samples),
        Page::Filters => filters(ui, params, setter),
        Page::Envelopes => envelopes(ui, params, setter),
    }
}

fn oscillators(ui: &mut Ui, cx: &mut Cx) {
    let (params, setter) = (cx.params, cx.setter);
    let theme = theme::current();
    let colors = [theme.a, theme.b, theme.c];
    ui.columns(params.osc.len(), |columns| {
        for (o, (ui, osc)) in columns.iter_mut().zip(&params.osc).enumerate() {
            ui.heading(SOURCE_NAMES[o]);
            control(ui, setter, "Actif", &osc.on);
            let slot = &osc.wavetable;
            let files = &mut cx.state.voix.wavetables;
            if file_menu(ui, "Wavetable", "Intégrée", slot, files, &BANKS) {
                *files = wavetables::list::<Wavetable>();
            }
            waveform(ui, &slot.shown(), osc.position.value());
            if ui.button("Éditer la wavetable").clicked() {
                cx.open_tables(o);
            }
            control(ui, setter, "Déformation", &osc.warp);
            ui.horizontal_wrapped(|ui| {
                let (color, width) = (colors[o], 58.0);
                Knob::new("Position", &osc.position)
                    .color(color)
                    .width(width)
                    .dest(Dest::Osc1Position.nth(o))
                    .show(ui, cx);
                Knob::new("Déf.", &osc.warp_amount)
                    .color(color)
                    .width(width)
                    .show(ui, cx);
                Knob::new("Niveau", &osc.level)
                    .color(color)
                    .width(width)
                    .dest(Dest::Osc1Level.nth(o))
                    .show(ui, cx);
                Knob::new("Pan.", &osc.pan)
                    .color(color)
                    .width(width)
                    .show(ui, cx);
                Knob::new("Phase", &osc.phase)
                    .color(color)
                    .width(width)
                    .show(ui, cx);
                Knob::new("Demi-tons", &osc.semis)
                    .color(color)
                    .width(width)
                    .dest(Dest::Osc1Pitch.nth(o))
                    .show(ui, cx);
                Knob::new("Accord fin", &osc.fine)
                    .color(color)
                    .width(width)
                    .show(ui, cx);
                Knob::new("Unisson", &osc.unison)
                    .color(color)
                    .width(width)
                    .show(ui, cx);
                Knob::new("Désaccord", &osc.detune)
                    .color(color)
                    .width(width)
                    .show(ui, cx);
                Knob::new("Largeur", &osc.width)
                    .color(color)
                    .width(width)
                    .show(ui, cx);
            });
        }
    });
}

fn sub_and_noises(
    ui: &mut Ui,
    params: &SynthParams,
    setter: &ParamSetter,
    files: &mut Vec<String>,
) {
    ui.columns(1 + params.noise.len(), |columns| {
        let ui = &mut columns[0];
        let sub = &params.sub;
        ui.heading("Sub");
        control(ui, setter, "Actif", &sub.on);
        control(ui, setter, "Forme", &sub.wave);
        control(ui, setter, "Niveau", &sub.level);
        control(ui, setter, "Octave", &sub.octave);
        control(ui, setter, "Accord fin", &sub.fine);
        control(ui, setter, "Panoramique", &sub.pan);
        control(ui, setter, "Phase de départ", &sub.phase);
        for (n, (ui, noise)) in columns[1..].iter_mut().zip(&params.noise).enumerate() {
            ui.heading(format!("Bruit {}", n + 1));
            control(ui, setter, "Actif", &noise.on);
            control(ui, setter, "Type", &noise.kind);
            control(ui, setter, "Niveau", &noise.level);
            control(ui, setter, "Panoramique", &noise.pan);
            ui.label("Avec le type Sample :");
            if file_menu(ui, "Fichier", "Aucun", &noise.sample, files, &[]) {
                *files = wavetables::list::<Sample>();
            }
            control(ui, setter, "Hauteur", &noise.semis);
            control(ui, setter, "Début", &noise.start);
            control(ui, setter, "Boucle", &noise.repeat);
            control(ui, setter, "Suivi du clavier", &noise.track);
        }
    });
}

fn filters(ui: &mut Ui, params: &SynthParams, setter: &ParamSetter) {
    ui.heading("Filtre et chaîne d'effets de chaque source");
    ui.spacing_mut().slider_width = 100.0;
    ui.columns(6, |columns| {
        for (s, source) in params.sources().iter().enumerate() {
            let ui = &mut columns[s % 6];
            filter_menu(ui, setter, SOURCE_NAMES[s], params, source.filter);
            control(ui, setter, "Chaîne d'effets", source.chain);
        }
    });
    ui.separator();
    let present = || (0..FILTERS).filter(|&f| params.filters[f].present.value());
    let count = present().count();
    let free = (0..FILTERS).find(|&f| !params.filters[f].present.value());
    let add = ui.add_enabled(free.is_some(), Button::new("Ajouter un filtre"));
    if add.clicked()
        && let Some(f) = free
    {
        add_filter(params, setter, f);
    }
    ui.columns(6, |columns| {
        for (i, f) in present().enumerate() {
            let ui = &mut columns[i % 6];
            let filter = &params.filters[f];
            ui.heading(format!("Filtre {}", f + 1));
            control(ui, setter, "Type", &filter.kind);
            control(ui, setter, "Coupure", &filter.cutoff);
            control(ui, setter, "Résonance", &filter.resonance);
            control(ui, setter, "Effet de l'enveloppe", &filter.amount);
            let remove = Button::new(format!("Supprimer le filtre {}", f + 1));
            if ui.add_enabled(count > 1, remove).clicked() {
                remove_filter(params, setter, f);
            }
            ui.add_space(12.0);
        }
    });
    // L'hôte peut appliquer un ajout ou une suppression après l'image en cours.
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}

/// Un filtre ajouté démarre en passe-bas, sans reprendre les réglages d'un filtre supprimé.
pub fn add_filter(params: &SynthParams, setter: &ParamSetter, f: usize) {
    let filter = &params.filters[f];
    set(setter, &filter.kind, FilterType::Low);
    for p in [&filter.cutoff, &filter.resonance, &filter.amount] {
        set(setter, p, p.default_plain_value());
    }
    set(setter, &filter.present, true);
}

/// Envoie les sources du filtre dans le précédent, sinon dans le suivant, et retire ses liaisons de modulation.
fn remove_filter(params: &SynthParams, setter: &ParamSetter, f: usize) {
    let present = |i: &usize| params.filters[*i].present.value();
    let Some(next) = (0..f)
        .rev()
        .find(present)
        .or_else(|| (f + 1..FILTERS).find(present))
    else {
        return;
    };
    for source in params.sources() {
        if source.filter.value() == FilterChoice::of(f) {
            set(setter, source.filter, FilterChoice::of(next));
        }
    }
    for route in &params.modulation.routes {
        if route.dest.value().targets_filter(f) {
            set(setter, &route.source, route.source.default_plain_value());
            set(setter, &route.dest, route.dest.default_plain_value());
            set(setter, &route.amount, route.amount.default_plain_value());
        }
    }
    set(setter, &params.filters[f].present, false);
}

/// Choix du filtre d'une source parmi ceux qui existent.
fn filter_menu(
    ui: &mut Ui,
    setter: &ParamSetter,
    label: &str,
    params: &SynthParams,
    choice: &EnumParam<FilterChoice>,
) {
    let label = ui.label(label);
    let options = std::iter::once(FilterChoice::None).chain(
        (0..FILTERS)
            .filter(|&f| params.filters[f].present.value())
            .map(FilterChoice::of),
    );
    // Un filtre supprimé ne filtre rien.
    let current = options
        .clone()
        .find(|o| *o == choice.value())
        .unwrap_or(FilterChoice::None);
    let name = |o: FilterChoice| FilterChoice::variants()[o.to_index()];
    ComboBox::from_id_salt(label.id)
        .width(ui.available_width())
        .selected_text(name(current))
        .show_ui(ui, |ui| {
            for option in options {
                if menu_item(ui, option == current, name(option)) {
                    set(setter, choice, option);
                }
            }
        })
        .response
        .labelled_by(label.id);
}

fn envelopes(ui: &mut Ui, params: &SynthParams, setter: &ParamSetter) {
    let env = |ui: &mut Ui, name: &str, delay: Option<&FloatParam>, env: &EnvParams| {
        ui.heading(name);
        if let Some(delay) = delay {
            control(ui, setter, "Délai", delay);
        }
        control(ui, setter, "Attaque", &env.attack);
        control(ui, setter, "Déclin", &env.decay);
        control(ui, setter, "Maintien", &env.sustain);
        control(ui, setter, "Relâchement", &env.release);
        ui.add_space(12.0);
    };
    ui.columns(3, |columns| {
        env(&mut columns[0], "Oscillateurs", None, &params.env);
        env(&mut columns[1], "Filtres", None, &params.filter_env);
        let ui = &mut columns[2];
        ui.heading("Jeu");
        control(ui, setter, "Mode", &params.mono);
        control(ui, setter, "Glissando", &params.glide);
        control(ui, setter, "Gain", &params.gain);
        let volumes = [
            ("Sub", &params.sub.volume),
            ("Bruit 1", &params.noise[0].volume),
            ("Bruit 2", &params.noise[1].volume),
        ];
        for (ui, (name, volume)) in columns.iter_mut().zip(volumes) {
            env(ui, name, Some(&volume.delay), &volume.env);
        }
    });
}

#[cfg(test)]
mod tests {
    use egui::{Key, RawInput};

    use super::*;
    use crate::modulation::{Dest, Source};
    use crate::ui::testing::{Host, key};

    #[test]
    fn supprimer_un_filtre_deplace_ses_sources_et_retire_ses_liaisons() {
        let (p, host) = (SynthParams::default(), Host::default());
        let setter = ParamSetter::new(&host);
        let present = || p.filters.each_ref().map(|f| f.present.value());
        assert_eq!(present(), [true, false, false, false, false, false]);
        // Le dernier filtre ne se supprime pas.
        remove_filter(&p, &setter, 0);
        assert!(p.filters[0].present.value());

        add_filter(&p, &setter, 1);
        add_filter(&p, &setter, 2);
        assert_eq!(p.filters[2].kind.value(), FilterType::Low);
        set(&setter, &p.filters[2].cutoff, 100.0);
        set(&setter, p.sources()[3].filter, FilterChoice::Filter3);
        set(&setter, p.sources()[4].filter, FilterChoice::None);
        let routes = &p.modulation.routes;
        for (route, dest) in routes
            .iter()
            .zip([Dest::Filter3Cutoff, Dest::Filter2Cutoff])
        {
            set(&setter, &route.source, Source::Lfo1);
            set(&setter, &route.dest, dest);
            set(&setter, &route.amount, 0.5);
        }
        assert_eq!(p.route(p.sources()[3].filter), Some((2, FilterType::Low)));

        remove_filter(&p, &setter, 2);
        assert_eq!(p.sources()[3].filter.value(), FilterChoice::Filter2);
        assert_eq!(p.sources()[4].filter.value(), FilterChoice::None);
        assert_eq!(p.sources()[0].filter.value(), FilterChoice::Filter1);
        assert_eq!(routes[0].source.value(), Source::None);
        assert_eq!(routes[0].amount.value(), 0.0);
        assert_eq!(routes[1].source.value(), Source::Lfo1);

        // Le premier laisse ses sources au suivant, sans changer les numéros.
        remove_filter(&p, &setter, 0);
        assert_eq!(present(), [false, true, false, false, false, false]);
        assert_eq!(p.sources()[0].filter.value(), FilterChoice::Filter2);

        add_filter(&p, &setter, 2);
        assert!((p.filters[2].cutoff.value() - 2_000.0).abs() < 1.0);
    }

    #[test]
    fn le_filtre_d_une_source_se_choisit_au_clavier() {
        let (ctx, host) = (egui::Context::default(), Host::default());
        let p = SynthParams::default();
        let frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let choice = p.sources()[3].filter;
                filter_menu(ui, &ParamSetter::new(&host), "Sub", &p, choice);
            });
            output.textures_delta.clear();
        };
        frame(vec![]);
        for k in [Key::Tab, Key::Enter, Key::Tab, Key::Enter] {
            frame(key(k));
            frame(vec![]);
        }
        assert_eq!(p.sub.filter.value(), FilterChoice::None);
        assert_eq!(host.take(), ["begin", "set", "end"]);
    }
}
