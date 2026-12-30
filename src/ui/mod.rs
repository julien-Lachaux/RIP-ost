//! Fenêtre du plugin : en-tête et vues. Chaque vue a son fichier et la même fonction `show(ui, cx)`.

mod controls;
mod effets;
mod footer;
mod knob;
mod modulation;
mod reglages;
mod tables;
mod voix;

use std::sync::Arc;
use std::time::Duration;

use egui::{
    CursorIcon, Event, EventFilter, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Key,
    Pos2, Rect, Role, Sense, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, ViewportCommand,
    WidgetInfo, pos2, vec2,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::baseview::{HandlerError, dpi::PhysicalSize};
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, NiceEguiApp, RepaintNotifier, create_egui_editor,
};

use crate::browser::Browser;
use crate::modulation::Source;
use crate::params::SynthParams;
use crate::{presets, theme};
use controls::{at_right, control, tab};
pub use controls::{focus_ring, menu_item, menu_row};
use footer::Look;

const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 820.0;
const HEADER: f32 = 56.0;
const FOOTER: f32 = 154.0;
/// Hauteur du logo dans l'en-tête.
const LOGO: f32 = 38.0;
/// Tailles extrêmes de la fenêtre, par rapport à 1280 × 820 pixels réels.
const ZOOM: (f32, f32) = (0.6, 2.0);
/// Temps laissé à l'hôte pour appliquer une taille demandée, en secondes.
const RESIZE_DELAY: f64 = 0.5;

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
    (View::Tables, "Tables"),
    (View::Effets, "Effets"),
    (View::Modulation, "Modulation"),
    (View::Reglages, "Réglages"),
];

/// Ce que la fenêtre retient entre deux images. Une vue y range son propre `State`, déclaré dans son fichier.
pub struct State {
    view: View,
    browser: Browser,
    /// Source choisie dans la barre du bas : les boutons rotatifs dosent alors ses liaisons.
    pub armed: Option<Source>,
    pub look: Option<Look>,
    resize: Resize,
    /// Message de la barre du bas, effacé quand un autre réglage ou une autre vue est choisi.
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
            armed: None,
            look: None,
            resize: Resize::default(),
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
    /// Mène à la vue Tables, réglée sur l'oscillateur `o`.
    pub fn open_tables(&mut self, o: usize) {
        self.state.view = View::Tables;
        self.state.message.clear();
        self.state.tables.edit(o);
    }
}

pub struct Gui {
    params: Arc<SynthParams>,
    context: Option<GuiContext>,
    state: State,
}

/// Garde OpenGL chargé jusqu'à la fin de l'hôte. Le pilote OpenGL sur Direct3D 12 de Mesa, que Windows sur ARM peut
/// utiliser, plante quand il est déchargé avec le plugin.
#[cfg(windows)]
fn keep_opengl_loaded() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: le nom est une chaîne C, et la bibliothèque n'est volontairement jamais libérée.
    ONCE.call_once(|| {
        unsafe { LoadLibraryA(c"opengl32.dll".as_ptr()) };
    });
}

pub fn create(params: Arc<SynthParams>) -> Option<EguiEditor<Gui>> {
    #[cfg(windows)]
    keep_opengl_loaded();
    create_egui_editor(
        // En pixels réels : l'hôte demande la taille avant que la fenêtre connaisse l'échelle de l'écran.
        // shortcut: sur un écran à 200 %, la fenêtre s'ouvre petite, à agrandir par le coin ; lire l'échelle avant l'ouverture si cela gêne.
        EguiEditorState::from_size(window_size(1.0), 1.0),
        RepaintNotifier::new(),
        EguiNiceSettings::new()
            .with_tile("RIP-ost")
            .with_resize_hint(resize_hint()),
        Gui {
            params,
            context: None,
            state: State::new(Browser::new(presets::user_dir())),
        },
    )
}

fn window_size(zoom: f32) -> PhysicalSize<u32> {
    PhysicalSize::new(
        (WIDTH * zoom).round() as u32,
        (HEIGHT * zoom).round() as u32,
    )
}

fn resize_hint() -> ResizeHint {
    ResizeHint {
        preserve_aspect_ratio: true,
        aspect_ratio_width: WIDTH as u32,
        aspect_ratio_height: HEIGHT as u32,
        ..ResizeHint::RESIZABLE
    }
    .with_min_max_physical_size(Some(window_size(ZOOM.0)), Some(window_size(ZOOM.1)))
}

