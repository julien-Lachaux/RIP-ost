//! Vue Voix : les six sources à gauche, celle qui est choisie au milieu, puis le filtre, le LFO et l'enveloppe affichés.

use std::sync::LazyLock;
use std::time::Duration;

use egui::{
    Button, Color32, ComboBox, CursorIcon, FontFamily, FontId, Label, Painter, Pos2, Rect,
    Response, RichText, Role, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{
    CELL, Card, Edge, STRONG, at_right, cell, focus_ring, heading, lit, menu_item, outlined,
    panel_at, power, screen, segments, send, set, text,
};
use super::knob::{Knob, live};
use super::{footer, screens, waves};
use crate::banks::{self, BANKS};
use crate::curves::{self, Point};
use crate::dsp::{FILTERS, NOISES, OSCS, SOURCES, Wavetable};
use crate::effects_edit;
use crate::file_dialog::FileDialog;
use crate::filter::FilterType;
use crate::modulation::lfo::Sync;
use crate::modulation::{Dest, LFOS, Source, links};
use crate::noise::{NoiseKind, Sample};
use crate::params::{FilterChoice, NoiseParams, SynthParams, VolumeParams};
use crate::theme;
use crate::warp::WarpMode;
use crate::wavetables::{self, UserFile};

pub const SOURCE_NAMES: [&str; SOURCES] = ["Osc 1", "Osc 2", "Osc 3", "Sub", "Bruit 1", "Bruit 2"];
/// Rang du sub et du premier bruit parmi les sources.
const SUB: usize = OSCS;
const NOISE: usize = OSCS + 1;

const LINE: f32 = 32.0;
/// Case d'un réglage de la source, puis d'un des trois panneaux de droite.
const WIDE: f32 = 100.0;
const NARROW: f32 = 80.0;
/// Menus de la table, puis de la chaîne et du filtre.
const LONG_MENU: f32 = 286.0;
const SHORT_MENU: f32 = 92.0;

#[derive(Default)]
pub struct State {
    /// Source réglée, dans l'ordre de `SOURCE_NAMES`.
    pub source: usize,
    /// Fichiers WAV de l'utilisateur, relus à chaque ouverture d'un menu.
    wavetables: Vec<String>,
    samples: Vec<String>,
    dialogs: [FileDialog; NOISES],
    /// Filtre affiché.
    filter: usize,
}

impl State {
    /// Relit les dossiers de l'utilisateur.
    pub fn refresh(&mut self) {
        self.wavetables = wavetables::list::<Wavetable>();
        self.samples = wavetables::list::<Sample>();
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    for n in 0..NOISES {
        receive(cx, n);
    }
    // L'enveloppe des filtres se règle avec le filtre : cette vue montre les trois autres.
    if cx.state.modulation.env == 1 {
        cx.state.modulation.env = 0;
    }
    let view = ui.available_rect_before_wrap();
    let at =
        |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(view.min + vec2(x, y), vec2(w, h));
    for s in 0..SOURCES {
        card(ui, cx, s, Card::place(view, s));
    }
    let s = cx.state.voix.source;
    let f = shown_filter(cx);

    screen(ui, at(184.0, 0.0, 1100.0, 204.0));
    source_screen(ui, cx, s, at(184.0, 0.0, 524.0, 204.0));
    for x in [710.0, 902.0, 1094.0] {
        let gap = at(x, 0.0, 4.0, 204.0);
        ui.painter().rect_filled(gap, 0.0, theme::current().bg);
    }
    filter_screen(ui, cx, f, at(718.0, 0.0, 180.0, 198.0));
    let titles = [
        format!("LFO {}", cx.state.modulation.lfo + 1),
        format!("Enveloppe {}", number(cx.state.modulation.env)),
    ];
    for (title, x) in titles.iter().zip([918.0, 1110.0]) {
        inside(ui, at(x, 8.0, 172.0, LINE), |ui| {
            heading(ui, title, 23.0);
        });
    }
    screens::lfo(ui, cx, at(910.0, 58.0, 180.0, 140.0));
    screens::envelope(ui, cx, at(1102.0, 58.0, 178.0, 140.0));

    panel(ui, at(184.0, 212.0, 524.0, 378.0), |ui| match s {
        SUB => sub(ui, cx),
        s if s < OSCS => oscillator(ui, cx, s),
        s => noise(ui, cx, s - NOISE),
    });
    panel(ui, at(716.0, 212.0, 184.0, 378.0), |ui| filter(ui, cx, f));
    panel(ui, at(908.0, 212.0, 184.0, 378.0), |ui| lfo(ui, cx));
    panel(ui, at(1100.0, 212.0, 184.0, 378.0), |ui| envelope(ui, cx));
    // Un fichier finit de se charger hors de la fenêtre, et l'hôte peut appliquer un réglage après l'image en cours.
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}

fn panel(ui: &mut Ui, rect: Rect, content: impl FnOnce(&mut Ui)) {
    panel_at(ui, rect, Edge::Accent, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.spacing_mut().interact_size.y = LINE;
        content(ui);
    });
}

/// Contrôles sur une ligne, dans `rect`.
fn inside(ui: &mut Ui, rect: Rect, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let builder = UiBuilder::new().max_rect(rect).layout(layout);
    content(&mut ui.new_child(builder));
}

/// Rangée de cases hautes de `CELL`.
fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), CELL);
    let (_, rect) = ui.allocate_space(size);
    let layout = egui::Layout::left_to_right(egui::Align::Min);
    let builder = UiBuilder::new().max_rect(rect).layout(layout);
    content(&mut ui.new_child(builder));
}

/// Une source coupée s'estompe, mais reste réglable.
fn dimmed(ui: &mut Ui, on: bool, content: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.multiply_opacity(if on { 1.0 } else { 0.7 });
        content(ui);
    });
}

