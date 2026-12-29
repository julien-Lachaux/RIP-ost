//! Vue Modulation : matrice, enveloppes, LFO et mode de jeu.

use egui::{
    Button, ComboBox, EventFilter, Key, Mesh, Painter, Pos2, Rect, Response, ScrollArea, Sense,
    Shape as Paint, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{menu_item, panel_at, set, slider};
use super::knob::Knob;
use crate::modulation::lfo::{Drawings, GRID, Shape, Sync};
use crate::modulation::params::EnvParams;
use crate::modulation::{LFOS, ROUTES, Source, links};
use crate::params::SynthParams;
use crate::theme;

const GAP: f32 = 12.0;
const ROW: f32 = 32.0;
/// Hauteur de la vue, entre l'en-tête et la barre du bas.
const HEIGHT: f32 = 598.0;
const MATRIX_HEIGHT: f32 = 348.0;
const PLAY_WIDTH: f32 = 340.0;
/// Place du champ de saisie, après le curseur d'une quantité.
const VALUE_WIDTH: f32 = 80.0;
/// Taille des afficheurs dans la maquette ; leurs tracés sont calculés dans ce repère.
const DISPLAY: [f32; 2] = [418.0, 90.0];
/// Pas des flèches haut et bas dans un dessin de LFO, sur une amplitude de -1 à 1.
const KEY_STEP: f32 = 0.05;
const ENVS: [&str; 4] = ["Env 1, ampli", "Filtres", "Env 2", "Env 3"];

#[derive(Default)]
pub struct State {
    /// Lignes à montrer même sans source : dans les réglages, rien ne les distingue d'un emplacement libre.
    open: [bool; ROUTES],
    env: usize,
    /// Point de l'enveloppe tenu par la souris.
    handle: usize,
    lfo: usize,
    /// Dernière position du crayon, pendant un geste.
    pencil: Option<[f32; 2]>,
    /// Case du dessin choisie au clavier.
    cell: usize,
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let area = ui.available_rect_before_wrap();
    let area = area.with_max_y(area.top() + HEIGHT);
    let (top, bottom) = area.split_top_bottom_at_y(area.top() + MATRIX_HEIGHT);
    let bottom = bottom.with_min_y(bottom.top() + GAP);
    let (left, play_area) = bottom.split_left_right_at_x(bottom.right() - PLAY_WIDTH);
    let half = (left.width() - 2.0 * GAP) / 2.0;
    let env_area = left.with_max_x(left.left() + half);
    let lfo_area = env_area.translate(vec2(half + GAP, 0.0));
    panel(ui, top, |ui| matrix(ui, cx));
    panel(ui, env_area, |ui| envelopes(ui, cx));
    panel(ui, lfo_area, |ui| lfos(ui, cx));
    panel(ui, play_area, |ui| play(ui, cx));
    ui.advance_cursor_after_rect(area);
}

fn panel(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    panel_at(ui, rect, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        add(ui);
    });
}

fn inside(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    add(&mut child);
}

/// Nom pour les lecteurs d'écran d'un contrôle sans texte.
fn name(ui: &Ui, response: &Response, name: String) {
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(name));
}

