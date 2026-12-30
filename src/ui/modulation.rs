//! Vue Modulation : matrice, enveloppes, LFO et mode de jeu.

use egui::{Button, ComboBox, Rect, Response, RichText, ScrollArea, Ui, UiBuilder, vec2};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{Edge, at_right, focus_ring, menu_item, panel_at, set, slider, tab};
use super::knob::Knob;
use super::screens;
use crate::modulation::lfo::{Shape, Sync};
use crate::modulation::{LFOS, ROUTES, Source, links};

const GAP: f32 = 12.0;
const ROW: f32 = 32.0;
/// Hauteur de la vue, entre l'en-tête et la barre du bas.
const HEIGHT: f32 = 598.0;
const MATRIX_HEIGHT: f32 = 348.0;
const PLAY_WIDTH: f32 = 340.0;
/// Place du champ de saisie, après le curseur d'une quantité.
const VALUE_WIDTH: f32 = 80.0;
/// Hauteur des écrans.
const SCREEN: f32 = 90.0;
const ENVS: [&str; 4] = ["Env 1, ampli", "Filtres", "Env 2", "Env 3"];

#[derive(Default)]
pub struct State {
    /// Lignes à montrer même sans source : dans les réglages, rien ne les distingue d'un emplacement libre.
    open: [bool; ROUTES],
    /// Enveloppe affichée, dans l'ordre de `ENVS`.
    pub env: usize,
    /// LFO affiché.
    pub lfo: usize,
    /// Point de l'enveloppe tenu par la souris.
    pub handle: usize,
    /// Dernière position du crayon, pendant un geste.
    pub pencil: Option<[f32; 2]>,
    /// Case du dessin choisie au clavier.
    pub cell: usize,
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
    panel_at(ui, rect, Edge::Accent, |ui| {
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
                // De -100 à 100 %, par pas de 1 %.
                let response = ui
                    .horizontal_centered(|ui| slider(ui, setter, &route.amount, Some(1.0 / 200.0)))
                    .inner;
                name(ui, &response, format!("Quantité, {link}"));
            });
            inside(ui, remove, |ui| {
                let response = ui.add_sized([ROW, ROW], Button::new(RichText::new("×").size(20.0)));
                focus_ring(ui, &response);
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
    focus_ring(ui, &response);
    name(ui, &response, format!("{label} : {}", text(param)));
    changed
}

/// Onglets d'un panneau.
fn tabs<'a>(ui: &mut Ui, selected: &mut usize, titles: impl Iterator<Item = &'a str>) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for (i, title) in titles.enumerate() {
        if tab(ui, *selected == i, title).clicked() {
            *selected = i;
        }
    }
}

fn envelopes(ui: &mut Ui, cx: &mut Cx) {
    let tab = &mut cx.state.modulation.env;
    ui.horizontal(|ui| tabs(ui, tab, ENVS.into_iter()));
    let env = screens::adsr(cx.params, *tab);

    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SCREEN));
    screens::envelope(ui, cx, rect);

    ui.columns(4, |columns| {
        let labels = ["Attaque", "Déclin", "Maintien", "Relâche"];
        for ((ui, label), param) in columns.iter_mut().zip(labels).zip(env) {
            ui.vertical_centered(|ui| Knob::new(label, param).show(ui, cx));
        }
    });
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
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), SCREEN));
    screens::lfo(ui, cx, rect);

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
            if tab(ui, on, "Relance par note").clicked() {
                set(setter, &lfo.retrigger, !on);
            }
        });
    });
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
            at_right(ui, |ui| {
                for (mono, title) in [(false, "Poly"), (true, "Mono")] {
                    let on = p.mono.value() == mono;
                    if tab(ui, on, title).clicked() && !on {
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
        Event, Key, Modifiers, PointerButton, Pos2, RawInput,
        accesskit::{NodeId, Role},
        pos2,
    };

    use super::super::State as Views;
    use super::super::screens::{DISPLAY, KEY_STEP, adsr, handles};
    use super::super::testing::Host;
    use super::*;
    use crate::browser::Browser;
    use crate::dsp::FILTERS;
    use crate::effects::COPIES;
    use crate::modulation::Dest;
    use crate::modulation::lfo::GRID;
    use crate::params::SynthParams;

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
    fn un_point_d_enveloppe_se_deplace_en_un_seul_geste() {
        let mut w = Window::open();
        let tab = w.rect("Env 2");
        w.click("Env 2");
        let env = |w: &Window| adsr(&w.p, 2).map(|param| param.unmodulated_normalized_value());
        let before = env(&w);
        let width = (SIZE.x - PLAY_WIDTH - 2.0 * GAP) / 2.0 - 24.0;
        let display = Rect::from_min_size(pos2(12.0, tab.bottom() + 8.0), vec2(width, SCREEN));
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