/// Bouton de 32 de côté dont le dessin est donné dans un carré de 16.
fn icon_button(ui: &mut Ui, name: &str, enabled: bool, strokes: &[&[[f32; 2]]]) -> Response {
    let button = Button::new("")
        .min_size(Vec2::splat(LINE))
        .fill(theme::current().ctl);
    let response = ui.add_enabled(enabled, button).on_hover_text(name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    focus_ring(ui, &response);
    let mut color = theme::current().ink;
    if !enabled {
        color = color.gamma_multiply(0.4);
    }
    picture(ui.painter(), response.rect.center(), color, strokes);
    response
}

/// Bouton avec un dessin suivi d'un texte. `name` est lu à voix haute.
fn labelled_button(
    ui: &mut Ui,
    text: &str,
    name: &str,
    enabled: bool,
    stroke: &[[f32; 2]],
) -> bool {
    let color = theme::current().ink;
    let font = FontId::proportional(14.0);
    let galley = ui.painter().layout_no_wrap(text.into(), font, color);
    let button = Button::new("").fill(theme::current().ctl);
    let size = vec2(galley.size().x + 46.0, LINE);
    let response = ui.add_enabled(enabled, button.min_size(size));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    focus_ring(ui, &response);
    let color = if enabled {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    let left = response.rect.left_center();
    picture(ui.painter(), left + vec2(20.0, 0.0), color, &[stroke]);
    let at = left + vec2(34.0, -galley.size().y / 2.0);
    ui.painter()
        .galley_with_override_text_color(at, galley, color);
    response.clicked()
}

fn picture(painter: &Painter, center: Pos2, color: Color32, strokes: &[&[[f32; 2]]]) {
    let corner = center - Vec2::splat(8.0);
    for stroke in strokes {
        let points = stroke.iter().map(|&[x, y]| corner + vec2(x, y)).collect();
        painter.line(points, Stroke::new(1.8, color));
    }
}

/// Petit bouton à état. `name` est lu à voix haute.
fn small(ui: &mut Ui, size: Vec2, text: &str, name: &str, on: bool) -> bool {
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = Vec2::ZERO;
            ui.spacing_mut().interact_size.y = size.y;
            let button = outlined(on, Button::selectable(on, text));
            lit(ui, on, |ui| ui.add_sized(size, button))
        })
        .inner;
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    focus_ring(ui, &response);
    response.clicked()
}

/// Réglage Oui ou Non.
fn yes_no(ui: &mut Ui, setter: &ParamSetter, name: &str, param: &BoolParam) {
    let on = param.value();
    let text = if on { "Oui" } else { "Non" };
    if small(ui, vec2(72.0, LINE), text, name, on) {
        set(setter, param, !on);
    }
}

/// Menu déroulant. Le contenu suit `menu_item`.
fn menu(
    ui: &mut Ui,
    name: &str,
    width: f32,
    selected: &str,
    content: impl FnOnce(&mut Ui),
) -> Response {
    let response = ComboBox::from_id_salt(name)
        .width(width)
        .truncate()
        .height(320.0)
        .selected_text(selected)
        .show_ui(ui, content)
        .response;
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
        info.current_text_value = Some(selected.into());
        info
    });
    response
}

/// Choix parmi les valeurs d'un réglage.
fn enum_menu<T: Enum + PartialEq + Copy + 'static>(
    ui: &mut Ui,
    setter: &ParamSetter,
    name: &str,
    param: &EnumParam<T>,
    width: f32,
) {
    let text = |i: usize| T::variants()[i];
    let current = param.value().to_index();
    menu(ui, name, width, text(current), |ui| {
        for i in 0..T::variants().len() {
            if menu_item(ui, i == current, text(i)) {
                set(setter, param, T::from_index(i));
            }
        }
    });
}

/// Le même, serré pour les trois panneaux de droite.
fn small_menu<T: Enum + PartialEq + Copy + 'static>(
    ui: &mut Ui,
    setter: &ParamSetter,
    name: &str,
    param: &EnumParam<T>,
    width: f32,
) {
    ui.scope(|ui| {
        let spacing = ui.spacing_mut();
        spacing.button_padding.x = 5.0;
        spacing.icon_width = 9.0;
        spacing.icon_spacing = 2.0;
        let font = FontId::proportional(13.0);
        ui.style_mut().override_font_id = Some(font);
        enum_menu(ui, setter, name, param, width);
    });
}

fn place(rect: Rect, [x, y]: Point) -> Pos2 {
    rect.min + rect.size() * vec2(x, y)
}

/// Place du pointeur dans l'afficheur pendant un glisser, chaque coordonnée allant de 0 à 1 dans le cadre.
fn pointer(response: &Response) -> Option<Point> {
    let p = response.interact_pointer_pos()? - response.rect.min;
    Some([p.x / response.rect.width(), p.y / response.rect.height()])
}

fn table_name(params: &SynthParams, o: usize) -> String {
    match params.osc[o].wavetable.name() {
        Some(file) => banks::find(&file).map_or(file, |(table, _)| table.name.into()),
        None => "Intégrée".into(),
    }
}

fn sample_name(noise: &NoiseParams) -> String {
    let kind = noise.kind.value();
    if kind != NoiseKind::Sample {
        return NoiseKind::variants()[kind.to_index()].into();
    }
    match noise.sample.name() {
        Some(file) => file.strip_suffix(".wav").unwrap_or(&file).into(),
        None => "Aucun sample".into(),
    }
}

fn level_dest(s: usize) -> Dest {
    match s {
        SUB => Dest::SubLevel,
        s if s < OSCS => Dest::Osc1Level.nth(s),
        s => Dest::Noise1Level.nth(s - NOISE),
    }
}

/// Carte d'une source : son nom, sa forme et son niveau.
fn card(ui: &mut Ui, cx: &mut Cx, s: usize, rect: Rect) {
    let theme = theme::current();
    let source = &cx.params.sources()[s];
    let selected = cx.state.voix.source == s;
    let level = source.level.unmodulated_normalized_value();
    let card = Card {
        name: SOURCE_NAMES[s],
        on: source.on.value(),
        selected: Some(selected),
        detail: &format!("niveau {}", text(source.level, level)),
    };
    let response = card.show(ui, rect, |ui| {
        let inner = ui.max_rect();
        let corner = inner.right_top() + vec2(-64.0, 5.0);
        let shape = Rect::from_min_size(corner, vec2(64.0, 48.0));
        source_shape(&screen(ui, shape), shape, cx, s, false);
        let bar = inner
            .with_min_y(inner.bottom() - 8.0)
            .with_max_y(inner.bottom() - 2.0);
        let rail = if selected { theme.dim } else { theme.trk };
        ui.painter().rect_filled(bar, 1.0, rail);
        let shown = live(cx, source.level, level_dest(s));
        let full = bar.with_max_x(bar.left() + shown * bar.width());
        ui.painter().rect_filled(full, 1.0, card.ink());
    });
    if response.clicked() {
        cx.state.voix.source = s;
        cx.state.message.clear();
    }
}