fn matrix(ui: &mut Ui, cx: &mut Cx) {
    let (p, setter) = (cx.params, cx.setter);
    let routes = &p.modulation.routes;
    let open = &mut cx.state.modulation.open;
    // Une liaison qui a une source peut être retirée ailleurs : elle ne laisse pas de ligne vide.
    for (open, route) in open.iter_mut().zip(routes) {
        *open &= route.source.value() == Source::None;
    }
    let shown =
        |open: &[bool; ROUTES], i: usize| open[i] || routes[i].source.value() != Source::None;
    let count = (0..ROUTES).filter(|&i| shown(open, i)).count();
    ui.horizontal(|ui| {
        ui.set_height(ROW);
        ui.heading("Matrice de modulation");
        ui.weak(format!("{count} sur {ROUTES}"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add = Button::new("Ajouter une liaison").min_size(vec2(0.0, ROW));
            if ui.add_enabled(count < ROUTES, add).clicked()
                && let Some(i) = (0..ROUTES).find(|&i| !shown(open, i))
            {
                links::remove(routes, setter, i);
                open[i] = true;
            }
        });
    });

    let columns = |rect: Rect| {
        let mut left = rect.left();
        [0.24, 0.28, 0.40, 0.08].map(|part| {
            let cell = rect
                .with_min_x(left)
                .with_max_x(left + part * rect.width() - GAP);
            left += part * rect.width();
            cell
        })
    };
    let (_, header) = ui.allocate_space(vec2(ui.available_width(), 18.0));
    for (cell, title) in
        columns(header)
            .into_iter()
            .zip(["Source", "Destination", "Quantité", "Retirer"])
    {
        inside(ui, cell, |ui| {
            ui.weak(title);
        });
    }

    let present = p.filters.each_ref().map(|f| f.present.value());
    let effects = p.effects.filter.each_ref().map(|f| f.position.value() > 0);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for i in (0..ROUTES).filter(|&i| shown(open, i)).collect::<Vec<_>>() {
            let route = &routes[i];
            let (_, row) = ui.allocate_space(vec2(ui.available_width(), ROW));
            let [source, dest, quantity, remove] = columns(row);
            let link = format!("{} vers {}", text(&route.source), text(&route.dest));
            inside(ui, source, |ui| {
                let sources = (0..Source::variants().len()).map(Source::from_index);
                let label = format!("Source de la liaison {}", i + 1);
                // Revenue à « Aucune », la ligne reste affichée.
                if menu(ui, setter, ("source", i), label, &route.source, sources) {
                    open[i] = true;
                }
            });
            inside(ui, dest, |ui| {
                let label = format!("Destination de la liaison {}", i + 1);
                let dests = links::dests(present, effects);
                menu(ui, setter, ("dest", i), label, &route.dest, dests);
            });
            inside(ui, quantity, |ui| {
                ui.spacing_mut().slider_width = ui.available_width() - VALUE_WIDTH;
                ui.visuals_mut().selection.bg_fill = theme::current().modulation;
                // De -100 à 100 %, par pas de 1 %.
                let response = ui
                    .horizontal_centered(|ui| slider(ui, setter, &route.amount, Some(1.0 / 200.0)))
                    .inner;
                name(ui, &response, format!("Quantité, {link}"));
            });
            inside(ui, remove, |ui| {
                let response = ui.add_sized([ROW, ROW], Button::new("×"));
                name(ui, &response, format!("Retirer {link}"));
                if response.clicked() {
                    links::remove(routes, setter, i);
                    open[i] = false;
                }
            });
        }
    });
}

fn text<T: Enum + PartialEq + 'static>(param: &EnumParam<T>) -> &'static str {
    T::variants()[param.value().to_index()]
}

/// Menu déroulant d'un réglage à choix. Vrai quand un choix vient d'être fait.
pub fn menu<T: Enum + PartialEq + Copy + 'static>(
    ui: &mut Ui,
    setter: &ParamSetter,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: String,
    param: &EnumParam<T>,
    options: impl Iterator<Item = T>,
) -> bool {
    let current = param.value();
    let mut changed = false;
    ui.spacing_mut().interact_size.y = ROW;
    let response = ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(text(param))
        .show_ui(ui, |ui| {
            for option in options {
                if menu_item(ui, option == current, T::variants()[option.to_index()]) {
                    set(setter, param, option);
                    changed = true;
                }
            }
        })
        .response;
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    name(ui, &response, format!("{label} : {}", text(param)));
    changed
}

/// Onglets d'un panneau.
fn tabs<'a>(ui: &mut Ui, selected: &mut usize, titles: impl Iterator<Item = &'a str>) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for (i, title) in titles.enumerate() {
        let tab = Button::selectable(*selected == i, title).min_size(vec2(0.0, ROW));
        if ui.add(tab).clicked() {
            *selected = i;
        }
    }
}

