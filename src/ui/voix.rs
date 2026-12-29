//! Vue Voix : trois oscillateurs, sub, deux bruits et filtres partagés.

use std::sync::LazyLock;
use std::time::Duration;

use egui::{
    Align, Button, Color32, ComboBox, CursorIcon, Layout, Mesh, Painter, Pos2, Rect, Response,
    RichText, Role, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{at_right, focus_ring, menu_item, panel_at, send, set, subtitle};
use super::knob::Knob;
use crate::banks::{self, BANKS};
use crate::curves::{self, Envelope, Handle, Point};
use crate::dsp::{FILTERS, NOISES, OSCS, SOURCES, Wavetable};
use crate::file_dialog::FileDialog;
use crate::filter::FilterType;
use crate::modulation::Dest;
use crate::noise::{NoiseKind, Sample};
use crate::params::{FilterChoice, NoiseParams, SynthParams, VolumeParams};
use crate::theme;
use crate::warp::Warp;
use crate::wavetables::{self, UserFile};

pub const SOURCE_NAMES: [&str; SOURCES] = ["Osc 1", "Osc 2", "Osc 3", "Sub", "Bruit 1", "Bruit 2"];
/// Rang du sub et du premier bruit parmi les sources.
const SUB: usize = OSCS;
const NOISE: usize = OSCS + 1;

const GAP: f32 = 12.0;
const COLUMN: f32 = 316.0;
const FILTER_COLUMN: f32 = 264.0;
const ROWS: [f32; 2] = [380.0, 206.0];
const LINE: f32 = 32.0;
/// Largeur du bouton « Env ».
const ENV: f32 = 40.0;
const KNOB: Vec2 = vec2(58.0, 73.0);
const WIDE_KNOB: Vec2 = vec2(74.0, 73.0);

#[derive(Default)]
pub struct State {
    /// Fichiers WAV de l'utilisateur, relus à chaque ouverture d'un menu.
    wavetables: Vec<String>,
    samples: Vec<String>,
    dialogs: [FileDialog; NOISES],
    /// Sources qui montrent leur enveloppe : le sub, puis les bruits.
    envelope: [bool; 1 + NOISES],
    /// Point d'enveloppe en cours de déplacement.
    handle: Option<Handle>,
    /// Filtre affiché.
    filter: usize,
    /// Filtre dont le numéro a déjà été amené à l'écran.
    revealed: usize,
    filter_message: String,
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
    let origin = ui.available_rect_before_wrap().min;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(origin + vec2(x, y), vec2(w, h));
    let column = |i: usize| i as f32 * (COLUMN + GAP);
    let below = ROWS[0] + GAP;
    for o in 0..OSCS {
        panel(ui, at(column(o), 0.0, COLUMN, ROWS[0]), |ui| {
            oscillator(ui, cx, o);
        });
    }
    panel(ui, at(0.0, below, COLUMN, ROWS[1]), |ui| sub(ui, cx));
    for n in 0..NOISES {
        panel(ui, at(column(1 + n), below, COLUMN, ROWS[1]), |ui| {
            noise(ui, cx, n);
        });
    }
    let height = below + ROWS[1];
    panel(ui, at(column(OSCS), 0.0, FILTER_COLUMN, height), |ui| {
        filter(ui, cx);
    });
    // Un fichier finit de se charger hors de la fenêtre, et l'hôte peut appliquer un réglage après l'image en cours.
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}

fn panel(ui: &mut Ui, rect: Rect, content: impl FnOnce(&mut Ui)) {
    panel_at(ui, rect, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        ui.spacing_mut().interact_size.y = LINE;
        content(ui);
    });
}

/// Ligne de contrôles, de gauche à droite.
fn line(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), LINE);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(LINE);
        content(ui);
    });
}

fn title(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).heading().color(color));
}

/// Une source coupée s'estompe, mais reste réglable.
fn dimmed(ui: &mut Ui, on: bool, content: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.multiply_opacity(if on { 1.0 } else { 0.7 });
        content(ui);
    });
}

/// `count` cases de même taille, réparties sur la largeur.
fn cells(ui: &mut Ui, count: usize, size: Vec2, mut content: impl FnMut(&mut Ui, usize)) {
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), size.y));
    let step = (row.width() - size.x) / (count - 1) as f32;
    for i in 0..count {
        let rect = Rect::from_min_size(row.min + vec2(i as f32 * step, 0.0), size);
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| content(ui, i));
    }
}