/// Forme de la source `s` : tranches de la table, onde du sub ou barres du bruit. `large` sur l'écran, fine sur sa carte.
fn source_shape(painter: &Painter, rect: Rect, cx: &Cx, s: usize, large: bool) {
    let (p, theme) = (cx.params, theme::current());
    let on = p.sources()[s].on.value();
    let color = if on { theme.line } else { theme.mut_ };
    let failure = |error: &str| {
        if large {
            failure(painter, rect, error);
        }
    };
    if s < OSCS {
        let osc = &p.osc[s];
        if let Some(error) = osc.wavetable.error() {
            return failure(&error);
        }
        let position = live(cx, &osc.position, Dest::Osc1Position.nth(s));
        let (slices, widths) = if large {
            (18, [1.6, 4.5])
        } else {
            (7, [1.0, 2.0])
        };
        waves::stack(painter, rect, p, s, position, slices, widths);
    } else if s == SUB {
        let points = if large { 292 } else { 64 };
        let wave = curves::sub(p.sub.wave.value(), p.sub.phase.value(), points);
        let line: Vec<_> = wave.into_iter().map(|at| place(rect, at)).collect();
        if large && on {
            waves::fill(painter, &line, rect.center().y, theme.acc);
        }
        let width = if large { 4.5 } else { 2.0 };
        painter.line(line, Stroke::new(width, color));
    } else {
        let noise = &p.noise[s - NOISE];
        if noise.kind.value() == NoiseKind::Sample
            && let Some(error) = noise.sample.error()
        {
            return failure(&error);
        }
        bars(painter, rect, noise, on);
    }
}

/// Barres du bruit ou du sample, aux couleurs du drapeau.
fn bars(painter: &Painter, rect: Rect, noise: &NoiseParams, on: bool) {
    static BUILT_IN: LazyLock<[[f32; curves::BARS]; 3]> =
        LazyLock::new(|| [NoiseKind::White, NoiseKind::Pink, NoiseKind::Brown].map(curves::noise));
    let kind = noise.kind.value();
    let sample;
    let heights: Vec<f32> = if kind != NoiseKind::Sample {
        BUILT_IN[kind.to_index()].to_vec()
    } else {
        sample = noise.sample.bars();
        let frames = sample.iter().flat_map(|s| s.frames.iter());
        frames.map(|&[b, _]| b).collect()
    };
    let theme = theme::current();
    // Sur une carte, une barre sur quatre.
    let step = if rect.width() < 100.0 { 4 } else { 1 };
    let count = curves::BARS / step;
    for (i, &height) in heights.iter().step_by(step).enumerate() {
        let x = (i as f32 + 0.5) / count as f32;
        let y = (height * 0.44).max(0.011);
        let points = [[x, 0.5 - y], [x, 0.5 + y]].map(|p| place(rect, p));
        let color = if on {
            theme.stripe(i, count)
        } else {
            theme.trk
        };
        let width = 0.6 * rect.width() / count as f32;
        painter.line_segment(points, Stroke::new(width, color));
    }
}

/// Message d'erreur à la place d'une courbe.
fn failure(painter: &Painter, rect: Rect, error: &str) {
    let text = format!("Échec : {error}");
    let color = theme::current().line;
    let galley = painter.layout(text, FontId::proportional(14.0), color, rect.width() - 32.0);
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// Écran de la source choisie. Le glisser double toujours un bouton rotatif, qui sert au clavier.
fn source_screen(ui: &mut Ui, cx: &mut Cx, s: usize, rect: Rect) {
    let (p, setter, theme) = (cx.params, cx.setter, theme::current());
    let shape = rect
        .with_min_y(rect.top() + 28.0)
        .with_max_y(rect.bottom() - 2.0);
    let painter = ui.painter().with_clip_rect(shape.intersect(ui.clip_rect()));
    let name = SOURCE_NAMES[s];
    let what = match s {
        SUB => p.sub.wave.to_string(),
        s if s < OSCS => table_name(p, s),
        s => sample_name(&p.noise[s - NOISE]),
    };
    // Une place différente par source : un geste ne passe pas de l'une à l'autre.
    let id = ui.scope_id().with(("écran", s));
    if s < OSCS {
        let position = &p.osc[s].position;
        let response = ui.interact(shape, id, Sense::DRAG);
        let label = format!("{name}, trames de la table, position {position}");
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
        source_shape(&painter, shape, cx, s, true);
        // La trame suit le pointeur : elle monte avec la position.
        let current = position.unmodulated_normalized_value();
        let y = pointer(&response).map_or(current, |[_, y]| 1.0 - (y - 0.1) / 0.8);
        send(setter, position, &response, Some(y.clamp(0.0, 1.0)));
        response.on_hover_cursor(CursorIcon::ResizeVertical);
    } else if s == SUB {
        painter.hline(shape.x_range(), shape.center().y, (1.0, theme.grid));
        source_shape(&painter, shape.shrink2(vec2(0.0, 8.0)), cx, s, true);
    } else {
        let start = &p.noise[s - NOISE].start;
        let bars = Rect::from_min_max(shape.min + vec2(16.0, 20.0), shape.max - vec2(16.0, 12.0));
        let response = ui.interact(bars, id, Sense::DRAG);
        let label = format!("{name}, aperçu, début à {start}");
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
        source_shape(&painter, bars, cx, s, true);
        let current = start.unmodulated_normalized_value();
        let x = place(bars, [current, 0.0]).x;
        painter.vline(x, bars.y_range(), Stroke::new(3.5, theme.line));
        let to = pointer(&response).map_or(current, |[x, _]| x);
        send(setter, start, &response, Some(to.clamp(0.0, 1.0)));
        response.on_hover_cursor(CursorIcon::ResizeHorizontal);
    }

    let line = Rect::from_min_size(rect.min + vec2(14.0, 8.0), vec2(rect.width() - 28.0, 36.0));
    inside(ui, line, |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        heading(ui, name, 32.0);
        let button = if s == SUB { 0.0 } else { 160.0 };
        let font = FontId::new(17.0, FontFamily::Name(STRONG.into()));
        let label = Label::new(RichText::new(what).font(font).color(theme.ink)).truncate();
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width() - button);
            ui.add(label);
        });
        if s < OSCS {
            const PENCIL: [[f32; 2]; 6] = [
                [2.5, 13.5],
                [3.3, 10.2],
                [10.8, 2.7],
                [13.3, 5.2],
                [5.8, 12.7],
                [2.5, 13.5],
            ];
            let label = format!("Modifier la table de l'{}", name.to_lowercase());
            at_right(ui, |ui| {
                if labelled_button(ui, "Modifier la table", &label, true, &PENCIL) {
                    cx.open_tables(s);
                }
            });
        } else if s >= NOISE {
            const FOLDER: [[f32; 2]; 7] = [
                [1.5, 13.0],
                [1.5, 3.0],
                [6.0, 3.0],
                [7.5, 5.0],
                [14.5, 5.0],
                [14.5, 13.0],
                [1.5, 13.0],
            ];
            let label = format!("Charger un fichier WAV dans {}", name.to_lowercase());
            let dialog = &mut cx.state.voix.dialogs[s - NOISE];
            at_right(ui, |ui| {
                if labelled_button(ui, "Charger un WAV", &label, !dialog.is_open(), &FOLDER) {
                    dialog.open::<Sample>();
                }
            });
        }
    });
}