/// Afficheur vide, et passage du repère de `DISPLAY` à l'écran.
fn display(ui: &mut Ui, sense: Sense) -> (Response, Painter, impl Fn([f32; 2]) -> Pos2 + use<>) {
    let size = vec2(ui.available_width(), DISPLAY[1]);
    let (response, painter) = ui.allocate_painter(size, sense);
    let rect = response.rect;
    painter.rect_filled(rect, 6.0, theme::current().dsp);
    let scale = rect.size() / vec2(DISPLAY[0], DISPLAY[1]);
    let to_screen = move |[x, y]: [f32; 2]| rect.min + vec2(x, y) * scale;
    (response, painter, to_screen)
}

/// Position de la souris dans le repère de `DISPLAY`, tant que le bouton est enfoncé sur l'afficheur.
fn pointer(response: &Response) -> Option<[f32; 2]> {
    let pos = response
        .is_pointer_button_down_on()
        .then(|| response.interact_pointer_pos())??;
    let at = (pos - response.rect.min) / response.rect.size();
    Some([at.x * DISPLAY[0], at.y * DISPLAY[1]])
}

fn envelopes(ui: &mut Ui, cx: &mut Cx) {
    let (p, setter) = (cx.params, cx.setter);
    let state = &mut cx.state.modulation;
    ui.horizontal(|ui| tabs(ui, &mut state.env, ENVS.into_iter()));
    let env = envelope(p, state.env);

    // Les boutons rotatifs font la même chose au clavier : ni focus ni nom pour cette courbe.
    let (response, painter, to_screen) = display(ui, Sense::DRAG);
    let values = env.map(|param| param.unmodulated_normalized_value());
    if let Some(at) = pointer(&response) {
        let start = response.drag_started() || ui.input(|i| i.pointer.primary_pressed());
        if start {
            state.handle = nearest(values, at);
            for &i in HANDLES[state.handle] {
                setter.begin_set_parameter(env[i]);
            }
        }
        let new = drag(values, state.handle, at);
        for &i in HANDLES[state.handle] {
            if new[i] != values[i] {
                setter.set_parameter_normalized(env[i], new[i]);
            }
        }
    }
    if response.drag_stopped() {
        for &i in HANDLES[state.handle] {
            setter.end_set_parameter(env[i]);
        }
    }

    let colors = theme::current();
    let curve: Vec<Pos2> = outline(values).into_iter().map(&to_screen).collect();
    let mut fill = Mesh::default();
    for point in &curve {
        let i = fill.vertices.len() as u32;
        let color = colors.line.gamma_multiply(0.12);
        fill.colored_vertex(*point, color);
        fill.colored_vertex(pos2(point.x, to_screen([0.0, FLOOR]).y), color);
        if i > 0 {
            fill.add_triangle(i - 2, i - 1, i);
            fill.add_triangle(i - 1, i, i + 1);
        }
    }
    painter.add(Paint::mesh(fill));
    painter.line(curve, Stroke::new(2.5, colors.line));
    for handle in handles(values) {
        let stroke = Stroke::new(2.5, colors.line);
        painter.circle(to_screen(handle), 5.0, colors.dsp, stroke);
    }

    ui.columns(4, |columns| {
        let labels = ["Attaque", "Déclin", "Maintien", "Relâche"];
        for ((ui, label), param) in columns.iter_mut().zip(labels).zip(env) {
            ui.vertical_centered(|ui| Knob::new(label, param).show(ui, cx));
        }
    });
}

/// Attaque, déclin, maintien et relâchement de l'onglet `i`.
fn envelope(p: &SynthParams, i: usize) -> [&FloatParam; 4] {
    let env: &EnvParams = match i {
        0 => &p.env,
        1 => &p.filter_env,
        2 => &p.modulation.env2,
        _ => &p.modulation.env3,
    };
    [&env.attack, &env.decay, &env.sustain, &env.release]
}