/// Bouton de 32 de côté dont le dessin est donné dans un carré de 16.
fn icon_button(
    ui: &mut Ui,
    name: &str,
    enabled: bool,
    on: bool,
    strokes: &[&[[f32; 2]]],
) -> Response {
    let button = Button::new("")
        .min_size(Vec2::splat(LINE))
        .corner_radius(6.0)
        .fill(fill(on));
    let response = ui.add_enabled(enabled, button).on_hover_text(name);
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, name));
    focus_ring(ui, &response);
    let mut color = ink(on);
    if !enabled {
        color = color.gamma_multiply(0.4);
    }
    let corner = response.rect.center() - Vec2::splat(8.0);
    for stroke in strokes {
        let points = stroke.iter().map(|&[x, y]| corner + vec2(x, y)).collect();
        ui.painter().line(points, Stroke::new(1.8, color));
    }
    response
}

fn toggle(ui: &mut Ui, text: &str, name: &str, on: bool, width: f32) -> bool {
    let button = Button::new(RichText::new(text).color(ink(on)))
        .corner_radius(6.0)
        .fill(fill(on));
    let response = ui.add_sized([width, LINE], button);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    focus_ring(ui, &response);
    response.clicked()
}

fn fill(on: bool) -> Color32 {
    let theme = theme::current();
    if on { theme.ink } else { theme.ctl }
}

/// Couleur du texte posé sur `fill`.
fn ink(on: bool) -> Color32 {
    let theme = theme::current();
    if on { theme.pan } else { theme.ink }
}

/// Anneau ouvert en haut, traversé par une barre.
fn power(ui: &mut Ui, setter: &ParamSetter, name: &str, param: &BoolParam) {
    let ring: Vec<_> = (0..=20)
        .map(|i| {
            let angle = (-50.0 + 14.0 * i as f32).to_radians();
            [8.0 + 5.5 * angle.cos(), 8.0 + 5.5 * angle.sin()]
        })
        .collect();
    let bar = [[8.0, 1.5], [8.0, 7.5]];
    let label = format!("{name}, actif");
    if icon_button(ui, &label, true, param.value(), &[&ring, &bar]).clicked() {
        set(setter, param, !param.value());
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
    // Sans titre à côté du menu, « Aucune » ne suffit pas.
    let text = |i: usize| match T::variants()[i] {
        "Aucune" => "Aucune déf.",
        text => text,
    };
    let current = param.value().to_index();
    menu(ui, name, width, text(current), |ui| {
        for i in 0..T::variants().len() {
            if menu_item(ui, i == current, text(i)) {
                set(setter, param, T::from_index(i));
            }
        }
    });
}

/// Afficheur sombre. Le glisser double toujours un bouton rotatif, qui sert au clavier.
fn display(ui: &mut Ui, height: f32, label: &str, sense: Sense) -> (Response, Painter) {
    let size = vec2(ui.available_width(), height);
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, label));
    ui.painter().rect_filled(rect, 6.0, theme::current().dsp);
    (response, ui.painter().with_clip_rect(rect))
}

fn place(rect: Rect, [x, y]: Point) -> Pos2 {
    rect.min + rect.size() * vec2(x, y)
}

fn trace(painter: &Painter, rect: Rect, points: &[Point], stroke: impl Into<Stroke>) {
    painter.line(
        points.iter().map(|&p| place(rect, p)).collect(),
        stroke.into(),
    );
}