/// Marche ou arrêt de la source `s`.
fn power_cell(ui: &mut Ui, cx: &Cx, s: usize) {
    let param = cx.params.sources()[s].on;
    let on = param.value();
    let label = if on { "Marche" } else { "Arrêt" };
    cell(ui, WIDE, label, |ui| {
        if power(ui, on, SOURCE_NAMES[s]).clicked() {
            set(cx.setter, param, !on);
        }
    });
}

/// Chaîne d'effets de la source `s`.
fn chain_cell(ui: &mut Ui, cx: &Cx, s: usize) {
    let param = cx.params.sources()[s].chain;
    let current = param.value();
    let label = format!("Chaîne d'effets, {}", SOURCE_NAMES[s]);
    cell(ui, WIDE, "Effets", |ui| {
        menu(ui, &label, SHORT_MENU, &format!("Chaîne {current}"), |ui| {
            for c in effects_edit::chains(cx.params) {
                if menu_item(ui, c == current, &format!("Chaîne {c}")) {
                    set(cx.setter, param, c);
                }
            }
        });
    });
}

fn filter_cell(ui: &mut Ui, cx: &Cx, s: usize) {
    let choice = cx.params.sources()[s].filter;
    let label = format!("Filtre de {}", SOURCE_NAMES[s]);
    cell(ui, WIDE, "Va vers", |ui| {
        filter_menu(ui, cx.setter, &label, cx.params, choice);
    });
}

/// Bouton rotatif d'une case.
fn dial<P: Param>(
    ui: &mut Ui,
    cx: &mut Cx,
    width: f32,
    label: &str,
    param: &P,
    dest: Option<Dest>,
) {
    let mut knob = Knob::new(label, param).dial(46.0).width(width);
    if let Some(dest) = dest {
        knob = knob.dest(dest);
    }
    knob.show(ui, cx);
}

fn oscillator(ui: &mut Ui, cx: &mut Cx, o: usize) {
    let (osc, name) = (&cx.params.osc[o], SOURCE_NAMES[o]);
    let on = osc.on.value();
    dimmed(ui, on, |ui| {
        row(ui, |ui| {
            cell(ui, 300.0, "Table", |ui| table_menu(ui, cx, o));
            chain_cell(ui, cx, o);
            dial(ui, cx, WIDE, "Désaccord", &osc.detune, None);
        });
    });
    row(ui, |ui| {
        power_cell(ui, cx, o);
        dimmed(ui, on, |ui| {
            let position = Some(Dest::Osc1Position.nth(o));
            dial(ui, cx, WIDE, "Position", &osc.position, position);
            dial(ui, cx, WIDE, "Niveau", &osc.level, Some(level_dest(o)));
            dial(ui, cx, WIDE, "Panoram.", &osc.pan, None);
            dial(ui, cx, WIDE, "Largeur", &osc.width, None);
        });
    });
    dimmed(ui, on, |ui| {
        row(ui, |ui| {
            dial(ui, cx, WIDE, "Phase", &osc.phase, None);
            let pitch = Some(Dest::Osc1Pitch.nth(o));
            dial(ui, cx, WIDE, "Demi-tons", &osc.semis, pitch);
            dial(ui, cx, WIDE, "Accord fin", &osc.fine, None);
            dial(ui, cx, WIDE, "Unisson", &osc.unison, None);
            filter_cell(ui, cx, o);
        });
        row(ui, |ui| {
            dial(ui, cx, WIDE, "Déformer", &osc.warp_amount, None);
            cell(ui, 400.0, "Déformation", |ui| {
                let texts = WarpMode::variants();
                let names: Vec<_> = texts
                    .iter()
                    .map(|text| format!("Déformation, {name} : {text}"))
                    .collect();
                let names: Vec<_> = names.iter().map(String::as_str).collect();
                let current = osc.warp.value().to_index();
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    if let Some(i) = segments(ui, 76.0, texts, &names, current) {
                        set(cx.setter, &osc.warp, WarpMode::from_index(i));
                    }
                });
            });
        });
    });
}

/// Table intégrée, banques, puis fichiers de l'utilisateur.
fn table_menu(ui: &mut Ui, cx: &mut Cx, o: usize) {
    let slot = &cx.params.osc[o].wavetable;
    let current = slot.name();
    let name = format!("Table d'ondes, {}", SOURCE_NAMES[o]);
    let files = &cx.state.voix.wavetables;
    let shown = table_name(cx.params, o);
    let response = menu(ui, &name, LONG_MENU, &shown, |ui| {
        if menu_item(ui, current.is_none(), "Intégrée") {
            slot.select(None);
        }
        for bank in &BANKS {
            ui.strong(bank.name);
            for table in bank.tables {
                if menu_item(ui, current.as_deref() == Some(table.id), table.name) {
                    slot.select(Some(table.id.into()));
                }
            }
        }
        ui.strong("Tes tables");
        if let Some(file) = user_files::<Wavetable>(ui, current.as_deref(), files) {
            slot.select(Some(file));
        }
    });
    if response.clicked() {
        cx.state.voix.refresh();
    }
}

/// Lignes des fichiers de l'utilisateur ; rend celui qui vient d'être choisi.
fn user_files<T: UserFile>(ui: &mut Ui, current: Option<&str>, files: &[String]) -> Option<String> {
    let mut chosen = None;
    for file in files {
        if menu_item(ui, current == Some(file), file) {
            chosen = Some(file.clone());
        }
    }
    if files.is_empty()
        && let Some(dir) = wavetables::user_dir::<T>()
    {
        ui.label(format!("Dépose tes fichiers WAV dans {}", dir.display()));
    }
    chosen
}