/// Réglages que chaque point de l'enveloppe déplace.
const HANDLES: [&[usize]; 3] = [&[0], &[1, 2], &[3]];
const LEFT: f32 = 10.0;
/// Largeur d'une durée au maximum, puis du palier de maintien.
const SEGMENT: f32 = 122.0;
const PLATEAU: f32 = 32.0;
/// Ordonnées de 100 % et de 0.
const PEAK: f32 = 12.0;
const FLOOR: f32 = 80.0;

/// Points d'attaque, de déclin et de relâchement, d'après les valeurs normalisées.
fn handles([attack, decay, sustain, release]: [f32; 4]) -> [[f32; 2]; 3] {
    let a = LEFT + attack * SEGMENT;
    let d = a + decay * SEGMENT;
    let r = d + PLATEAU + release * SEGMENT;
    [[a, PEAK], [d, FLOOR - sustain * (FLOOR - PEAK)], [r, FLOOR]]
}

fn nearest(values: [f32; 4], [x, y]: [f32; 2]) -> usize {
    let distance = |[hx, hy]: [f32; 2]| (hx - x).hypot(hy - y);
    let handles = handles(values).map(distance);
    (0..3)
        .min_by(|&i, &j| handles[i].total_cmp(&handles[j]))
        .unwrap_or(0)
}

/// Valeurs normalisées après avoir amené un point sous la souris.
fn drag(mut values: [f32; 4], handle: usize, [x, y]: [f32; 2]) -> [f32; 4] {
    let [[a, _], [d, _], _] = handles(values);
    let length = |from: f32| ((x - from) / SEGMENT).clamp(0.0, 1.0);
    match handle {
        0 => values[0] = length(LEFT),
        1 => {
            values[1] = length(a);
            values[2] = ((FLOOR - y) / (FLOOR - PEAK)).clamp(0.0, 1.0);
        }
        _ => values[3] = length(d + PLATEAU),
    }
    values
}

/// Tracé de l'enveloppe. Les descentes sont exponentielles, comme dans le moteur.
fn outline(values: [f32; 4]) -> Vec<[f32; 2]> {
    let [a, d, r] = handles(values);
    let fall = |from: [f32; 2], to: [f32; 2]| {
        (0..=16).map(move |i| {
            let t = i as f32 / 16.0;
            let left = ((-5.0 * t).exp() - (-5.0f32).exp()) / (1.0 - (-5.0f32).exp());
            [
                from[0] + (to[0] - from[0]) * t,
                to[1] + (from[1] - to[1]) * left,
            ]
        })
    };
    let mut points = vec![[LEFT, FLOOR]];
    points.extend(fall(a, d));
    points.extend(fall([d[0] + PLATEAU, d[1]], r));
    points
}

fn lfos(ui: &mut Ui, cx: &mut Cx) {
    let (p, setter) = (cx.params, cx.setter);
    let state = &mut cx.state.modulation;
    let titles = ["LFO 1", "LFO 2", "LFO 3", "LFO 4"];
    const { assert!(LFOS == 4) };
    ui.horizontal(|ui| {
        tabs(ui, &mut state.lfo, titles.into_iter());
        let shape = &p.modulation.lfos[state.lfo].shape;
        let left = ui.available_width() - 148.0;
        ui.add_space(left.max(0.0));
        let shapes = (0..Shape::variants().len()).map(Shape::from_index);
        let label = format!("Forme du {}", titles[state.lfo]);
        menu(ui, setter, ("shape", state.lfo), label, shape, shapes);
    });
    let i = state.lfo;
    let lfo = &p.modulation.lfos[i];
    drawing(ui, setter, state, &p.modulation.drawings, &lfo.shape);

    ui.columns(3, |columns| {
        let [left, middle, right] = columns else {
            return;
        };
        left.weak("Synchro");
        let syncs = (0..Sync::variants().len()).map(Sync::from_index);
        let label = format!("Synchro du {}", titles[i]);
        menu(left, setter, ("sync", i), label, &lfo.sync, syncs);
        if lfo.sync.value() != Sync::Free {
            middle.multiply_opacity(0.6);
        }
        middle.vertical_centered(|ui| Knob::new("Vitesse", &lfo.hz).show(ui, cx));
        right.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let on = lfo.retrigger.value();
            let button = Button::selectable(on, "Relance par note").min_size(vec2(0.0, ROW));
            if ui.add(button).clicked() {
                set(setter, &lfo.retrigger, !on);
            }
        });
    });
}

