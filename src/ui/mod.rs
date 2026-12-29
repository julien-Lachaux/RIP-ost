//! Fenêtre du plugin : en-tête et vues. Chaque vue a son fichier et la même fonction `show(ui, cx)`.

mod controls;
mod effets;
mod knob;
mod modulation;
mod reglages;
mod tables;
mod voix;

use std::sync::Arc;

use egui::Ui;
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::baseview::{HandlerError, dpi::LogicalSize};
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
    create_egui_editor,
};

use crate::browser::Browser;
use crate::params::SynthParams;
use crate::{presets, theme};
pub use controls::menu_item;

const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 820.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Voix,
    Effets,
    Modulation,
    Tables,
    Reglages,
}

const VIEWS: [(View, &str); 5] = [
    (View::Voix, "Voix"),
    (View::Effets, "Effets"),
    (View::Modulation, "Modulation"),
    (View::Tables, "Tables"),
    (View::Reglages, "Réglages"),
];

/// Ce que la fenêtre retient entre deux images. Une vue y range son propre `State`, déclaré dans son fichier.
pub struct State {
    view: View,
    browser: Browser,
    /// Message affiché dans l'en-tête, effacé au changement de vue.
    pub message: String,
    pub voix: voix::State,
    pub effets: effets::State,
    pub modulation: modulation::State,
    pub tables: tables::State,
}

impl State {
    fn new(browser: Browser) -> Self {
        Self {
            view: View::Voix,
            browser,
            message: String::new(),
            voix: voix::State::default(),
            effets: effets::State::default(),
            modulation: modulation::State::default(),
            tables: tables::State::default(),
        }
    }
}

/// Ce que reçoivent les vues et les boutons. Copier d'abord `params` et `setter` permet de passer `cx` ensuite.
pub struct Cx<'a> {
    pub params: &'a SynthParams,
    pub setter: &'a ParamSetter<'a>,
    pub state: &'a mut State,
}

impl Cx<'_> {
    /// Ouvre l'éditeur de wavetable de l'oscillateur `o`, à partir de zéro.
    pub fn open_tables(&mut self, o: usize) {
        self.state.tables.open(o, &self.params.osc[o].wavetable);
    }
}

pub struct Gui {
    params: Arc<SynthParams>,
    context: Option<GuiContext>,
    state: State,
}

pub fn create(params: Arc<SynthParams>) -> Option<EguiEditor<Gui>> {
    create_egui_editor(
        EguiEditorState::from_size(LogicalSize::new(WIDTH, HEIGHT), 1.0),
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_tile("RIP-ost"),
        Gui {
            params,
            context: None,
            state: State::new(Browser::new(presets::user_dir())),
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
        // Les thèmes clairs de RIP-ost passent aussi par là : egui ne doit pas suivre celui du bureau.
        egui_ctx.set_theme(egui::Theme::Dark);
        self.context = Some(context);
        self.state.voix.refresh();
        self.state.browser.refresh();
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        if let Some(context) = &self.context {
            draw(ui, &self.params, context, &mut self.state);
        }
    }
}

fn draw(ui: &mut Ui, params: &SynthParams, context: &GuiContext, state: &mut State) {
    // Une autre fenêtre du même hôte a pu changer le thème.
    let visuals = theme::current().visuals();
    ui.ctx().set_visuals(visuals.clone());
    *ui.visuals_mut() = visuals;
    let setter = &context.param_setter();
    let cx = &mut Cx {
        params,
        setter,
        state,
    };
    egui::CentralPanel::default().show(ui, |ui| {
        // L'éditeur garde un dessin non enregistré : il se ferme par ses propres boutons.
        if cx.state.tables.is_editing() {
            return tables::show(ui, cx);
        }
        cx.state.browser.ui(ui, context);
        ui.separator();
        ui.horizontal(|ui| {
            for (view, name) in VIEWS {
                if ui
                    .selectable_value(&mut cx.state.view, view, name)
                    .clicked()
                {
                    cx.state.message.clear();
                }
            }
            ui.label(&cx.state.message);
        });
        ui.separator();
        match cx.state.view {
            View::Voix => voix::show(ui, cx),
            View::Effets => effets::show(ui, cx),
            View::Modulation => modulation::show(ui, cx),
            View::Tables => tables::show(ui, cx),
            View::Reglages => reglages::show(ui, cx),
        }
    });
}

#[cfg(test)]
pub mod testing {
    use std::sync::Mutex;

    use egui::{Event, Key, Modifiers};
    use nice_plug::prelude::*;

    /// Hôte factice qui note les appels reçus.
    #[derive(Default)]
    pub struct Host(Mutex<Vec<&'static str>>);

    impl Host {
        pub fn take(&self) -> Vec<&'static str> {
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

    pub fn key(key: Key) -> Vec<Event> {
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
}

#[cfg(test)]
mod tests {
    use egui::{Key, RawInput};

    use super::testing::{Host, key};
    use super::*;
    use crate::dsp::FILTERS;
    use crate::wavetables::FileSlot;

    /// Affiche la fenêtre, puis avance de `tabs` éléments et valide.
    fn choose(tabs: usize) -> State {
        let (ctx, host) = (egui::Context::default(), Arc::new(Host::default()));
        let context = GuiContext::new(host.clone());
        let (p, mut state) = (SynthParams::default(), State::new(Browser::new(None)));
        let tabs = std::iter::repeat_n(key(Key::Tab), tabs);
        for events in [vec![]].into_iter().chain(tabs).chain([key(Key::Enter)]) {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                draw(ui, &p, &context, &mut state);
            });
            output.textures_delta.clear();
        }
        assert!(host.take().is_empty());
        state
    }

    #[test]
    fn les_vues_et_les_pages_se_choisissent_au_clavier() {
        // Cinq éléments dans la barre de presets.
        for (i, (view, _)) in VIEWS.into_iter().enumerate() {
            assert_eq!(choose(5 + i + 1).view, view);
        }
        let state = choose(5 + VIEWS.len() + 2);
        assert!(state.voix.page == voix::Page::SubNoise);
    }

    #[test]
    fn tout_tient_dans_la_fenetre() {
        let context = GuiContext::new(Arc::new(Host::default()));
        let p = SynthParams::default();
        for f in 1..FILTERS {
            voix::add_filter(&p, &context.param_setter(), f);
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
        let voices = voix::PAGES.map(|(page, name)| (View::Voix, page, name));
        let page = voix::Page::Oscillators;
        let views = VIEWS.map(|(view, name)| (view, page, name));
        let editor = (View::Tables, page, "Éditeur");
        for (view, page, name) in voices.into_iter().chain(views).chain([editor]) {
            let ctx = egui::Context::default();
            let mut state = State::new(Browser::new(None));
            state.view = view;
            state.voix.page = page;
            state.message = knob::FULL.into();
            if name == editor.2 {
                state.tables.open(0, &FileSlot::default());
            }
            let mut bottom = 0.0f32;
            for _ in 0..3 {
                let input = RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    draw(ui, &p, &context, &mut state);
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
}