fn sub(ui: &mut Ui, cx: &mut Cx) {
    let sub = &cx.params.sub;
    let on = sub.on.value();
    dimmed(ui, on, |ui| {
        row(ui, |ui| {
            cell(ui, 300.0, "Forme", |ui| {
                enum_menu(ui, cx.setter, "Forme du sub", &sub.wave, LONG_MENU);
            });
            chain_cell(ui, cx, SUB);
            filter_cell(ui, cx, SUB);
        });
    });
    row(ui, |ui| {
        power_cell(ui, cx, SUB);
        dimmed(ui, on, |ui| {
            dial(ui, cx, WIDE, "Niveau", &sub.level, Some(level_dest(SUB)));
            dial(ui, cx, WIDE, "Octave", &sub.octave, Some(Dest::SubPitch));
            dial(ui, cx, WIDE, "Accord fin", &sub.fine, None);
            dial(ui, cx, WIDE, "Panoram.", &sub.pan, None);
        });
    });
    dimmed(ui, on, |ui| {
        volume(ui, cx, &sub.volume);
        row(ui, |ui| dial(ui, cx, WIDE, "Phase", &sub.phase, None));
    });
}

/// Enveloppe avec délai, propre au sub et à chaque bruit.
fn volume(ui: &mut Ui, cx: &mut Cx, volume: &VolumeParams) {
    let env = &volume.env;
    row(ui, |ui| {
        for (label, param) in [
            ("Délai", &volume.delay),
            ("Attaque", &env.attack),
            ("Déclin", &env.decay),
            ("Maintien", &env.sustain),
            ("Relâche", &env.release),
        ] {
            dial(ui, cx, WIDE, label, param, None);
        }
    });
}

fn noise(ui: &mut Ui, cx: &mut Cx, n: usize) {
    let (s, noise) = (NOISE + n, &cx.params.noise[n]);
    let (on, name) = (noise.on.value(), SOURCE_NAMES[s]);
    dimmed(ui, on, |ui| {
        row(ui, |ui| {
            cell(ui, 300.0, "Sample", |ui| sample_menu(ui, cx, n));
            chain_cell(ui, cx, s);
            filter_cell(ui, cx, s);
        });
    });
    row(ui, |ui| {
        power_cell(ui, cx, s);
        dimmed(ui, on, |ui| {
            dial(ui, cx, WIDE, "Niveau", &noise.level, Some(level_dest(s)));
            let pitch = Some(Dest::Noise1Pitch.nth(n));
            dial(ui, cx, WIDE, "Hauteur", &noise.semis, pitch);
            dial(ui, cx, WIDE, "Début", &noise.start, None);
            dial(ui, cx, WIDE, "Panoram.", &noise.pan, None);
        });
    });
    dimmed(ui, on, |ui| {
        volume(ui, cx, &noise.volume);
        row(ui, |ui| {
            for (label, help, param) in [
                ("Boucle", "Lire en boucle", &noise.repeat),
                ("Clavier", "La hauteur suit le clavier", &noise.track),
            ] {
                cell(ui, WIDE, label, |ui| {
                    yes_no(ui, cx.setter, &format!("{help}, {name}"), param);
                });
            }
        });
    });
}

/// Bruits calculés, puis samples de l'utilisateur, communs aux deux bruits.
fn sample_menu(ui: &mut Ui, cx: &mut Cx, n: usize) {
    let (setter, noise) = (cx.setter, &cx.params.noise[n]);
    let kind = noise.kind.value();
    let file = noise.sample.name().filter(|_| kind == NoiseKind::Sample);
    let name = format!("Sample, {}", SOURCE_NAMES[NOISE + n]);
    let files = &cx.state.voix.samples;
    let response = menu(ui, &name, LONG_MENU, &sample_name(noise), |ui| {
        ui.strong("Intégrés");
        for built_in in [NoiseKind::White, NoiseKind::Pink, NoiseKind::Brown] {
            let text = NoiseKind::variants()[built_in.to_index()];
            if menu_item(ui, kind == built_in, text) {
                set(setter, &noise.kind, built_in);
            }
        }
        ui.strong("Tes samples");
        if let Some(chosen) = user_files::<Sample>(ui, file.as_deref(), files) {
            select_sample(setter, noise, chosen);
        }
    });
    if response.clicked() {
        cx.state.voix.refresh();
    }
}

fn select_sample(setter: &ParamSetter, noise: &NoiseParams, file: String) {
    noise.sample.select(Some(file));
    set(setter, &noise.kind, NoiseKind::Sample);
}

/// Réponse du sélecteur de fichiers. En cas d'échec, l'ancien sample reste.
fn receive(cx: &mut Cx, n: usize) {
    let Some(answer) = cx.state.voix.dialogs[n].poll() else {
        return;
    };
    let name = SOURCE_NAMES[NOISE + n];
    match answer {
        Ok(None) => {}
        Ok(Some(file)) => {
            let noise = &cx.params.noise[n];
            let short = file.strip_suffix(".wav").unwrap_or(&file);
            cx.state.message = format!("{short} chargé dans {name}.");
            select_sample(cx.setter, noise, file);
            set(cx.setter, &noise.on, true);
            cx.state.voix.refresh();
        }
        Err(error) => cx.state.message = format!("{name} : {error}."),
    }
}

/// Filtre affiché. L'hôte ou un preset peut l'avoir retiré, ou ne pas encore avoir appliqué un ajout.
fn shown_filter(cx: &Cx) -> usize {
    let present = |f: &usize| cx.params.filters[*f].present.value();
    let wanted = cx.state.voix.filter;
    let mut all = [wanted].into_iter().chain(0..FILTERS);
    all.find(present).unwrap_or(0)
}