/// Courbe d'un LFO. Le crayon, ou les flèches, la transforment en dessin.
fn drawing(
    ui: &mut Ui,
    setter: &ParamSetter,
    state: &mut State,
    drawings: &Drawings,
    shape: &EnumParam<Shape>,
) {
    let lfo = state.lfo;
    let (response, painter, to_screen) = display(ui, Sense::click_and_drag());
    name(
        ui,
        &response,
        format!("Dessin du LFO {}, flèches pour le retoucher", lfo + 1),
    );
    const MIDDLE: f32 = DISPLAY[1] / 2.0;
    const HEIGHT: f32 = 37.0;
    // Une forme intégrée devient le point de départ du dessin.
    let start = || {
        if shape.value() != Shape::Drawn {
            drawings.trace(lfo, shape.value());
            set(setter, shape, Shape::Drawn);
        }
    };
    if let Some([x, y]) = pointer(&response) {
        let at = [x / DISPLAY[0], (MIDDLE - y) / HEIGHT];
        if state.pencil.is_none() {
            response.request_focus();
            start();
        }
        drawings.paint(lfo, state.pencil.unwrap_or(at), at);
        state.pencil = Some(at);
        state.cell = (at[0].clamp(0.0, 1.0) * GRID as f32).round() as usize;
    } else {
        state.pencil = None;
    }

    let colors = theme::current();
    if response.has_focus() {
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        let presses = |key| ui.input(|i| i.num_presses(key));
        state.cell = (state.cell + presses(Key::ArrowRight))
            .saturating_sub(presses(Key::ArrowLeft))
            .min(GRID);
        let steps = presses(Key::ArrowUp) as f32 - presses(Key::ArrowDown) as f32;
        let x = state.cell as f32 / GRID as f32;
        if steps != 0.0 {
            start();
            let y = drawings.value(lfo, Shape::Drawn, x) + steps * KEY_STEP;
            drawings.paint(lfo, [x, y], [x, y]);
        }
        let x = to_screen([x * DISPLAY[0], 0.0]).x;
        let stroke = Stroke::new(3.0, colors.modulation);
        painter.vline(x, response.rect.y_range(), stroke);
        let stroke = Stroke::new(2.0, colors.ink);
        painter.rect_stroke(response.rect, 6.0, stroke, StrokeKind::Inside);
    }

    let grid = Stroke::new(1.0, colors.grid);
    for quarter in 1..4 {
        let x = to_screen([DISPLAY[0] * quarter as f32 / 4.0, 0.0]).x;
        painter.vline(x, response.rect.y_range(), grid);
    }
    painter.hline(response.rect.x_range(), response.rect.center().y, grid);
    const STEPS: usize = 4 * GRID;
    let curve = (0..=STEPS).map(|i| {
        let x = i as f32 / STEPS as f32;
        let y = drawings.value(lfo, shape.value(), x);
        to_screen([x * DISPLAY[0], MIDDLE - y * HEIGHT])
    });
    painter.line(curve.collect(), Stroke::new(2.5, colors.line));
}

