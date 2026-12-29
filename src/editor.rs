//! Fenêtre du plugin : presets, réglages des sources, de leurs filtres, des enveloppes et du jeu, répartis en pages.

use std::sync::Arc;
use std::time::Duration;

use egui::{Button, ComboBox, Response, Slider, SliderClamping, Ui};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::baseview::{HandlerError, dpi::LogicalSize};
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
    create_egui_editor,
};

use crate::banks::{self, BANKS, Bank};
use crate::browser::Browser;
use crate::dsp::{FILTERS, Wavetable};
use crate::filter::FilterType;
use crate::modulation::params::EnvParams;
use crate::noise::Sample;
use crate::params::{FilterChoice, SynthParams};
use crate::presets;
use crate::wave_view::{WaveEditor, waveform};
use crate::wavetables::{self, FileSlot, UserFile};

const WIDTH: f32 = 960.0;
const HEIGHT: f32 = 760.0;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Oscillators,
    SubNoise,
    Filters,
    Envelopes,
}

const PAGES: [(Page, &str); 4] = [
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

/// Ce que la fenêtre retient entre deux images.
struct View {
    browser: Browser,
    page: Page,
    /// Fichiers proposés, relus à chaque ouverture d'un menu.
    wavetables: Vec<String>,
    samples: Vec<String>,
    /// Écran d'édition d'une wavetable, à la place des réglages quand il est ouvert.
    wave_editor: Option<WaveEditor>,
}

impl View {
    fn new(browser: Browser) -> Self {
        Self {
            browser,
            page: Page::Oscillators,
            wavetables: Vec::new(),
            samples: Vec::new(),
            wave_editor: None,
        }
    }
}

pub struct Gui {
    params: Arc<SynthParams>,
    context: Option<GuiContext>,
    view: View,
}

pub fn create(params: Arc<SynthParams>) -> Option<EguiEditor<Gui>> {
    create_egui_editor(
        EguiEditorState::from_size(LogicalSize::new(WIDTH, HEIGHT), 1.0),
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_tile("RIP-ost"),
        Gui {
            params,
            context: None,
            view: View::new(Browser::new(presets::user_dir())),
        },
    )
}

impl NiceEguiApp for Gui {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        context: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), HandlerError> {
        egui_ctx.set_theme(egui::Theme::Dark);
        self.context = Some(context);
        self.view.wavetables = wavetables::list::<Wavetable>();
        self.view.samples = wavetables::list::<Sample>();
        self.view.browser.refresh();
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        if let Some(context) = &self.context {
            draw(ui, &self.params, context, &mut self.view);
        }
    }
}

fn draw(ui: &mut Ui, params: &SynthParams, context: &GuiContext, view: &mut View) {
    let setter = &context.param_setter();
    if let Some(editor) = &mut view.wave_editor {
        let slot = &params.osc[editor.osc].wavetable;
        let closed = egui::CentralPanel::default().show(ui, |ui| editor.show(ui, slot));
        if closed.inner {
            view.wave_editor = None;
            view.wavetables = wavetables::list::<Wavetable>();
        }
        return;
    }
    egui::CentralPanel::default().show(ui, |ui| {
        view.browser.ui(ui, context);
        ui.separator();
        ui.spacing_mut().slider_width = 140.0;
        ui.horizontal(|ui| {
            for (page, name) in PAGES {
                ui.selectable_value(&mut view.page, page, name);
            }
        });
        ui.separator();
        match view.page {
            Page::Oscillators => oscillators(ui, params, setter, view),
            Page::SubNoise => sub_and_noises(ui, params, setter, &mut view.samples),
            Page::Filters => filters(ui, params, setter),
            Page::Envelopes => envelopes(ui, params, setter),
        }
    });
}