/// Aplat léger entre la courbe et le bas du cadre.
fn shade(painter: &Painter, rect: Rect, points: &[Point], bottom: f32) {
    let color = theme::current().line.gamma_multiply(0.12);
    let mut mesh = Mesh::default();
    for (i, &[x, y]) in points.iter().enumerate() {
        mesh.colored_vertex(place(rect, [x, y]), color);
        mesh.colored_vertex(place(rect, [x, bottom.max(y)]), color);
        if i > 0 {
            let v = 2 * i as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn dot(painter: &Painter, center: Pos2, radius: f32) {
    let theme = theme::current();
    painter.circle(center, radius, theme.dsp, Stroke::new(2.5, theme.line));
}

/// Place du pointeur dans l'afficheur pendant un glisser, chaque coordonnée allant de 0 à 1 dans le cadre.
fn pointer(response: &Response) -> Option<Point> {
    let p = response.interact_pointer_pos()? - response.rect.min;
    Some([p.x / response.rect.width(), p.y / response.rect.height()])
}

/// Message d'erreur à la place d'une courbe.
fn failure(painter: &Painter, rect: Rect, error: &str) {
    let text = format!("Échec : {error}");
    let font = egui::FontId::proportional(13.0);
    let galley = painter.layout(text, font, theme::current().line, rect.width() - 16.0);
    let at = rect.center() - galley.size() / 2.0;
    painter.galley(at, galley, theme::current().line);
}

fn oscillator(ui: &mut Ui, cx: &mut Cx, o: usize) {
    let (p, setter) = (cx.params, cx.setter);
    let (theme, name, osc) = (theme::current(), SOURCE_NAMES[o], &p.osc[o]);
    let color = [theme.a, theme.b, theme.c][o];
    let bright = [theme.da, theme.db, theme.dc][o];
    line(ui, |ui| {
        power(ui, setter, name, &osc.on);
        title(ui, name, color);
        at_right(ui, |ui| {
            enum_menu(
                ui,
                setter,
                &format!("Déformation, {name}"),
                &osc.warp,
                124.0,
            )
        });
    });
    line(ui, |ui| {
        let width = ui.available_width() - LINE - 8.0;
        table_menu(ui, cx, &format!("Table d'ondes, {name}"), o, width);
        const PENCIL: [[f32; 2]; 6] = [
            [2.5, 13.5],
            [3.3, 10.2],
            [10.8, 2.7],
            [13.3, 5.2],
            [5.8, 12.7],
            [2.5, 13.5],
        ];
        let label = format!("Modifier la table de l'{}", name.to_lowercase());
        if icon_button(ui, &label, true, false, &[&PENCIL]).clicked() {
            cx.open_tables(o);
        }
    });
    dimmed(ui, osc.on.value(), |ui| {
        let position = osc.position.unmodulated_normalized_value();
        let label = format!("{name}, trames de la table, position {}", osc.position);
        let (response, painter) = display(ui, 118.0, &label, Sense::DRAG);
        let rect = response.rect;
        let slot = &osc.wavetable;
        if let Some(error) = slot.error() {
            failure(&painter, rect, &error);
        } else {
            let table = slot.shown();
            let warp = Warp::new(osc.warp.value(), osc.warp_amount.value());
            // La FM vient de l'oscillateur suivant, dessiné à la même hauteur.
            let next = &p.osc[(o + 1) % OSCS];
            let modulator = warp.is_fm().then(|| next.wavetable.shown());
            let frame = |position: f32| {
                curves::frame(position, |phase| {
                    let m = modulator
                        .as_ref()
                        .map_or(0.0, |t| t.sample(next.position.value(), 0, phase));
                    table.sample(position, 0, warp.phase(phase, m))
                })
            };
            for i in 0..curves::STACKED {
                let points = frame(i as f32 / (curves::STACKED - 1) as f32);
                trace(&painter, rect, &points, (1.0, bright.gamma_multiply(0.38)));
            }
            trace(&painter, rect, &frame(position), (2.5, bright));
        }
        // La trame suit le pointeur : elle monte avec la position.
        let y = pointer(&response).map_or(position, |[_, y]| 1.0 - (y - 0.1) / 0.8);
        send(setter, &osc.position, &response, Some(y.clamp(0.0, 1.0)));
        response.on_hover_cursor(CursorIcon::ResizeVertical);

        cells(ui, 5, KNOB, |ui, i| {
            match i {
                0 => Knob::new("Position", &osc.position)
                    .dest(Dest::Osc1Position.nth(o))
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                1 => Knob::new("Déformer", &osc.warp_amount)
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                2 => Knob::new("Niveau", &osc.level)
                    .dest(Dest::Osc1Level.nth(o))
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                3 => Knob::new("Panoram.", &osc.pan)
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                _ => Knob::new("Phase", &osc.phase)
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
            };
        });
        ui.add_space(-2.0);
        cells(ui, 5, KNOB, |ui, i| {
            match i {
                0 => Knob::new("Demi-tons", &osc.semis)
                    .dest(Dest::Osc1Pitch.nth(o))
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                1 => Knob::new("Accord fin", &osc.fine)
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                2 => Knob::new("Unisson", &osc.unison)
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                3 => Knob::new("Désaccord", &osc.detune)
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
                _ => Knob::new("Largeur", &osc.width)
                    .color(color)
                    .width(KNOB.x)
                    .show(ui, cx),
            };
        });
    });
}

/// Table intégrée, banques, puis fichiers de l'utilisateur.
fn table_menu(ui: &mut Ui, cx: &mut Cx, name: &str, o: usize, width: f32) {
    let slot = &cx.params.osc[o].wavetable;
    let current = slot.name();
    let shown = current.as_deref().map_or("Intégrée", |name| {
        banks::find(name).map_or(name, |(table, _)| table.name)
    });
    let files = &cx.state.voix.wavetables;
    let response = menu(ui, name, width, shown, |ui| {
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
    let (p, setter) = (cx.params, cx.setter);
    let sub = &p.sub;
    let envelope = cx.state.voix.envelope[0];
    line(ui, |ui| {
        power(ui, setter, "Sub", &sub.on);
        title(ui, "Sub", theme::current().ink);
        at_right(ui, |ui| {
            if !envelope {
                enum_menu(ui, setter, "Forme du sub", &sub.wave, 132.0);
            }
            envelope_button(ui, cx, 0);
        });
    });
    dimmed(ui, sub.on.value(), |ui| {
        if envelope {
            return volume(ui, cx, "Sub", &sub.volume);
        }
        let label = format!("Sub, forme {}", sub.wave);
        let (response, painter) = display(ui, 62.0, &label, Sense::HOVER);
        let (theme, rect) = (theme::current(), response.rect);
        painter.hline(rect.x_range(), rect.center().y, (1.0, theme.grid));
        let wave = curves::sub(sub.wave.value(), sub.phase.value(), 292);
        trace(&painter, rect, &wave, (2.5, theme.line));
        cells(ui, 5, KNOB, |ui, i| {
            match i {
                0 => Knob::new("Niveau", &sub.level)
                    .dest(Dest::SubLevel)
                    .width(KNOB.x)
                    .show(ui, cx),
                1 => Knob::new("Octave", &sub.octave)
                    .dest(Dest::SubPitch)
                    .width(KNOB.x)
                    .show(ui, cx),
                2 => Knob::new("Accord fin", &sub.fine)
                    .width(KNOB.x)
                    .show(ui, cx),
                3 => Knob::new("Phase", &sub.phase).width(KNOB.x).show(ui, cx),
                _ => Knob::new("Panoram.", &sub.pan).width(KNOB.x).show(ui, cx),
            };
        });
    });
}

fn envelope_button(ui: &mut Ui, cx: &mut Cx, i: usize) {
    let name = format!("Enveloppe de {}", SOURCE_NAMES[SUB + i]);
    let on = &mut cx.state.voix.envelope[i];
    if toggle(ui, "Env", &name, *on, ENV) {
        *on = !*on;
    }
}

/// Courbe et boutons d'une enveloppe avec délai.
fn volume(ui: &mut Ui, cx: &mut Cx, name: &str, volume: &VolumeParams) {
    let env = &volume.env;
    let label = format!(
        "Enveloppe de {name} : délai {}, attaque {}, déclin {}, maintien {}, relâche {}",
        volume.delay, env.attack, env.decay, env.sustain, env.release
    );
    let (response, painter) = display(ui, 62.0, &label, Sense::DRAG);
    let rect = response.rect;
    let [delay, attack, decay, sustain, release] = [
        &volume.delay,
        &env.attack,
        &env.decay,
        &env.sustain,
        &env.release,
    ]
    .map(|p| p.unmodulated_normalized_value());
    let shape = Envelope {
        delay,
        attack,
        decay,
        sustain,
        release,
    };
    let curve = shape.curve();
    shade(&painter, rect, &curve, curve[0][1]);
    trace(&painter, rect, &curve, (2.5, theme::current().line));
    for (_, point) in shape.handles() {
        dot(&painter, place(rect, point), 4.5);
    }

    let held = &mut cx.state.voix.handle;
    let at = pointer(&response);
    if response.drag_started() {
        *held = at.map(|at| shape.nearest(at));
    }
    if let Some(handle) = *held {
        let to = at.map_or(shape, |at| shape.drag(handle, at));
        let targets: &[_] = match handle {
            Handle::Delay => &[(&volume.delay, to.delay)],
            Handle::Attack => &[(&env.attack, to.attack)],
            Handle::Decay => &[(&env.decay, to.decay), (&env.sustain, to.sustain)],
            Handle::Release => &[(&env.release, to.release)],
        };
        for &(param, value) in targets {
            send(cx.setter, param, &response, Some(value));
        }
    }
    if response.drag_stopped() {
        *held = None;
    }
    response.on_hover_cursor(CursorIcon::Grab);

    let knobs = [
        ("Délai", &volume.delay),
        ("Attaque", &env.attack),
        ("Déclin", &env.decay),
        ("Maintien", &env.sustain),
        ("Relâche", &env.release),
    ];
    cells(ui, knobs.len(), KNOB, |ui, i| {
        Knob::new(knobs[i].0, knobs[i].1).width(KNOB.x).show(ui, cx);
    });
}

fn noise(ui: &mut Ui, cx: &mut Cx, n: usize) {
    let (p, setter) = (cx.params, cx.setter);
    let (name, noise) = (SOURCE_NAMES[NOISE + n], &p.noise[n]);
    let envelope = cx.state.voix.envelope[1 + n];
    line(ui, |ui| {
        power(ui, setter, name, &noise.on);
        title(ui, name, theme::current().ink);
        if envelope {
            at_right(ui, |ui| envelope_button(ui, cx, 1 + n));
            return;
        }
        let width = ui.available_width() - LINE - ENV - 2.0 * 8.0;
        sample_menu(ui, cx, &format!("Sample, {name}"), n, width);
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
        let dialog = &mut cx.state.voix.dialogs[n];
        if icon_button(ui, &label, !dialog.is_open(), false, &[&FOLDER]).clicked() {
            dialog.open::<Sample>();
        }
        at_right(ui, |ui| envelope_button(ui, cx, 1 + n));
    });
    dimmed(ui, noise.on.value(), |ui| {
        if envelope {
            return volume(ui, cx, name, &noise.volume);
        }
        noise_display(ui, setter, name, noise);
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), KNOB.y));
        let (knobs, switches) = row.split_left_right_at_x(row.right() - 68.0);
        ui.scope_builder(UiBuilder::new().max_rect(knobs), |ui| {
            // Les cases débordent un peu l'une sur l'autre : quatre boutons et deux interrupteurs par ligne.
            cells(ui, 4, KNOB, |ui, i| {
                match i {
                    0 => Knob::new("Niveau", &noise.level)
                        .dest(Dest::Noise1Level.nth(n))
                        .width(KNOB.x)
                        .show(ui, cx),
                    1 => Knob::new("Hauteur", &noise.semis)
                        .dest(Dest::Noise1Pitch.nth(n))
                        .width(KNOB.x)
                        .show(ui, cx),
                    2 => Knob::new("Début", &noise.start).width(KNOB.x).show(ui, cx),
                    _ => Knob::new("Panoram.", &noise.pan).width(KNOB.x).show(ui, cx),
                };
            });
        });
        ui.scope_builder(UiBuilder::new().max_rect(switches), |ui| {
            for (text, help, param) in [
                ("Boucle", "Lire en boucle", &noise.repeat),
                ("Clavier", "La hauteur suit le clavier", &noise.track),
            ] {
                if toggle(ui, text, &format!("{help}, {name}"), param.value(), 68.0) {
                    set(setter, param, !param.value());
                }
            }
        });
    });
}

/// Barres du bruit ou du sample, et repère de début à glisser.
fn noise_display(ui: &mut Ui, setter: &ParamSetter, name: &str, noise: &NoiseParams) {
    static BUILT_IN: LazyLock<[[f32; curves::BARS]; 3]> =
        LazyLock::new(|| [NoiseKind::White, NoiseKind::Pink, NoiseKind::Brown].map(curves::noise));
    let label = format!("{name}, aperçu, début à {}", noise.start);
    let (response, painter) = display(ui, 62.0, &label, Sense::DRAG);
    let (theme, rect) = (theme::current(), response.rect);
    let margin = 2.0 / rect.width();
    let span = 1.0 - 2.0 * margin;
    let bar = |i: usize, height: f32| {
        let x = margin + (i as f32 + 0.5) / curves::BARS as f32 * span;
        let y = (height * 0.44).max(0.011);
        let points = [[x, 0.5 - y], [x, 0.5 + y]].map(|p| place(rect, p));
        painter.line_segment(points, (1.7, theme.line));
    };
    let kind = noise.kind.value();
    if kind != NoiseKind::Sample {
        let bars = &BUILT_IN[kind.to_index()];
        bars.iter().enumerate().for_each(|(i, &b)| bar(i, b));
    } else if let Some(error) = noise.sample.error() {
        failure(&painter, rect, &error);
    } else if let Some(sample) = noise.sample.bars() {
        let bars = sample.frames.iter().enumerate();
        bars.for_each(|(i, &[b, _])| bar(i, b));
    }
    let start = noise.start.unmodulated_normalized_value();
    let x = place(rect, [margin + start * span, 0.0]).x;
    painter.vline(x, rect.y_range(), (2.5, theme.da));
    let to = pointer(&response).map_or(start, |[x, _]| (x - margin) / span);
    send(setter, &noise.start, &response, Some(to.clamp(0.0, 1.0)));
    response.on_hover_cursor(CursorIcon::ResizeHorizontal);
}

/// Bruits calculés, puis samples de l'utilisateur, communs aux deux bruits.
fn sample_menu(ui: &mut Ui, cx: &mut Cx, name: &str, n: usize, width: f32) {
    let (setter, noise) = (cx.setter, &cx.params.noise[n]);
    let kind = noise.kind.value();
    let file = noise.sample.name().filter(|_| kind == NoiseKind::Sample);
    let shown = match (&file, kind) {
        (Some(file), _) => file.strip_suffix(".wav").unwrap_or(file),
        (None, NoiseKind::Sample) => "Aucun sample",
        (None, kind) => NoiseKind::variants()[kind.to_index()],
    };
    let files = &cx.state.voix.samples;
    let response = menu(ui, name, width, shown, |ui| {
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

fn filter(ui: &mut Ui, cx: &mut Cx) {
    let (p, setter, theme) = (cx.params, cx.setter, theme::current());
    let present = |f: usize| p.filters[f].present.value();
    let all: Vec<usize> = (0..FILTERS).filter(|&f| present(f)).collect();
    // L'hôte ou un preset peut avoir retiré le filtre affiché, ou ne pas encore avoir appliqué un ajout.
    let wanted = cx.state.voix.filter;
    let f = if present(wanted) {
        wanted
    } else {
        all.first().copied().unwrap_or(0)
    };
    line(ui, |ui| {
        title(ui, "Filtre", theme.ink);
        // Au-delà de trois numéros, il faut la place des pointes.
        let margin = if all.len() > 3 { 6.0 } else { 0.0 };
        ui.add_space(margin);
        let width = ui.available_width() - 2.0 * (LINE + 8.0) - margin;
        // La molette suffit, sans Maj.
        ui.style_mut().always_scroll_the_only_direction = true;
        let tabs = ScrollArea::horizontal().max_width(width);
        let shown = tabs.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &i in &all {
                let label = format!("Filtre {}", i + 1);
                let left = ui.cursor().min;
                if toggle(ui, &(i + 1).to_string(), &label, i == f, LINE) {
                    cx.state.voix.filter = i;
                    cx.state.voix.filter_message.clear();
                }
                // Les six numéros ne tiennent pas ensemble.
                if i == f && cx.state.voix.revealed != f {
                    // Un bout des voisins reste visible, à portée de clic.
                    let tab = Rect::from_min_size(left, Vec2::splat(LINE));
                    ui.scroll_to_rect(tab.expand2(vec2(LINE / 2.0, 0.0)), None);
                    cx.state.voix.revealed = f;
                }
            }
        });
        // Une pointe de chaque côté où des numéros sont cachés.
        let (view, offset) = (shown.inner_rect, shown.state.clamped_offset().x);
        let hidden = shown.content_size.x - view.width() - offset;
        for (more, x, out) in [
            (offset > 1.0, view.left() - 5.0, -4.0),
            (hidden > 1.0, view.right() + 5.0, 4.0),
        ] {
            if more {
                let tip = Pos2::new(x + out, view.center().y);
                let points = [-5.0, 0.0, 5.0].map(|y: f32| {
                    let back = if y == 0.0 { 0.0 } else { out };
                    tip + vec2(-back, y)
                });
                let stroke = Stroke::new(1.8, theme.ink);
                ui.painter().line(points.to_vec(), stroke);
            }
        }
        at_right(ui, |ui| {
            const CROSS: [[[f32; 2]; 2]; 2] =
                [[[3.5, 3.5], [12.5, 12.5]], [[12.5, 3.5], [3.5, 12.5]]];
            const PLUS: [[[f32; 2]; 2]; 2] = [[[8.0, 3.0], [8.0, 13.0]], [[3.0, 8.0], [13.0, 8.0]]];
            let free = (0..FILTERS).find(|&f| !present(f));
            let add = icon_button(
                ui,
                "Nouveau filtre",
                free.is_some(),
                false,
                &[&PLUS[0], &PLUS[1]],
            );
            if add.clicked()
                && let Some(new) = free
            {
                add_filter(p, setter, new);
                cx.state.voix.filter = new;
                cx.state.voix.filter_message.clear();
            }
            let label = format!("Supprimer le filtre {}", f + 1);
            let remove = icon_button(ui, &label, all.len() > 1, false, &[&CROSS[0], &CROSS[1]]);
            if remove.clicked()
                && let Some((next, moved)) = remove_filter(p, setter, f)
            {
                let mut message = format!("Filtre {} supprimé.", f + 1);
                if !moved.is_empty() {
                    message += &format!(" {} : filtre {}.", moved.join(", "), next + 1);
                }
                cx.state.voix.filter = next;
                cx.state.voix.filter_message = message;
            }
        });
    });

    let filter = &p.filters[f];
    let kind = filter.kind.value();
    let width = ui.available_width();
    enum_menu(
        ui,
        setter,
        &format!("Type du filtre {}", f + 1),
        &filter.kind,
        width,
    );
    dimmed(ui, kind != FilterType::Off, |ui| {
        let label = format!("Réponse du filtre {}, coupure {}", f + 1, filter.cutoff);
        let (response, painter) = display(ui, 148.0, &label, Sense::DRAG);
        let rect = response.rect;
        let grid = Stroke::new(1.0, theme.grid);
        for x in [0.25, 0.5, 0.75] {
            painter.vline(place(rect, [x, 0.0]).x, rect.y_range(), grid);
        }
        painter.hline(rect.x_range(), rect.center().y, grid);
        let hz = filter.cutoff.unmodulated_plain_value();
        let resonance = filter.resonance.unmodulated_normalized_value();
        let curve = curves::filter(kind, hz, resonance, 240);
        shade(&painter, rect, &curve, 1.03);
        trace(&painter, rect, &curve, (2.5, theme.line));
        let peak = curves::filter_y(kind, hz, resonance, hz).clamp(0.05, 0.95);
        dot(&painter, place(rect, [curves::hz_to_x(hz), peak]), 6.0);

        let (cutoff, resonance) = pointer(&response).map_or(
            (filter.cutoff.unmodulated_normalized_value(), resonance),
            |[x, y]| {
                let hz = curves::x_to_hz(x);
                (filter.cutoff.preview_normalized(hz), 1.0 - y)
            },
        );
        send(setter, &filter.cutoff, &response, Some(cutoff));
        send(
            setter,
            &filter.resonance,
            &response,
            Some(resonance.clamp(0.0, 1.0)),
        );
        response.on_hover_cursor(CursorIcon::Crosshair);

        cells(ui, 3, WIDE_KNOB, |ui, i| {
            match i {
                0 => Knob::new("Coupure", &filter.cutoff)
                    .dest(Dest::Filter1Cutoff.nth(f))
                    .show(ui, cx),
                1 => Knob::new("Résonance", &filter.resonance)
                    .dest(Dest::Filter1Resonance.nth(f))
                    .show(ui, cx),
                _ => Knob::new("Enveloppe", &filter.amount).show(ui, cx),
            };
        });
    });

    subtitle(ui, "Filtre de chaque source");
    ui.spacing_mut().interact_size.y = 28.0;
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut used = false;
    for (source, name) in p.sources().iter().zip(SOURCE_NAMES) {
        let here = source.filter.value() == FilterChoice::of(f);
        used |= here;
        let color = if here { theme.ink } else { theme.mut_ };
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), 28.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.colored_label(color, name);
                ui.add_space((row.left() + 68.0 - ui.next_widget_position().x).max(0.0));
                if filter_menu(ui, setter, &format!("Filtre de {name}"), p, source.filter) {
                    cx.state.voix.filter_message.clear();
                }
            },
        );
    }
    let message = match cx.state.voix.filter_message.as_str() {
        "" if !used => "Aucune source dans ce filtre.",
        message => message,
    };
    ui.label(RichText::new(message).size(13.0).color(theme.mut_));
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

/// Choix du filtre d'une source parmi ceux qui existent. Vrai quand il change.
fn filter_menu(
    ui: &mut Ui,
    setter: &ParamSetter,
    label: &str,
    params: &SynthParams,
    choice: &EnumParam<FilterChoice>,
) -> bool {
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
    let mut changed = false;
    menu(ui, label, ui.available_width(), name(current), |ui| {
        for option in options() {
            if menu_item(ui, option == current, name(option)) {
                set(setter, choice, option);
                changed = true;
            }
        }
    });
    changed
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
        max: Pos2::new(1248.0, 610.0),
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
        // Position de l'oscillateur 2 : tout en haut du cadre.
        let calls = slide(&p, &mut state, [400.0, 150.0], [400.0, 95.0]);
        assert_eq!(p.osc[1].position.value(), 1.0);
        assert_eq!((calls[0], calls[calls.len() - 1]), ("begin", "end"));
        assert_eq!(calls.iter().filter(|c| **c == "begin").count(), 1);

        // Début du bruit 1, au milieu du cadre.
        slide(
            &p,
            &mut state,
            [360.0, 470.0],
            [328.0 + 12.0 + 146.0, 470.0],
        );
        assert!((p.noise[0].start.value() - 0.5).abs() < 0.01);

        // Filtre : au milieu, 632 Hz, et la résonance à moitié.
        let left = 984.0 + 12.0;
        slide(
            &p,
            &mut state,
            [left + 20.0, 120.0],
            [left + 120.0, 92.0 + 74.0],
        );
        let filter = &p.filters[0];
        assert!(
            (filter.cutoff.value() - 632.0).abs() < 8.0,
            "{}",
            filter.cutoff.value()
        );
        assert!((filter.resonance.value() - 0.5).abs() < 0.01);

        // Point du déclin et du maintien du sub : il part de là où il est dessiné.
        state.voix.envelope[0] = true;
        let volume = &p.sub.volume;
        let shape = Envelope {
            delay: volume.delay.unmodulated_normalized_value(),
            attack: volume.env.attack.unmodulated_normalized_value(),
            decay: volume.env.decay.unmodulated_normalized_value(),
            sustain: volume.env.sustain.unmodulated_normalized_value(),
            release: volume.env.release.unmodulated_normalized_value(),
        };
        let at = |[x, y]: Point| [12.0 + 292.0 * x, 392.0 + 12.0 + 40.0 + 62.0 * y];
        let (_, from) = shape.handles()[2];
        let attack = volume.env.attack.value();
        let calls = slide(&p, &mut state, at(from), at([from[0] + 0.05, 1.0]));
        assert_eq!(volume.env.sustain.value(), 0.0);
        assert!(volume.env.decay.unmodulated_normalized_value() > shape.decay);
        assert_eq!(volume.env.attack.value(), attack);
        assert_eq!(calls.iter().filter(|c| **c == "end").count(), 2);
        assert!(state.voix.handle.is_none());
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
        for envelope in [false, true] {
            let (ctx, mut state) = (egui::Context::default(), ui::State::new(Browser::new(None)));
            state.voix.envelope = [envelope; 1 + NOISES];
            state.voix.filter_message =
                "Filtre 2 supprimé. Osc 1, Osc 2, Osc 3, Sub : filtre 1.".into();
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
                    if let Shape::Text(text) = shape.shape {
                        let content = text.galley.text();
                        assert!(!content.contains("use of widget ID"), "{content}");
                        let rect = text.visual_bounding_rect();
                        if !content.is_empty() {
                            assert!(
                                rect.right() <= 1248.0 && rect.bottom() <= 598.0,
                                "{content} {rect}"
                            );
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
                table_menu(ui, cx, "Table", 0, 200.0);
            });
            output.textures_delta.clear();
            output.shapes.iter().any(|s| {
                matches!(&s.shape, Shape::Text(t) if t.galley.text() == last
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