fn filter_screen(ui: &mut Ui, cx: &mut Cx, f: usize, rect: Rect) {
    let (p, setter, theme) = (cx.params, cx.setter, theme::current());
    let present = |f: usize| p.filters[f].present.value();
    let all: Vec<usize> = (0..FILTERS).filter(|&f| present(f)).collect();
    let line = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(172.0, LINE));
    inside(ui, line, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        heading(ui, &format!("Filtre {}", f + 1), 23.0);
        at_right(ui, |ui| {
            const CROSS: [[[f32; 2]; 2]; 2] =
                [[[3.5, 3.5], [12.5, 12.5]], [[12.5, 3.5], [3.5, 12.5]]];
            const PLUS: [[[f32; 2]; 2]; 2] = [[[8.0, 3.0], [8.0, 13.0]], [[3.0, 8.0], [13.0, 8.0]]];
            let free = (0..FILTERS).find(|&f| !present(f));
            let plus: &[&[_]] = &[&PLUS[0], &PLUS[1]];
            let add = icon_button(ui, "Nouveau filtre", free.is_some(), plus);
            if add.clicked()
                && let Some(new) = free
            {
                add_filter(p, setter, new);
                cx.state.voix.filter = new;
                cx.state.message.clear();
            }
            let label = format!("Supprimer le filtre {}", f + 1);
            let remove = icon_button(ui, &label, all.len() > 1, &[&CROSS[0], &CROSS[1]]);
            if remove.clicked()
                && let Some((next, moved)) = remove_filter(p, setter, f)
            {
                let mut message = format!("Filtre {} supprimé.", f + 1);
                if !moved.is_empty() {
                    message += &format!(" {} : filtre {}.", moved.join(", "), next + 1);
                }
                cx.state.voix.filter = next;
                cx.state.message = message;
            }
        });
    });

    let filter = &p.filters[f];
    let kind = filter.kind.value();
    let graph = rect.with_min_y(rect.top() + if all.len() > 1 { 72.0 } else { 58.0 });
    let response = ui.interact(graph, ui.scope_id().with(("filtre", f)), Sense::DRAG);
    let label = format!("Réponse du filtre {}, coupure {}", f + 1, filter.cutoff);
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
    let mut painter = ui.painter().with_clip_rect(graph.intersect(ui.clip_rect()));
    painter.multiply_opacity(if kind == FilterType::Off { 0.7 } else { 1.0 });
    let grid = Stroke::new(1.0, theme.grid);
    for x in [0.25, 0.5, 0.75] {
        painter.vline(place(graph, [x, 0.0]).x, graph.y_range(), grid);
    }
    painter.hline(graph.x_range(), graph.center().y, grid);
    // La courbe bouge avec la modulation, le point reste sur le réglage.
    let cutoff = live(cx, &filter.cutoff, Dest::Filter1Cutoff.nth(f));
    let resonance = live(cx, &filter.resonance, Dest::Filter1Resonance.nth(f));
    let curve = curves::filter(kind, filter.cutoff.preview_plain(cutoff), resonance, 180);
    let curve: Vec<_> = curve.into_iter().map(|at| place(graph, at)).collect();
    waves::fill(&painter, &curve, graph.bottom(), theme.acc);
    painter.line(curve, Stroke::new(3.0, theme.line));
    let hz = filter.cutoff.unmodulated_plain_value();
    let resonance = filter.resonance.unmodulated_normalized_value();
    let peak = curves::filter_y(kind, hz, resonance, hz).clamp(0.05, 0.95);
    let dot = place(graph, [curves::hz_to_x(hz).clamp(0.04, 0.96), peak]);
    painter.circle(dot, 6.0, theme.dsp, Stroke::new(2.5, theme.line));

    let (cutoff, resonance) = pointer(&response).map_or(
        (filter.cutoff.unmodulated_normalized_value(), resonance),
        |[x, y]| {
            (
                filter.cutoff.preview_normalized(curves::x_to_hz(x)),
                1.0 - y,
            )
        },
    );
    send(setter, &filter.cutoff, &response, Some(cutoff));
    let resonance = Some(resonance.clamp(0.0, 1.0));
    send(setter, &filter.resonance, &response, resonance);
    let response = response.on_hover_cursor(CursorIcon::Crosshair);
    let used = p
        .sources()
        .iter()
        .any(|s| s.filter.value() == FilterChoice::of(f));
    if !used {
        response.on_hover_text("Aucune source dans ce filtre.");
    }

    if all.len() > 1 {
        let line = Rect::from_min_size(rect.min + vec2(4.0, 44.0), vec2(176.0, 24.0));
        inside(ui, line, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &i in &all {
                let (text, label) = ((i + 1).to_string(), format!("Filtre {}", i + 1));
                if small(ui, vec2(25.0, 24.0), &text, &label, i == f) {
                    cx.state.voix.filter = i;
                    cx.state.message.clear();
                }
            }
        });
    }
}

fn filter(ui: &mut Ui, cx: &mut Cx, f: usize) {
    let (filter, env) = (&cx.params.filters[f], &cx.params.filter_env);
    let on = filter.kind.value() != FilterType::Off;
    row(ui, |ui| {
        cell(ui, 90.0, "Type", |ui| {
            let label = format!("Type du filtre {}", f + 1);
            small_menu(ui, cx.setter, &label, &filter.kind, 86.0);
        });
        dimmed(ui, on, |ui| {
            let dest = Some(Dest::Filter1Cutoff.nth(f));
            dial(ui, cx, 70.0, "Coupure", &filter.cutoff, dest);
        });
    });
    dimmed(ui, on, |ui| {
        row(ui, |ui| {
            let dest = Some(Dest::Filter1Resonance.nth(f));
            dial(ui, cx, NARROW, "Résonance", &filter.resonance, dest);
            dial(ui, cx, NARROW, "Enveloppe", &filter.amount, None);
        });
        row(ui, |ui| {
            dial(ui, cx, NARROW, "Attaque", &env.attack, None);
            dial(ui, cx, NARROW, "Déclin", &env.decay, None);
        });
        row(ui, |ui| {
            dial(ui, cx, NARROW, "Maintien", &env.sustain, None);
            dial(ui, cx, NARROW, "Relâche", &env.release, None);
        });
    });
}

fn lfo(ui: &mut Ui, cx: &mut Cx) {
    let i = cx.state.modulation.lfo;
    let lfo = &cx.params.modulation.lfos[i];
    row(ui, |ui| {
        cell(ui, NARROW, "LFO", |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            ui.spacing_mut().interact_size.y = 26.0;
            for pair in 0..LFOS / 2 {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    for i in [2 * pair, 2 * pair + 1] {
                        let on = cx.state.modulation.lfo == i;
                        let (text, name) = ((i + 1).to_string(), format!("LFO {}", i + 1));
                        if small(ui, vec2(32.0, 26.0), &text, &name, on) {
                            cx.state.modulation.lfo = i;
                        }
                    }
                });
            }
        });
        cell(ui, NARROW, "Forme", |ui| {
            let label = format!("Forme du LFO {}", i + 1);
            small_menu(ui, cx.setter, &label, &lfo.shape, 78.0);
        });
    });
    row(ui, |ui| {
        // Calé sur le tempo, le LFO n'écoute plus sa vitesse.
        dimmed(ui, lfo.sync.value() == Sync::Free, |ui| {
            dial(ui, cx, NARROW, "Vitesse", &lfo.hz, None);
        });
        cell(ui, NARROW, "Synchro", |ui| {
            let label = format!("Synchro du LFO {}", i + 1);
            small_menu(ui, cx.setter, &label, &lfo.sync, 78.0);
        });
    });
    row(ui, |ui| {
        cell(ui, 160.0, "Relié à", |ui| {
            linked(ui, cx, Source::from_index(Source::Lfo1.to_index() + i), 3);
        });
    });
    row(ui, |ui| {
        cell(ui, 160.0, "Relance par note", |ui| {
            let name = format!("Relance par note, LFO {}", i + 1);
            yes_no(ui, cx.setter, &name, &lfo.retrigger);
        });
    });
}