fn oscillators(ui: &mut Ui, params: &SynthParams, setter: &ParamSetter, view: &mut View) {
    ui.columns(params.osc.len(), |columns| {
        for (o, (ui, osc)) in columns.iter_mut().zip(&params.osc).enumerate() {
            ui.heading(SOURCE_NAMES[o]);
            control(ui, setter, "Actif", &osc.on);
            let slot = &osc.wavetable;
            if file_menu(ui, "Wavetable", "Intégrée", slot, &view.wavetables, &BANKS) {
                view.wavetables = wavetables::list::<Wavetable>();
            }
            waveform(ui, &slot.shown(), osc.position.value());
            if ui.button("Éditer la wavetable").clicked() {
                view.wave_editor = Some(WaveEditor::new(o, slot));
            }
            control(ui, setter, "Position", &osc.position);
            control(ui, setter, "Niveau", &osc.level);
            control(ui, setter, "Demi-tons", &osc.semis);
            control(ui, setter, "Accord fin", &osc.fine);
            control(ui, setter, "Unisson", &osc.unison);
            control(ui, setter, "Désaccord", &osc.detune);
            control(ui, setter, "Largeur", &osc.width);
            control(ui, setter, "Panoramique", &osc.pan);
            control(ui, setter, "Phase de départ", &osc.phase);
            control(ui, setter, "Déformation", &osc.warp);
            control(ui, setter, "Quantité de déformation", &osc.warp_amount);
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
    ui.columns(3, |columns| {
        for (s, source) in params.sources().iter().enumerate() {
            let ui = &mut columns[s % 3];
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
    ui.columns(3, |columns| {
        for (i, f) in present().enumerate() {
            let ui = &mut columns[i % 3];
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

/// Change un réglage en un seul geste pour l'hôte.
fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

/// Un filtre ajouté démarre en passe-bas, sans reprendre les réglages d'un filtre supprimé.
fn add_filter(params: &SynthParams, setter: &ParamSetter, f: usize) {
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

/// Ligne d'un menu déroulant, vraie quand elle est choisie. egui ne fait pas défiler la liste jusqu'au focus clavier.
pub(crate) fn menu_item(ui: &mut Ui, selected: bool, text: &str) -> bool {
    let response = ui.selectable_label(selected, text);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response.clicked()
}

/// Choix d'un fichier de l'utilisateur ou d'une table des banques, et raison d'un échec de chargement. Vrai quand le menu vient d'être ouvert ou fermé.
fn file_menu<T: UserFile>(
    ui: &mut Ui,
    label: &str,
    default: &str,
    slot: &FileSlot<T>,
    files: &[String],
    banks: &[Bank],
) -> bool {
    let label = ui.label(label);
    let current = slot.name();
    let selected_text = current.as_deref().map_or(default, |name| {
        banks::find(name).map_or(name, |(table, _)| table.name)
    });
    let response = ComboBox::from_id_salt(label.id)
        .width(ui.available_width())
        .truncate()
        .height(320.0)
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            if menu_item(ui, current.is_none(), default) {
                slot.select(None);
            }
            ui.strong("Mes fichiers");
            for file in files.iter() {
                let selected = current.as_ref() == Some(file);
                if menu_item(ui, selected, file) {
                    slot.select(Some(file.clone()));
                }
            }
            if files.is_empty()
                && let Some(dir) = wavetables::user_dir::<T>()
            {
                ui.label(format!("Dépose tes fichiers WAV dans {}", dir.display()));
            }
            for bank in banks {
                ui.separator();
                ui.strong(bank.name);
                for table in bank.tables {
                    let selected = current.as_deref() == Some(table.id);
                    if menu_item(ui, selected, table.name) {
                        slot.select(Some(table.id.into()));
                    }
                }
            }
        })
        .response
        .labelled_by(label.id);
    if let Some(error) = slot.error() {
        ui.colored_label(ui.visuals().warn_fg_color, format!("Échec : {error}"));
    }
    // Le chargement finit hors de la fenêtre : sans cela, son résultat attendrait un geste de la souris.
    ui.ctx().request_repaint_after(Duration::from_millis(250));
    response.clicked()
}

/// Curseur et champ de saisie d'un paramètre, utilisables à la souris et au clavier.
fn control<P: Param>(ui: &mut Ui, setter: &ParamSetter, label: &str, param: &P) -> Response {
    let label = ui.label(label);
    let current = param.unmodulated_normalized_value();
    let mut value = f64::from(current);
    let mut slider = Slider::new(&mut value, 0.0..=1.0)
        .clamping(SliderClamping::Edits)
        .trailing_fill(true)
        .update_while_editing(false)
        .custom_formatter(|v, _| param.normalized_value_to_string(v as f32, true))
        .custom_parser(|text| {
            // Le champ relit son texte arrondi en perdant le focus : inchangé, il garde la valeur exacte.
            if text == param.normalized_value_to_string(current, true) {
                return Some(f64::from(current));
            }
            param
                .string_to_normalized_value(&text.replace(',', "."))
                .map(f64::from)
        });
    if let Some(steps) = param.step_count() {
        slider = slider.step_by(1.0 / steps as f64);
    }
    let response = ui.add(slider).labelled_by(label.id);

    // L'hôte enregistre l'automation entre `begin` et `end` : un glissement entier forme un seul geste.
    let dragging = response.dragged() || response.drag_stopped();
    let plain = param.preview_plain(value as f32);
    let changed = response.changed() && plain != param.preview_plain(current);
    if response.drag_started() || (changed && !dragging) {
        setter.begin_set_parameter(param);
    }
    if changed {
        setter.set_parameter(param, plain);
    }
    if response.drag_stopped() || (changed && !dragging) {
        setter.end_set_parameter(param);
    }
    response
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use egui::{Event, Key, Modifiers, RawInput};

    use super::*;
    use crate::modulation::{Dest, Source};

    /// Hôte factice qui note les appels reçus.
    #[derive(Default)]
    struct Host(Mutex<Vec<&'static str>>);

    impl Host {
        fn take(&self) -> Vec<&'static str> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {
            self.0.lock().unwrap().push("begin");
        }
        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, value: f32) {
            // Comme un vrai hôte : la valeur est appliquée.
            unsafe { param._internal_set_normalized_value(value) };
            self.0.lock().unwrap().push("set");
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {
            self.0.lock().unwrap().push("end");
        }
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {}
        fn request_restart(&self) {}
    }

    fn frame<P: Param>(
        ctx: &egui::Context,
        host: &Host,
        param: &P,
        events: Vec<Event>,
    ) -> Response {
        let mut response = None;
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            response = Some(control(ui, &ParamSetter::new(host), "Test", param));
        });
        output.textures_delta.clear();
        response.unwrap()
    }

    fn key(key: Key) -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .to_vec()
    }

    #[test]
    fn les_pages_se_choisissent_au_clavier() {
        let (ctx, host) = (egui::Context::default(), Arc::new(Host::default()));
        let context = GuiContext::new(host.clone());
        let (p, mut view) = (SynthParams::default(), View::new(Browser::new(None)));
        // Cinq éléments dans la barre de presets, puis la deuxième page.
        let tabs = std::iter::repeat_n(key(Key::Tab), 5 + 2);
        for events in [vec![]].into_iter().chain(tabs).chain([key(Key::Enter)]) {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                draw(ui, &p, &context, &mut view);
            });
            output.textures_delta.clear();
        }
        assert!(view.page == Page::SubNoise);
        assert!(host.take().is_empty());
    }

    fn clavier<P: Param>(param: &P) {
        let (ctx, host) = (egui::Context::default(), Host::default());
        frame(&ctx, &host, param, vec![]);
        frame(&ctx, &host, param, vec![]);
        assert!(host.take().is_empty(), "rien n'est envoyé sans action");
        frame(&ctx, &host, param, key(Key::Tab));
        // Un réglage déjà au maximum ne peut que descendre.
        let at_max = param.unmodulated_normalized_value() >= 1.0;
        let arrow = if at_max {
            Key::ArrowLeft
        } else {
            Key::ArrowRight
        };
        frame(&ctx, &host, param, key(arrow));
        frame(&ctx, &host, param, vec![]);
        assert_eq!(host.take(), ["begin", "set", "end"], "{}", param.name());
    }

    #[test]
    fn chaque_reglage_repond_au_clavier() {
        let p = SynthParams::default();
        let env = |env: &EnvParams| {
            for param in [&env.attack, &env.decay, &env.sustain, &env.release] {
                clavier(param);
            }
        };
        for osc in &p.osc {
            clavier(&osc.semis);
            clavier(&osc.unison);
            clavier(&osc.warp);
            for param in [
                &osc.position,
                &osc.fine,
                &osc.detune,
                &osc.width,
                &osc.phase,
                &osc.warp_amount,
            ] {
                clavier(param);
            }
        }
        for source in p.sources() {
            clavier(source.on);
            clavier(source.level);
            clavier(source.pan);
            clavier(source.chain);
        }
        for f in &p.filters {
            clavier(&f.kind);
            for param in [&f.cutoff, &f.resonance, &f.amount] {
                clavier(param);
            }
        }
        clavier(&p.sub.wave);
        clavier(&p.sub.octave);
        clavier(&p.sub.fine);
        clavier(&p.sub.phase);
        for noise in &p.noise {
            clavier(&noise.kind);
            clavier(&noise.semis);
            clavier(&noise.start);
            clavier(&noise.repeat);
            clavier(&noise.track);
        }
        for volume in [&p.sub.volume, &p.noise[0].volume, &p.noise[1].volume] {
            clavier(&volume.delay);
            env(&volume.env);
        }
        env(&p.env);
        env(&p.filter_env);
        clavier(&p.mono);
        clavier(&p.glide);
        clavier(&p.gain);
    }

    #[test]
    fn passer_sur_le_champ_ne_change_rien_et_la_saisie_est_envoyee() {
        // La valeur par défaut, 2/3, s'affiche arrondie : « 67 % ».
        let p = SynthParams::default();
        let param = &p.osc[0].position;
        let (ctx, host) = (egui::Context::default(), Host::default());
        frame(&ctx, &host, param, vec![]);
        for _ in 0..3 {
            frame(&ctx, &host, param, key(Key::Tab));
            frame(&ctx, &host, param, vec![]);
        }
        assert!(host.take().is_empty());

        let (ctx, host) = (egui::Context::default(), Host::default());
        frame(&ctx, &host, param, vec![]);
        for _ in 0..2 {
            frame(&ctx, &host, param, key(Key::Tab));
            frame(&ctx, &host, param, vec![]);
        }
        frame(&ctx, &host, param, vec![Event::Text("35".into())]);
        frame(&ctx, &host, param, key(Key::Enter));
        frame(&ctx, &host, param, vec![]);
        assert_eq!(host.take(), ["begin", "set", "end"]);
    }

    #[test]
    fn la_wavetable_se_choisit_au_clavier() {
        let (ctx, slot) = (egui::Context::default(), FileSlot::<Wavetable>::default());
        let files = ["a.wav".to_owned(), "b.wav".to_owned()];
        let mut opened = 0;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                opened += usize::from(file_menu(
                    ui,
                    "Wavetable",
                    "Intégrée",
                    &slot,
                    &files,
                    &BANKS,
                ));
            });
            output.textures_delta.clear();
        };
        frame(vec![]);
        // Ouvrir le menu, puis descendre jusqu'au deuxième fichier.
        for k in [
            Key::Tab,
            Key::Enter,
            Key::Tab,
            Key::Tab,
            Key::Tab,
            Key::Enter,
        ] {
            frame(key(k));
            frame(vec![]);
        }
        assert_eq!(opened, 1);
        assert_eq!(slot.name().as_deref(), Some("b.wav"));
        assert!(slot.take_request());
    }

    #[test]
    fn la_derniere_table_des_banques_s_atteint_au_clavier() {
        let (ctx, slot) = (egui::Context::default(), FileSlot::<Wavetable>::default());
        let last = BANKS.last().unwrap().tables.last().unwrap();
        let mut visible = false;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                file_menu(ui, "Wavetable", "Intégrée", &slot, &[], &BANKS);
            });
            output.textures_delta.clear();
            visible = output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == last.name
                    && s.clip_rect.contains_rect(t.visual_bounding_rect()))
            });
            visible
        };
        frame(vec![]);
        let tabs = 1 + BANKS.iter().map(|b| b.tables.len()).sum::<usize>();
        for k in [Key::Tab, Key::Enter]
            .into_iter()
            .chain(std::iter::repeat_n(Key::Tab, tabs))
        {
            frame(key(k));
            frame(vec![]);
        }
        // Le défilement est animé.
        assert!((0..60).any(|_| frame(vec![])));
        frame(key(Key::Enter));
        assert_eq!(slot.name().as_deref(), Some(last.id));
    }

    #[test]
    fn tout_tient_dans_la_fenetre() {
        let context = GuiContext::new(Arc::new(Host::default()));
        let p = SynthParams::default();
        for f in 1..FILTERS {
            add_filter(&p, &context.param_setter(), f);
        }
        // Refusés sans accès disque : le message d'erreur s'affiche.
        let refused = || Some(format!("../{}.wav", "long".repeat(40)));
        for osc in &p.osc {
            osc.wavetable.select(refused());
            osc.wavetable.load();
        }
        for noise in &p.noise {
            noise.sample.select(refused());
            noise.sample.load();
        }
        // Écran plus haut que la fenêtre, car egui ne dessine pas ce qui en dépasse.
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, 4.0 * HEIGHT));
        let editor = (Page::Oscillators, "Éditeur");
        for (page, name) in PAGES.into_iter().chain([editor]) {
            let ctx = egui::Context::default();
            let mut view = View::new(Browser::new(None));
            view.page = page;
            if name == editor.1 {
                view.wave_editor = Some(WaveEditor::new(0, &FileSlot::default()));
            }
            let mut bottom = 0.0f32;
            for _ in 0..3 {
                let input = RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    draw(ui, &p, &context, &mut view);
                });
                output.textures_delta.clear();
                for shape in output.shapes {
                    if let egui::Shape::Text(text) = shape.shape {
                        // egui signale ainsi deux menus qui s'ouvriraient ensemble.
                        assert!(!text.galley.text().contains("use of widget ID"));
                        // Un champ vide n'a pas de rectangle.
                        if text.galley.text().is_empty() {
                            continue;
                        }
                        let rect = text.visual_bounding_rect();
                        bottom = bottom.max(rect.bottom());
                        assert!(rect.right() <= WIDTH, "{} {rect}", text.galley.text());
                    }
                }
            }
            assert!(bottom <= HEIGHT, "{name} : {bottom}");
        }
    }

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

    #[test]
    fn un_glissement_forme_un_seul_geste() {
        let p = SynthParams::default();
        let (ctx, host) = (egui::Context::default(), Host::default());
        let rect = frame(&ctx, &host, &p.env.sustain, vec![]).rect;
        let button = |x, pressed| Event::PointerButton {
            pos: egui::pos2(x, rect.center().y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let to = |x| Event::PointerMoved(egui::pos2(x, rect.center().y));
        let x = rect.left() + 10.0;
        frame(&ctx, &host, &p.env.sustain, vec![to(x)]);
        frame(&ctx, &host, &p.env.sustain, vec![button(x, true)]);
        frame(&ctx, &host, &p.env.sustain, vec![to(x + 20.0)]);
        frame(&ctx, &host, &p.env.sustain, vec![to(x + 40.0)]);
        frame(&ctx, &host, &p.env.sustain, vec![button(x + 40.0, false)]);
        frame(&ctx, &host, &p.env.sustain, vec![]);
        let calls = host.take();
        assert_eq!(calls.first(), Some(&"begin"));
        assert_eq!(calls.last(), Some(&"end"));
        assert!(calls.len() > 3, "{calls:?}");
        assert!(
            calls[1..calls.len() - 1].iter().all(|c| *c == "set"),
            "{calls:?}"
        );
    }
}