impl NiceEguiApp for Gui {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        context: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), HandlerError> {
        // Les thèmes clairs de RIP-ost passent aussi par là : egui ne doit pas suivre celui du bureau.
        egui_ctx.set_theme(egui::Theme::Dark);
        dress(&egui_ctx);
        self.context = Some(context);
        // L'horloge d'egui repart de zéro à chaque ouverture.
        self.state.resize = Resize {
            restore: self.params.zoom.load(),
            ..Resize::default()
        };
        self.state.voix.refresh();
        self.state.browser.refresh();
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut nice_plug_egui::Frame) {
        if let Some(context) = &self.context {
            draw(ui, &self.params, context, &mut self.state);
        }
    }
}

/// Police de la maquette. Celles d'egui restent derrière, pour les signes qu'elle n'a pas.
fn dress(ctx: &egui::Context) {
    const MEDIUM: &[u8] = include_bytes!("../../fonts/BarlowSemiCondensed-Medium.ttf");
    const SEMI_BOLD: &[u8] = include_bytes!("../../fonts/BarlowSemiCondensed-SemiBold.ttf");
    let titles = FontFamily::Name("titres".into());
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (family, name, bytes) in [
        (FontFamily::Proportional, "Barlow Medium", MEDIUM),
        (titles.clone(), "Barlow SemiBold", SEMI_BOLD),
    ] {
        let data = FontData::from_static(bytes);
        fonts.font_data.insert(name.into(), data.into());
        let names = [name.to_owned()].into_iter().chain(fallback.clone());
        fonts.families.insert(family, names.collect());
    }
    let logo = FontData::from_static(include_bytes!("../../fonts/Logo.ttf")).tweak(FontTweak {
        // Les formes doivent rester calées entre elles.
        hinting: Some(false),
        ..Default::default()
    });
    fonts.font_data.insert("Logo".into(), logo.into());
    let family = FontFamily::Name("logo".into());
    fonts.families.insert(family, vec!["Logo".into()]);
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        style.text_styles.extend([
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Heading, FontId::new(19.0, titles.clone())),
        ]);
    });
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
    let theme = theme::current();
    // Tout se dessine pour cette taille : le coin de la fenêtre change le zoom.
    let window = Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT));
    ui.painter().rect_filled(ui.max_rect(), 0.0, theme.bg);
    // Échap ferme d'abord le navigateur de presets.
    let released = cx.state.armed.is_some() && !cx.state.browser.open;
    if released && ui.input(|i| i.key_pressed(Key::Escape)) {
        cx.state.armed = None;
        cx.state.message.clear();
    }
    let (top, rest) = window.split_top_bottom_at_y(HEADER);
    let (middle, bottom) = rest.split_top_bottom_at_y(HEIGHT - FOOTER);
    area(ui, top.shrink2(vec2(16.0, 0.0)), |ui| {
        header(ui, cx, context);
    });
    let view = middle.with_max_y(middle.bottom() - 12.0);
    area(ui, view.shrink2(vec2(16.0, 0.0)), |ui| show_view(ui, cx));
    ui.painter().rect_filled(bottom, 0.0, theme.pan);
    area(ui, bottom.shrink2(vec2(16.0, 12.0)), |ui| {
        footer::show(ui, cx);
    });
    resize_corner(ui, &mut cx.state.resize);
    if let Some(zoom) = cx.state.resize.chosen.take() {
        params.zoom.store(Some(zoom));
    }
}

fn area(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), add);
}

fn show_view(ui: &mut Ui, cx: &mut Cx) {
    match cx.state.view {
        View::Voix => voix::show(ui, cx),
        View::Effets => effets::show(ui, cx),
        View::Modulation => modulation::show(ui, cx),
        View::Tables => tables::show(ui, cx),
        View::Reglages => reglages::show(ui, cx),
    }
}