/// Numéro affiché de l'enveloppe `env`, dans l'ordre de `screens::adsr` : la deuxième est celle des filtres.
fn number(env: usize) -> usize {
    env.max(1)
}

fn envelope(ui: &mut Ui, cx: &mut Cx) {
    let shown = number(cx.state.modulation.env);
    let [attack, decay, sustain, release] = screens::adsr(cx.params, cx.state.modulation.env);
    row(ui, |ui| {
        cell(ui, NARROW, "Enveloppe", |ui| {
            let names = ["Enveloppe 1", "Enveloppe 2", "Enveloppe 3"];
            if let Some(i) = segments(ui, 26.0, &["1", "2", "3"], &names, shown - 1) {
                cx.state.modulation.env = [0, 2, 3][i];
            }
        });
        dial(ui, cx, NARROW, "Attaque", attack, None);
    });
    row(ui, |ui| {
        dial(ui, cx, NARROW, "Déclin", decay, None);
        dial(ui, cx, NARROW, "Maintien", sustain, None);
    });
    row(ui, |ui| dial(ui, cx, NARROW, "Relâche", release, None));
    row(ui, |ui| {
        cell(ui, 160.0, "Reliée à", |ui| {
            // La première règle toujours le volume, en plus de ses liaisons.
            if shown == 1 {
                ui.label("Volume des oscillateurs");
            }
            let source = Source::from_index(Source::Env1.to_index() + shown - 1);
            linked(ui, cx, source, if shown == 1 { 2 } else { 3 });
        });
    });
}