fn play(ui: &mut Ui, cx: &mut Cx) {
    let (p, setter) = (cx.params, cx.setter);
    ui.heading("Jeu");
    let (_, rest) = ui.allocate_space(ui.available_size());
    let (knob, mode) = rest.split_top_bottom_at_y(rest.bottom() - ROW);
    inside(ui, knob.shrink2(vec2(0.0, 24.0)), |ui| {
        ui.vertical_centered(|ui| Knob::new("Glissando", &p.glide).show(ui, cx));
    });
    inside(ui, mode, |ui| {
        ui.horizontal(|ui| {
            ui.weak("Mode de jeu");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (mono, title) in [(true, "Mono"), (false, "Poly")] {
                    let on = p.mono.value() == mono;
                    let button = Button::selectable(on, title).min_size(vec2(0.0, ROW));
                    if ui.add(button).clicked() && !on {
                        set(setter, &p.mono, mono);
                    }
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use egui::{
        Event, Modifiers, PointerButton, RawInput,
        accesskit::{NodeId, Role},
    };

    use super::super::State as Views;
    use super::super::testing::Host;
    use super::*;
    use crate::browser::Browser;
    use crate::dsp::FILTERS;
    use crate::effects::COPIES;
    use crate::modulation::Dest;

    /// Taille de la vue dans la fenêtre par défaut.
    const SIZE: egui::Vec2 = vec2(1248.0, HEIGHT);

    /// La vue ouverte dans une fenêtre factice.
    struct Window {
        ctx: egui::Context,
        host: Host,
        p: SynthParams,
        state: Views,
        /// Nom, rôle, cadre et blocage des éléments de la dernière image.
        nodes: Vec<(String, Role, Rect, bool)>,
    }

    impl Window {
        fn open() -> Self {
            let mut window = Self {
                ctx: egui::Context::default(),
                host: Host::default(),
                p: SynthParams::default(),
                state: Views::new(Browser::new(None)),
                nodes: vec![],
            };
            window.ctx.enable_accesskit();
            window.frame(vec![]);
            window.frame(vec![]);
            window
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                events,
                ..Default::default()
            };
            let mut output = self.ctx.run_ui(input, |ui| {
                let mut cx = Cx {
                    params: &self.p,
                    setter: &ParamSetter::new(&self.host),
                    state: &mut self.state,
                };
                show(ui, &mut cx);
            });
            output.textures_delta.clear();
            let update = output.platform_output.accesskit_update.unwrap();
            let text = |id: &NodeId| {
                let node = &update.nodes.iter().find(|(other, _)| other == id)?.1;
                node.label().or(node.value()).map(str::to_owned)
            };
            self.nodes = (update.nodes.iter())
                .filter_map(|(id, node)| {
                    let b = node.bounds()?;
                    let [x0, y0, x1, y1] = [b.x0, b.y0, b.x1, b.y1].map(|v| v as f32);
                    let rect = Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
                    // Une étiquette liée passe avant le nom propre, comme dans un lecteur d'écran.
                    let name = text(node.labelled_by().first().unwrap_or(id));
                    Some((
                        name.unwrap_or_default(),
                        node.role(),
                        rect,
                        node.is_disabled(),
                    ))
                })
                .collect();
        }

        fn find(&self, name: &str) -> Option<Rect> {
            let node = self.nodes.iter().find(|node| node.0.starts_with(name));
            node.map(|node| node.2)
        }

        fn rect(&self, name: &str) -> Rect {
            self.find(name)
                .unwrap_or_else(|| panic!("{name} : {:?}", self.nodes))
        }

        /// Débuts et fins de geste reçus par l'hôte depuis le dernier appel.
        fn gestures(&self) -> [usize; 2] {
            let calls = self.host.take();
            ["begin", "end"].map(|name| calls.iter().filter(|&&c| c == name).count())
        }

        fn mouse(&mut self, pos: Pos2, pressed: Option<bool>) {
            let button = pressed.map(|pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame(
                [Event::PointerMoved(pos)]
                    .into_iter()
                    .chain(button)
                    .collect(),
            );
        }

        fn click(&mut self, name: &str) {
            let pos = self.rect(name).center();
            self.mouse(pos, None);
            self.mouse(pos, Some(true));
            self.mouse(pos, Some(false));
            self.frame(vec![]);
        }

        fn stroke(&mut self, path: &[Pos2]) {
            self.mouse(path[0], None);
            self.mouse(path[0], Some(true));
            for &pos in &path[1..] {
                self.mouse(pos, None);
            }
            self.mouse(path[path.len() - 1], Some(false));
            self.frame(vec![]);
        }

        fn key(&mut self, key: Key) {
            self.frame(super::super::testing::key(key));
            // Le focus ne garde les flèches pour lui qu'à l'image suivante.
            self.frame(vec![]);
        }
    }

    #[test]
    fn la_matrice_ajoute_choisit_et_retire_une_liaison() {
        let mut w = Window::open();
        assert!(w.find("0 sur 16").is_some());
        w.click("Ajouter une liaison");
        assert!(w.find("1 sur 16").is_some());
        let route = |w: &Window| {
            let r = &w.p.modulation.routes[0];
            (r.source.value(), r.dest.value(), r.amount.value())
        };
        assert_eq!(route(&w), (Source::None, Dest::Osc1Position, 0.0));

        w.click("Source de la liaison 1");
        w.click("LFO 1");
        assert_eq!(route(&w).0, Source::Lfo1);
        // Revenue à « Aucune », la ligne reste affichée.
        w.click("Source de la liaison 1");
        w.click("Aucune");
        assert_eq!(route(&w).0, Source::None);
        assert!(w.find("1 sur 16").is_some());

        w.click("Retirer Aucune vers");
        assert!(w.find("0 sur 16").is_some());
    }

    #[test]
    fn une_liaison_retiree_ailleurs_ne_laisse_pas_de_ligne() {
        let mut w = Window::open();
        w.click("Ajouter une liaison");
        w.click("Source de la liaison 1");
        w.click("LFO 1");
        links::remove(&w.p.modulation.routes, &ParamSetter::new(&w.host), 0);
        w.frame(vec![]);
        assert!(w.find("0 sur 16").is_some());
    }

    #[test]
    fn la_matrice_pleine_bloque_l_ajout() {
        let mut w = Window::open();
        let setter = &ParamSetter::new(&w.host);
        for dest in links::dests([true; FILTERS], [true; COPIES]).take(ROUTES) {
            links::connect(&w.p.modulation.routes, setter, Source::Macro1, dest, 0.2);
        }
        w.frame(vec![]);
        assert!(w.find("16 sur 16").is_some());
        let disabled =
            |node: &(String, Role, Rect, bool)| node.0 == "Ajouter une liaison" && node.3;
        assert!(w.nodes.iter().any(disabled));
    }

    #[test]
    fn une_quantite_se_regle_au_clavier_par_pas_de_un_pour_cent() {
        let mut w = Window::open();
        let setter = &ParamSetter::new(&w.host);
        let routes = &w.p.modulation.routes;
        links::connect(routes, setter, Source::Lfo1, Dest::Osc1Position, 0.25);
        w.frame(vec![]);
        // Ajout, source, destination, puis quantité.
        for _ in 0..4 {
            w.key(Key::Tab);
        }
        for (key, text) in [
            (Key::ArrowRight, "+26 %"),
            (Key::ArrowLeft, "+25 %"),
            (Key::ArrowLeft, "+24 %"),
        ] {
            w.gestures();
            w.key(key);
            assert_eq!(w.p.modulation.routes[0].amount.to_string(), text);
            assert_eq!(w.gestures(), [1, 1]);
        }
        // Ce qui s'affiche se relit.
        let amount = &w.p.modulation.routes[0].amount;
        for value in [-1.0, -0.3, 0.0, 0.07, 1.0] {
            let normalized = amount.preview_normalized(value);
            let text = amount.normalized_value_to_string(normalized, true);
            let read = amount.string_to_normalized_value(&text).unwrap();
            assert!((read - normalized).abs() < 1e-6, "{text}");
        }
    }

    #[test]
    fn chaque_controle_a_un_nom_et_tient_dans_la_vue() {
        let mut w = Window::open();
        w.click("Ajouter une liaison");
        for (name, role, rect, _) in &w.nodes {
            let interactive = matches!(role, Role::Button | Role::ComboBox | Role::Slider);
            assert!(
                !interactive || !name.is_empty(),
                "{role:?} sans nom, {rect}"
            );
            let view = Rect::from_min_size(Pos2::ZERO, SIZE);
            assert!(view.expand(0.5).contains_rect(*rect), "{name} : {rect}");
        }
    }

    #[test]
    fn amener_un_point_quelque_part_l_y_place() {
        let values = [0.2, 0.3, 0.5, 0.4];
        for i in 0..3 {
            let at = handles(values)[i];
            assert_eq!(nearest(values, at), i);
            let target = [at[0] + 10.0, if i == 1 { at[1] - 10.0 } else { at[1] }];
            let moved = handles(drag(values, i, target))[i];
            assert!((moved[0] - target[0]).abs() < 1e-3 && (moved[1] - target[1]).abs() < 1e-3);
            // Hors du cadre, les valeurs restent dans leurs bornes.
            for far in [[-1e4, -1e4], [1e4, 1e4]] {
                let new = drag(values, i, far);
                assert!(new.iter().all(|v| (0.0..=1.0).contains(v)), "{new:?}");
            }
        }
        // Toutes les durées au maximum tiennent dans l'afficheur.
        assert!(handles([1.0; 4])[2][0] <= DISPLAY[0]);
        assert!(outline([0.0; 4]).iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn un_point_d_enveloppe_se_deplace_en_un_seul_geste() {
        let mut w = Window::open();
        let tab = w.rect("Env 2");
        w.click("Env 2");
        let env = |w: &Window| envelope(&w.p, 2).map(|param| param.unmodulated_normalized_value());
        let before = env(&w);
        let width = (SIZE.x - PLAY_WIDTH - 2.0 * GAP) / 2.0 - 24.0;
        let display = Rect::from_min_size(pos2(12.0, tab.bottom() + 8.0), vec2(width, DISPLAY[1]));
        let [x, y] = handles(before)[1];
        let from = display.min + vec2(x, y) * display.size() / vec2(DISPLAY[0], DISPLAY[1]);
        w.gestures();
        w.stroke(&[from, from + vec2(5.0, -5.0), from + vec2(20.0, -20.0)]);
        // Déclin et maintien : un geste chacun.
        assert_eq!(w.gestures(), [2, 2]);
        let after = env(&w);
        assert!(
            after[1] > before[1] && after[2] > before[2],
            "{before:?} {after:?}"
        );
        assert_eq!([after[0], after[3]], [before[0], before[3]]);
    }

    #[test]
    fn le_crayon_puis_les_fleches_dessinent_le_lfo_choisi() {
        let mut w = Window::open();
        w.click("LFO 2");
        let display = w.rect("Dessin du LFO 2");
        w.gestures();
        let at = |x: f32, y: f32| display.min + display.size() * vec2(x, y);
        w.stroke(&[at(0.25, 0.9), at(0.5, 0.9)]);
        assert_eq!(w.gestures(), [1, 1], "seule la forme change");
        let shape = |w: &Window, i: usize| w.p.modulation.lfos[i].shape.value();
        assert!(shape(&w, 1) == Shape::Drawn && shape(&w, 0) == Shape::Sine);
        let value = |w: &Window, x| w.p.modulation.drawings.value(1, Shape::Drawn, x);
        assert!(value(&w, 0.375) < -0.8, "{}", value(&w, 0.375));
        // Hors du trait, le sinus de départ est resté.
        assert!((value(&w, 0.75) + 1.0).abs() < 0.01, "{}", value(&w, 0.75));

        // Le crayon a laissé le focus sur sa dernière case.
        let before = value(&w, 0.5);
        w.key(Key::ArrowUp);
        assert!((value(&w, 0.5) - before - KEY_STEP).abs() < 1e-3);
        let next = 33.0 / GRID as f32;
        let before = value(&w, next);
        w.key(Key::ArrowRight);
        w.key(Key::ArrowDown);
        assert!((value(&w, next) - before + KEY_STEP).abs() < 1e-3);
    }

    #[test]
    fn le_mode_de_jeu_et_la_relance_se_changent() {
        let mut w = Window::open();
        w.click("Mono");
        assert!(w.p.mono.value());
        w.click("Poly");
        assert!(!w.p.mono.value());
        assert!(w.p.modulation.lfos[0].retrigger.value());
        w.click("Relance par note");
        assert!(!w.p.modulation.lfos[0].retrigger.value());
    }
}