fn header(ui: &mut Ui, cx: &mut Cx, context: &GuiContext) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().interact_size.y = 32.0;
        logo(ui);
        ui.add_space(12.0);
        let State {
            browser, message, ..
        } = &mut *cx.state;
        browser.ui(ui, cx.params, context, message);
        ui.add_space(12.0);
        let mut choice = |ui: &mut Ui, (view, name)| {
            if tab(ui, cx.state.view == view, name).clicked() {
                cx.state.view = view;
                cx.state.message.clear();
            }
        };
        let (settings, views) = VIEWS.split_last().expect("cinq vues");
        for view in views {
            choice(ui, *view);
        }
        at_right(ui, |ui| {
            ui.spacing_mut().slider_width = 150.0;
            control(ui, cx.setter, "Gain", &cx.params.gain);
            choice(ui, *settings);
        });
    });
}

/// Logo, tiré de `assets/logo-clair.svg` : la police Logo a un glyphe par forme, de « a » à « f », tous de même origine.
fn logo(ui: &mut Ui) {
    let font = FontId::new(LOGO, FontFamily::Name("logo".into()));
    let mut at = None;
    for (shape, color) in ('a'..='f').zip(theme::current().logo()) {
        let galley = ui
            .painter()
            .layout_no_wrap(shape.into(), font.clone(), color);
        let at = *at.get_or_insert_with(|| {
            let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, "RIP-ost"));
            rect.min
        });
        ui.painter().galley(at, galley, color);
    }
}

/// Suivi du redimensionnement.
#[derive(Default)]
struct Resize {
    /// Zoom de l'image précédente.
    zoom: Option<f32>,
    /// Instant de la dernière demande.
    asked: Option<f64>,
    /// Zoom du projet, à redemander à l'ouverture. L'échelle de l'écran n'y entre pas : la fenêtre garde sa taille
    /// apparente sur un autre écran.
    /// shortcut: la taille de l'écran est inconnue ici ; la borner si une fenêtre dépasse d'un écran plus petit.
    restore: Option<f32>,
    /// Dernier zoom accepté par l'hôte.
    settled: Option<f32>,
    /// Zoom à garder dans le projet : changé depuis l'ouverture, et accepté.
    chosen: Option<f32>,
}