/// Liaisons d'une source, sur `max` lignes au plus.
fn linked(ui: &mut Ui, cx: &Cx, source: Source, max: usize) {
    let links = links::used(&cx.params.modulation.routes);
    let links: Vec<_> = links.filter(|(_, r)| r.source.value() == source).collect();
    if links.is_empty() {
        ui.weak("Aucune liaison");
    }
    let shown = if links.len() > max { max - 1 } else { max };
    for (_, route) in links.iter().take(shown) {
        let dest = Dest::variants()[route.dest.value().to_index()];
        let amount = footer::signed_percent(route.amount.value());
        ui.add(Label::new(format!("{dest} {amount}")).truncate());
    }
    if links.len() > max {
        ui.weak(format!("et {} autres", links.len() - shown));
    }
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

/// Envoie les sources du filtre dans le précédent, sinon dans le suivant, et retire ses liaisons de modulation. Rend le
/// filtre qui les reçoit et leurs noms, ou `None` pour le dernier filtre, qui reste.
fn remove_filter(
    params: &SynthParams,
    setter: &ParamSetter,
    f: usize,
) -> Option<(usize, Vec<&'static str>)> {
    let present = |i: &usize| params.filters[*i].present.value();
    let next = (0..f)
        .rev()
        .find(present)
        .or_else(|| (f + 1..FILTERS).find(present))?;
    let mut moved = Vec::new();
    for (source, name) in params.sources().iter().zip(SOURCE_NAMES) {
        if source.filter.value() == FilterChoice::of(f) {
            set(setter, source.filter, FilterChoice::of(next));
            moved.push(name);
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
    Some((next, moved))
}

/// Choix du filtre d'une source parmi ceux qui existent.
fn filter_menu(
    ui: &mut Ui,
    setter: &ParamSetter,
    label: &str,
    params: &SynthParams,
    choice: &EnumParam<FilterChoice>,
) {
    let options = || {
        (0..FILTERS)
            .filter(|&f| params.filters[f].present.value())
            .map(FilterChoice::of)
            .chain([FilterChoice::None])
    };
    // Un filtre supprimé ne filtre rien.
    let current = options()
        .find(|o| *o == choice.value())
        .unwrap_or(FilterChoice::None);
    let name = |o: FilterChoice| FilterChoice::variants()[o.to_index()];
    menu(ui, label, SHORT_MENU, name(current), |ui| {
        for option in options() {
            if menu_item(ui, option == current, name(option)) {
                set(setter, choice, option);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use egui::{Event, Key, RawInput, pos2};

    use super::*;
    use crate::browser::Browser;
    use crate::modulation::{Dest, Source};
    use crate::ui;
    use crate::ui::testing::{Host, key};

    #[test]
    fn supprimer_un_filtre_deplace_ses_sources_et_retire_ses_liaisons() {
        let (p, host) = (SynthParams::default(), Host::default());
        let setter = ParamSetter::new(&host);
        let present = || p.filters.each_ref().map(|f| f.present.value());
        assert_eq!(present(), [true, false, false, false, false, false]);
        // Le dernier filtre ne se supprime pas.
        assert!(remove_filter(&p, &setter, 0).is_none());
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

        assert_eq!(remove_filter(&p, &setter, 2), Some((1, vec!["Sub"])));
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
        for k in [Key::Tab, Key::Enter, Key::Tab, Key::Tab, Key::Enter] {
            frame(key(k));
            frame(vec![]);
        }
        assert_eq!(p.sub.filter.value(), FilterChoice::None);
        assert_eq!(host.take(), ["begin", "set", "end"]);
    }

    const SCREEN: Rect = Rect {
        min: Pos2::ZERO,
        max: Pos2::new(1284.0, 590.0),
    };

    /// Une image de la vue, et ce qu'elle dessine.
    fn draw(
        ctx: &egui::Context,
        p: &SynthParams,
        host: &Host,
        state: &mut ui::State,
        events: Vec<Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        let input = RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let setter = &ParamSetter::new(host);
            show(
                ui,
                &mut Cx {
                    params: p,
                    setter,
                    state,
                },
            );
        });
        output.textures_delta.clear();
        output.shapes
    }

    /// Appuie à un endroit, va à un autre et relâche.
    fn slide(
        p: &SynthParams,
        state: &mut ui::State,
        from: [f32; 2],
        to: [f32; 2],
    ) -> Vec<&'static str> {
        let (ctx, host) = (egui::Context::default(), Host::default());
        let [from, to] = [from, to].map(|[x, y]| pos2(x, y));
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let steps = [
            vec![],
            vec![Event::PointerMoved(from)],
            vec![button(from, true)],
            vec![Event::PointerMoved(to)],
            vec![button(to, false)],
            vec![],
        ];
        for events in steps {
            draw(&ctx, p, &host, state, events);
        }
        host.take()
    }

    #[test]
    fn glisser_sur_un_affichage_regle_ses_boutons_en_un_geste() {
        let (p, mut state) = (SynthParams::default(), ui::State::new(Browser::new(None)));
        // Position de l'oscillateur 2 : tout en haut de l'écran.
        state.voix.source = 1;
        let calls = slide(&p, &mut state, [400.0, 150.0], [400.0, 30.0]);
        assert_eq!(p.osc[1].position.value(), 1.0);
        assert_eq!((calls[0], calls[calls.len() - 1]), ("begin", "end"));
        assert_eq!(calls.iter().filter(|c| **c == "begin").count(), 1);

        // Début du bruit 1, au milieu de l'écran.
        state.voix.source = NOISE;
        slide(&p, &mut state, [250.0, 100.0], [184.0 + 262.0, 100.0]);
        assert!((p.noise[0].start.value() - 0.5).abs() < 0.01);

        // Filtre : au milieu, 632 Hz, et la résonance à moitié.
        slide(&p, &mut state, [740.0, 80.0], [718.0 + 90.0, 58.0 + 70.0]);
        let filter = &p.filters[0];
        assert!(
            (filter.cutoff.value() - 632.0).abs() < 8.0,
            "{}",
            filter.cutoff.value()
        );
        assert!((filter.resonance.value() - 0.5).abs() < 0.01);
    }

    #[test]
    fn une_carte_choisit_la_source_reglee() {
        let (p, mut state) = (SynthParams::default(), ui::State::new(Browser::new(None)));
        for s in (0..SOURCES).rev() {
            let at = Card::place(Rect::from_min_size(Pos2::ZERO, Vec2::ZERO), s).center();
            let calls = slide(&p, &mut state, at.into(), at.into());
            assert_eq!(state.voix.source, s);
            assert!(calls.is_empty(), "choisir une source ne change pas le son");
        }
    }

    #[test]
    fn le_filtre_affiche_existe_toujours() {
        let (p, host) = (SynthParams::default(), Host::default());
        let setter = &ParamSetter::new(&host);
        let mut state = ui::State::new(Browser::new(None));
        add_filter(&p, setter, 3);
        state.voix.filter = 3;
        let shown = |state: &mut ui::State| {
            let params = &p;
            shown_filter(&Cx {
                params,
                setter,
                state,
            })
        };
        assert_eq!(shown(&mut state), 3);
        remove_filter(&p, setter, 3);
        assert_eq!(shown(&mut state), 0);
    }

    #[test]
    fn tout_tient_dans_la_vue() {
        let p = SynthParams::default();
        let host = Host::default();
        let setter = ParamSetter::new(&host);
        let refused = || Some(format!("../{}.wav", "long".repeat(40)));
        for f in 1..FILTERS {
            add_filter(&p, &setter, f);
        }
        for source in 0..SOURCES {
            let (ctx, mut state) = (egui::Context::default(), ui::State::new(Browser::new(None)));
            state.voix.source = source;
            for round in 0..4 {
                if round == 2 {
                    // Refusés sans accès disque : le message d'erreur s'affiche.
                    p.osc[0].wavetable.select(refused());
                    p.osc[0].wavetable.load();
                    set(&setter, &p.noise[0].kind, NoiseKind::Sample);
                    p.noise[0].sample.select(refused());
                    p.noise[0].sample.load();
                }
                for shape in draw(&ctx, &p, &host, &mut state, vec![]) {
                    if let egui::Shape::Text(text) = shape.shape {
                        let content = text.galley.text();
                        assert!(!content.contains("use of widget ID"), "{content}");
                        let rect = text.visual_bounding_rect();
                        if !content.is_empty() {
                            assert!(SCREEN.contains_rect(rect), "{content} {rect}");
                        }
                    }
                }
            }
        }
    }

    /// Ouvre le menu des tables, avance de `tabs` lignes et rend le nom affiché puis choisi.
    fn choose_table(tabs: usize) -> (bool, Option<String>) {
        let (ctx, host) = (egui::Context::default(), Host::default());
        let (p, mut state) = (SynthParams::default(), ui::State::new(Browser::new(None)));
        let last = BANKS.last().unwrap().tables.last().unwrap().name;
        let frame = |events, state: &mut ui::State| {
            state.voix.wavetables = vec!["a.wav".into(), "b.wav".into()];
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let setter = &ParamSetter::new(&host);
                let cx = &mut Cx {
                    params: &p,
                    setter,
                    state,
                };
                table_menu(ui, cx, 0);
            });
            output.textures_delta.clear();
            output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == last
                    && s.clip_rect.contains_rect(t.visual_bounding_rect()))
            })
        };
        frame(vec![], &mut state);
        for k in [Key::Tab, Key::Enter]
            .into_iter()
            .chain(std::iter::repeat_n(Key::Tab, tabs))
        {
            frame(key(k), &mut state);
            frame(vec![], &mut state);
        }
        // Le défilement est animé.
        let visible = (0..60).any(|_| frame(vec![], &mut state));
        frame(key(Key::Enter), &mut state);
        (visible, p.osc[0].wavetable.name())
    }

    #[test]
    fn toutes_les_tables_s_atteignent_au_clavier() {
        let tables = BANKS.iter().map(|b| b.tables.len()).sum::<usize>();
        let last = BANKS.last().unwrap().tables.last().unwrap();
        assert_eq!(choose_table(1 + tables), (true, Some(last.id.into())));
        assert_eq!(choose_table(1 + tables + 2).1.as_deref(), Some("b.wav"));
    }

    #[test]
    fn un_sample_choisi_est_joue_tout_de_suite() {
        let (p, host) = (SynthParams::default(), Host::default());
        let noise = &p.noise[1];
        select_sample(&ParamSetter::new(&host), noise, "vent.wav".into());
        assert_eq!(noise.kind.value(), NoiseKind::Sample);
        assert_eq!(noise.sample.name().as_deref(), Some("vent.wav"));
        assert!(noise.sample.take_request());
    }
}