/// Coin de redimensionnement. La fenêtre garde ses proportions : tout son contenu grandit avec elle.
fn resize_corner(ui: &mut Ui, last: &mut Resize) {
    let corner = pos2(WIDTH, HEIGHT);
    let rect = Rect::from_min_max(corner - vec2(14.0, 14.0), corner);
    let id = ui.scope_id().with("taille");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let zoom = ui.ctx().zoom_factor();
    let now = ui.input(|i| i.time);
    let mut wanted = zoom;
    let mut restored = false;
    // egui ne convertit pas la position de la souris au nouveau zoom : elle date de l'image précédente.
    let moved = ui.input(|i| {
        i.events.iter().rev().find_map(|event| match event {
            Event::PointerMoved(at) => Some(*at),
            _ => None,
        })
    });
    if (response.dragged() || response.drag_stopped())
        && let Some(at) = moved
    {
        wanted = last.zoom.unwrap_or(zoom) * (at.x / WIDTH).max(at.y / HEIGHT);
    }
    if response.has_focus() {
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
        let presses = |key| ui.input(|i| i.num_presses(key)) as f32;
        let up = presses(Key::ArrowUp) + presses(Key::ArrowRight);
        wanted += 0.05 * (up - presses(Key::ArrowDown) - presses(Key::ArrowLeft));
    }
    if wanted != zoom {
        last.asked = Some(now);
    } else if ui.ctx().cumulative_frame_nr() == 0 {
        // À la première image, egui remplace la taille de la fenêtre par 10 000 points si un zoom était gardé. Il peut la
        // dessiner en plusieurs passes.
        ui.ctx().request_repaint();
    } else if let Some(saved) = last.restore.take() {
        (wanted, restored) = (saved, true);
        last.asked = Some(now);
        ui.ctx().request_repaint();
    } else if !response.dragged() && last.asked.is_none_or(|t| now - t >= RESIZE_DELAY) {
        // L'hôte a choisi une autre taille, ou refusé celle demandée : le contenu suit la fenêtre.
        let window = ui.ctx().content_rect();
        wanted = zoom * (window.width() / WIDTH).min(window.height() / HEIGHT);
        if (wanted - zoom).abs() <= 0.001 && last.settled != Some(zoom) {
            last.chosen = last.settled.replace(zoom).map(|_| zoom);
        }
    } else {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(RESIZE_DELAY));
    }
    // Le zoom d'egui s'ajoute à l'échelle de l'écran.
    let scale = ui.ctx().native_pixels_per_point().unwrap_or(1.0);
    let wanted = wanted.clamp(ZOOM.0 / scale, ZOOM.1 / scale);
    let changed = (wanted - zoom).abs() > 0.001;
    if changed {
        // Appliqué à l'image suivante.
        ui.ctx().set_zoom_factor(wanted);
    }
    // Le bon zoom ne garantit pas la bonne taille à l'ouverture : elle dépend de l'échelle de l'écran.
    let reopened = restored && !changed;
    if last.zoom.replace(zoom).is_some_and(|z| z != zoom) || reopened {
        // Sans cette taille, egui-baseview agrandit la fenêtre actuelle au lieu de viser 1280 × 820.
        let size = ViewportCommand::InnerSize(vec2(WIDTH, HEIGHT));
        ui.ctx().send_viewport_cmd(size);
    }
    let theme = theme::current();
    let painter = ui.painter();
    for d in [4.0, 8.0, 12.0] {
        let line = [corner - vec2(d, 2.0), corner - vec2(2.0, d)];
        painter.line_segment(line, Stroke::new(1.5, theme.mut_));
    }
    if response.has_focus() {
        let stroke = Stroke::new(2.0, theme.ink);
        painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
    }
    response.widget_info(|| WidgetInfo::slider(true, zoom.into(), "Taille de la fenêtre"));
    response.on_hover_cursor(CursorIcon::ResizeNwSe);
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
    use crate::modulation::links;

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
    fn les_vues_se_choisissent_au_clavier() {
        // Cinq éléments dans la barre de presets, puis les vues, le curseur et la saisie du gain, et Réglages.
        for (i, (view, _)) in VIEWS.into_iter().enumerate() {
            let gain = if view == View::Reglages { 2 } else { 0 };
            assert_eq!(choose(5 + i + gain + 1).view, view);
        }
    }

    #[test]
    fn le_contenu_suit_la_taille_choisie_par_l_hote() {
        let ctx = egui::Context::default();
        let mut last = Resize::default();
        let frame = |time: f64, size: egui::Vec2, last: &mut Resize| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size / ctx.zoom_factor())),
                time: Some(time),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| resize_corner(ui, last));
            output.textures_delta.clear();
            ctx.zoom_factor()
        };
        let big = vec2(WIDTH, HEIGHT) * 1.5;
        for i in 0..4 {
            frame(f64::from(i), big, &mut last);
        }
        let zoom = frame(4.0, big, &mut last);
        assert!((zoom - 1.5).abs() < 0.002, "{zoom}");
        // Une taille vient d'être demandée : l'ancienne ne doit pas l'annuler.
        last.asked = Some(5.0);
        assert_eq!(frame(5.2, vec2(WIDTH, HEIGHT), &mut last), zoom);
        frame(5.6, vec2(WIDTH, HEIGHT), &mut last);
        let zoom = frame(5.7, vec2(WIDTH, HEIGHT), &mut last);
        assert!((zoom - 1.0).abs() < 0.002, "{zoom}");
    }

    #[test]
    fn tout_tient_quelle_que_soit_l_echelle_de_l_ecran() {
        for scale in [1.0, 115.0 / 96.0, 1.5, 2.0, 3.0] {
            let ctx = egui::Context::default();
            let mut last = Resize::default();
            let mut content = Rect::NOTHING;
            for time in 0..4 {
                let mut input = RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Pos2::ZERO,
                        vec2(WIDTH, HEIGHT) / (scale * ctx.zoom_factor()),
                    )),
                    time: Some(f64::from(time)),
                    ..Default::default()
                };
                let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
                viewport.native_pixels_per_point = Some(scale);
                let mut output = ctx.run_ui(input, |ui| {
                    resize_corner(ui, &mut last);
                    content = ui.ctx().content_rect();
                });
                output.textures_delta.clear();
            }
            assert!((content.width() - WIDTH).abs() < 2.0, "{scale} : {content}");
            assert!(
                (content.height() - HEIGHT).abs() < 2.0,
                "{scale} : {content}"
            );
        }
    }

    #[test]
    fn rouvrir_la_fenetre_garde_sa_taille() {
        let ctx = egui::Context::default();
        ctx.set_zoom_factor(0.8);
        let mut last = Resize::default();
        for time in 0..3 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
                time: Some(f64::from(time)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                resize_corner(ui, &mut last);
                ui.ctx().request_discard("deuxième passe");
            });
            output.textures_delta.clear();
            assert_eq!(ctx.zoom_factor(), 0.8, "image {time}");
        }
    }

    #[test]
    fn la_vraie_fenetre_rouverte_a_120_pour_cent_ne_grandit_pas() {
        const SCALE: f32 = 1.2;
        let context = GuiContext::new(Arc::new(Host::default()));
        let p = SynthParams::default();
        // nice-plug garde le zoom de l'ouverture précédente, qui remplit ici 1280 × 820 pixels.
        let zoom = 1.0 / SCALE;
        let ctx = egui::Context::default();
        ctx.set_zoom_factor(zoom);
        dress(&ctx);
        let mut state = State::new(Browser::new(None));
        for time in 0..10 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
                time: Some(0.1 * f64::from(time)),
                ..Default::default()
            };
            let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            viewport.native_pixels_per_point = Some(SCALE);
            let mut output = ctx.run_ui(input, |ui| draw(ui, &p, &context, &mut state));
            output.textures_delta.clear();
            assert!((ctx.zoom_factor() - zoom).abs() < 0.002, "image {time}");
        }
    }

    /// Ouvre la fenêtre, puis rend le zoom et ce que le projet doit garder. `host` décide des pixels réels selon ceux
    /// demandés.
    fn open(
        restore: Option<f32>,
        scale: f32,
        host: impl Fn(egui::Vec2) -> egui::Vec2,
    ) -> (f32, Resize, Rect) {
        let ctx = egui::Context::default();
        let mut last = Resize {
            restore,
            ..Resize::default()
        };
        let mut pixels = vec2(WIDTH, HEIGHT);
        let mut content = Rect::NOTHING;
        for time in 0..20 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    pixels / (scale * ctx.zoom_factor()),
                )),
                time: Some(0.1 * f64::from(time)),
                ..Default::default()
            };
            let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            viewport.native_pixels_per_point = Some(scale);
            let mut output = ctx.run_ui(input, |ui| {
                resize_corner(ui, &mut last);
                content = ui.ctx().content_rect();
            });
            output.textures_delta.clear();
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            for command in commands {
                if let ViewportCommand::InnerSize(size) = command {
                    pixels = host(*size * scale * ctx.zoom_factor());
                }
            }
        }
        (ctx.zoom_factor(), last, content)
    }

    #[test]
    fn un_projet_retrouve_sa_taille_sur_tout_ecran_sans_etre_coupe() {
        for scale in [1.0, 115.0 / 96.0, 1.5, 2.0, 3.0] {
            for saved in [0.5, 0.8, 1.3, 2.0, f32::INFINITY, -1.0] {
                let (zoom, last, content) = open(Some(saved), scale, |asked| asked);
                let expected = saved.clamp(ZOOM.0 / scale, ZOOM.1 / scale);
                let name = format!("{saved} à l'échelle {scale}");
                assert!((zoom - expected).abs() < 0.002, "{name} : {zoom}");
                assert!((content.width() - WIDTH).abs() < 3.0, "{name} : {content}");
                assert!(
                    (content.height() - HEIGHT).abs() < 3.0,
                    "{name} : {content}"
                );
                assert_eq!(last.chosen, None, "{name}");
            }
        }
    }

    #[test]
    fn une_taille_refusee_par_l_hote_ne_remplace_pas_celle_du_projet() {
        let (zoom, last, content) = open(Some(1.5), 1.0, |_| vec2(WIDTH, HEIGHT));
        assert!((zoom - 1.0).abs() < 0.002, "{zoom}");
        assert!((content.width() - WIDTH).abs() < 3.0, "{content}");
        assert_eq!(last.chosen, None);
    }

    #[test]
    fn une_taille_changee_apres_l_ouverture_est_gardee() {
        let ctx = egui::Context::default();
        let mut last = Resize::default();
        let mut pixels = vec2(WIDTH, HEIGHT);
        for time in 0..12 {
            if time == 6 {
                assert_eq!(
                    last.chosen, None,
                    "la taille d'ouverture n'est pas un choix"
                );
                pixels *= 1.25;
            }
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, pixels / ctx.zoom_factor())),
                time: Some(f64::from(time)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| resize_corner(ui, &mut last));
            output.textures_delta.clear();
        }
        let chosen = last.chosen.unwrap();
        assert!((chosen - 1.25).abs() < 0.002, "{chosen}");
    }

    #[test]
    fn le_coin_suit_la_souris_meme_si_l_hote_tarde() {
        let ctx = egui::Context::default();
        let mut last = Resize::default();
        let mut time = 0.0;
        let mut frame = |events: Vec<Event>| {
            time += 0.02;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| resize_corner(ui, &mut last));
            output.textures_delta.clear();
            ctx.zoom_factor()
        };
        let corner = pos2(WIDTH - 5.0, HEIGHT - 5.0);
        let press = Event::PointerButton {
            pos: corner,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        };
        frame(vec![]);
        frame(vec![Event::PointerMoved(corner)]);
        frame(vec![press]);
        // Positions en pixels, converties au zoom de l'image précédente comme le fait egui-baseview.
        let mut zoom = 1.0;
        for x in [1300.0, 1340.0, 1408.0] {
            let at = pos2(x / zoom, x * HEIGHT / WIDTH / zoom);
            zoom = frame(vec![Event::PointerMoved(at)]);
        }
        for _ in 0..5 {
            zoom = frame(vec![]);
        }
        assert!((zoom - 1.1).abs() < 0.002, "{zoom}");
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
        for (view, name) in VIEWS {
            let ctx = egui::Context::default();
            dress(&ctx);
            let mut state = State::new(Browser::new(None));
            state.view = view;
            state.message = knob::FULL.into();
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
                        // La barre du bas commence sous la vue.
                        if rect.top() < HEIGHT - FOOTER {
                            bottom = bottom.max(rect.bottom());
                        }
                        assert!(rect.bottom() <= HEIGHT, "{name} : {rect}");
                        assert!(rect.right() <= WIDTH, "{} {rect}", text.galley.text());
                    }
                }
            }
            assert!(bottom <= HEIGHT - FOOTER - 12.0, "{name} : {bottom}");
        }
    }

    #[test]
    fn des_pointes_signalent_les_filtres_caches() {
        let context = GuiContext::new(Arc::new(Host::default()));
        let p = SynthParams::default();
        // Traits en pointe, hauts de 10, dans la ligne des numéros de filtre.
        let tips = |count: usize| {
            for f in 1..count {
                voix::add_filter(&p, &context.param_setter(), f);
            }
            let ctx = egui::Context::default();
            dress(&ctx);
            let mut state = State::new(Browser::new(None));
            let mut shapes = Vec::new();
            for _ in 0..3 {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| draw(ui, &p, &context, &mut state));
                output.textures_delta.clear();
                shapes = output.shapes;
            }
            let row = Rect::from_min_max(pos2(1000.0, HEADER), pos2(WIDTH, HEADER + 44.0));
            let tip = |s: &&egui::epaint::ClippedShape| match &s.shape {
                egui::Shape::Path(path) => {
                    path.points.len() == 3 && path.points.iter().all(|p| row.contains(*p))
                }
                _ => false,
            };
            shapes.iter().filter(tip).count()
        };
        assert_eq!(tips(3), 0);
        // Le premier filtre est affiché : les autres sont à droite.
        assert_eq!(tips(FILTERS), 1);
    }

    /// Couleur unie dessinée en dernier sous le point `at`, avant la forme `before`.
    fn ground(shapes: &[egui::epaint::ClippedShape], before: usize, at: Pos2) -> egui::Color32 {
        let filled = shapes[..before].iter().rev().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill.a() == 255 && r.rect.contains(at) => Some(r.fill),
            _ => None,
        });
        filled.unwrap_or(theme::current().bg)
    }

    #[test]
    fn tout_s_atteint_au_clavier_avec_un_nom_et_un_contour_visible() {
        let context = GuiContext::new(Arc::new(Host::default()));
        let setter = &context.param_setter();
        let p = SynthParams::default();
        for f in 1..FILTERS {
            voix::add_filter(&p, setter, f);
        }
        for kind in crate::effects::Kind::ALL {
            crate::effects_edit::add(&p.effects, setter, 1, kind);
        }
        for dest in crate::modulation::links::dests([true; FILTERS], [true; crate::effects::COPIES])
            .take(16)
        {
            links::connect(&p.modulation.routes, setter, Source::Lfo1, dest, 0.2);
        }
        let mut faults = Vec::new();
        // Éléments des vues : le navigateur, essayé en dernier, les bloque.
        let mut behind = Vec::new();
        let views = VIEWS.map(|(view, name)| (view, name, false));
        let browser = (View::Voix, "Navigateur de presets", true);
        for (view, view_name, open) in views.into_iter().chain([browser]) {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            dress(&ctx);
            let mut state = State::new(Browser::new(None));
            state.view = view;
            state.browser.open = open;
            let mut time = 0.0;
            let mut frame = |events| {
                // Le défilement est animé.
                time += 0.1;
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
                    time: Some(time),
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| draw(ui, &p, &context, &mut state));
                output.textures_delta.clear();
                output
            };
            frame(vec![]);
            let mut seen = Vec::new();
            loop {
                frame(key(Key::Tab));
                for _ in 0..8 {
                    frame(vec![]);
                }
                let output = frame(vec![]);
                let tree = output.platform_output.accesskit_update.unwrap();
                if seen.contains(&tree.focus) {
                    break;
                }
                seen.push(tree.focus);
                let node = &tree
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == tree.focus)
                    .unwrap()
                    .1;
                let label = |id: &egui::accesskit::NodeId| {
                    let (_, node) = tree.nodes.iter().find(|(other, _)| other == id)?;
                    node.label().or(node.value()).map(str::to_owned)
                };
                let name = node.label().map(str::to_owned);
                let name = name.or_else(|| label(node.labelled_by().first()?));
                let name = format!(
                    "{view_name} : {:?} {}",
                    node.role(),
                    name.unwrap_or_default()
                );
                if name.ends_with(' ') {
                    faults.push(format!("{name}sans nom"));
                }
                let b = node.bounds().unwrap();
                let rect = Rect::from_min_max(
                    pos2(b.x0 as f32, b.y0 as f32),
                    pos2(b.x1 as f32, b.y1 as f32),
                );
                let ring = output.shapes.iter().enumerate().any(|(i, s)| {
                    let egui::Shape::Rect(r) = &s.shape else {
                        return false;
                    };
                    let around = rect.expand(7.0).contains_rect(r.rect)
                        && r.rect.expand(7.0).contains_rect(rect);
                    // Une source coupée s'estompe, son contour aussi.
                    let clear = |ground: egui::Color32| {
                        theme::contrast(ground.blend(r.stroke.color), ground) >= 3.0
                    };
                    // De part et d'autre du trait.
                    let (left, right) = match r.stroke_kind {
                        StrokeKind::Inside => (1.0, r.stroke.width + 1.0),
                        StrokeKind::Middle => (2.0, 2.0),
                        StrokeKind::Outside => (r.stroke.width + 1.0, 1.0),
                    };
                    let edge = r.rect.left_center();
                    let outside = ground(&output.shapes, i, edge - vec2(left, 0.0));
                    let inside = match r.fill.a() {
                        255 => r.fill,
                        _ => ground(&output.shapes, i, edge + vec2(right, 0.0)),
                    };
                    around
                        && s.clip_rect.expand(1.0).contains_rect(rect)
                        && r.stroke.width >= 1.5
                        && clear(outside)
                        && clear(inside)
                });
                if !ring {
                    faults.push(format!("{name} : contour invisible, {rect}"));
                }
            }
            let output = frame(vec![]);
            for (id, node) in output.platform_output.accesskit_update.unwrap().nodes {
                let reachable = node.supports_action(egui::accesskit::Action::Focus);
                let blocked = open && behind.contains(&id);
                if reachable && !node.is_disabled() && !blocked && !seen.contains(&id) {
                    faults.push(format!("{view_name} : {:?} jamais atteint", node.label()));
                }
                if blocked && seen.contains(&id) {
                    faults.push(format!("{view_name} : {:?} derrière", node.label()));
                }
            }
            behind.extend(seen);
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }
}
