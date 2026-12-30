//! Vue Modulation : matrice, enveloppes, LFO et mode de jeu.

use egui::{
    Align2, Button, Color32, ComboBox, Direction, FontId, Layout, Rect, Response, RichText,
    ScrollArea, Stroke, Ui, UiBuilder, vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{
    Edge, LABEL, at_right, cell, focus_ring, heading, menu_item, panel_at, screen, segments, set,
    slider, tab,
};
use super::knob::{DIAL, Knob};
use super::screens;
use crate::modulation::lfo::{Shape, Sync};
use crate::modulation::{LFOS, ROUTES, Source, links};
use crate::theme;

const ROW: f32 = 32.0;
/// Hauteur d'une ligne de la matrice : les 16 tiennent sans défiler.
const LINE: f32 = 28.0;
/// Place du champ de saisie, après le curseur d'une quantité.
const VALUE_WIDTH: f32 = 64.0;
/// Début et largeur des colonnes de la matrice.
const COLUMNS: [(&str, f32, f32); 4] = [
    ("Source", 7.0, 116.0),
    ("Destination", 145.0, 166.0),
    ("Quantité", 335.0, 270.0),
    ("Retirer", 615.0, 50.0),
];
const ENVS: [&str; 4] = ["Env 1, ampli", "Filtres", "Env 2", "Env 3"];
const LFO_NAMES: [&str; LFOS] = ["LFO 1", "LFO 2", "LFO 3", "LFO 4"];

const EMPTY: &str = "Aucune liaison. Ajoute une ligne, ou fais glisser une source d’en bas sur un bouton de la vue Voix.";

#[derive(Default)]
pub struct State {
    /// Lignes à montrer même sans source : dans les réglages, rien ne les distingue d'un emplacement libre.
    open: [bool; ROUTES],
    /// Enveloppe et LFO affichés, dans l'ordre des onglets.
    pub env: usize,
    /// Point de l'enveloppe tenu par la souris.
    pub handle: usize,
    pub lfo: usize,
    /// Dernière position du crayon, pendant un geste.
    pub pencil: Option<[f32; 2]>,
    /// Case du dessin choisie au clavier.
    pub cell: usize,
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let area = ui.max_rect();
    let place = |x: f32, y: f32, width: f32, height: f32| {
        Rect::from_min_size(area.min + vec2(x, y), vec2(width, height))
    };
    panel_at(ui, place(0.0, 0.0, 700.0, 590.0), Edge::Accent, |ui| {
        matrix(ui, cx);
    });

    let display = place(708.0, 0.0, 576.0, 176.0);
    let env = &mut cx.state.modulation.env;
    titled(ui, display, "Enveloppe", 84.0, &ENVS, env);
    screens::envelope(ui, cx, curve_in(display));
    let knobs = place(708.0, 180.0, 576.0, 104.0);
    panel_at(ui, knobs, Edge::Accent, |ui| envelope_knobs(ui, cx, knobs));

    let display = place(708.0, 292.0, 576.0, 176.0);
    let lfo = &mut cx.state.modulation.lfo;
    titled(ui, display, "LFO", 64.0, &LFO_NAMES, lfo);
    screens::lfo(ui, cx, curve_in(display));
    let settings = place(708.0, 472.0, 576.0, 118.0);
    panel_at(ui, settings, Edge::Accent, |ui| {
        lfo_settings(ui, cx, settings);
        play(ui, cx, settings);
    });
}

/// Écran avec son titre et ses onglets, larges de `width`.
fn titled(ui: &mut Ui, rect: Rect, title: &str, width: f32, tabs: &[&str], selected: &mut usize) {
    screen(ui, rect);
    let line = rect.shrink2(vec2(8.0, 4.0));
    inside(ui, line.with_min_x(rect.left() + 12.0), |ui| {
        heading(ui, title, 23.0);
    });
    // Les onglets se touchent : un point commun à deux voisins.
    let count = tabs.len() as f32;
    let left = line.right() - count * width + count - 1.0;
    inside(ui, line.with_min_x(left), |ui| {
        if let Some(i) = segments(ui, width, tabs, tabs, *selected) {
            *selected = i;
        }
    });
}

/// Place de la courbe, sous le titre de l'écran.
fn curve_in(screen: Rect) -> Rect {
    Rect::from_min_size(screen.min + vec2(8.0, 38.0), vec2(560.0, 136.0))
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
        heading(ui, "Liaisons", 24.0);
        ui.weak(RichText::new(format!("{count} sur {ROUTES}")).size(15.0));
        at_right(ui, |ui| {
            let add = Button::new("+  Ajouter une liaison").min_size(vec2(150.0, ROW));
            let response = ui.add_enabled(count < ROUTES, add);
            focus_ring(ui, &response);
            name(ui, &response, "Ajouter une liaison".into());
            if response.clicked()
                && let Some(i) = (0..ROUTES).find(|&i| !shown(open, i))
            {
                links::remove(routes, setter, i);
                open[i] = true;
            }
        });
    });

    ui.spacing_mut().item_spacing.y = 4.0;
    let columns = |row: Rect| {
        COLUMNS.map(|(_, x, width)| {
            let min = row.min + vec2(x, 0.0);
            Rect::from_min_size(min, vec2(width, row.height()))
        })
    };
    let (_, header) = ui.allocate_space(vec2(ui.available_width(), 18.0));
    for (cell, (title, ..)) in columns(header).into_iter().zip(COLUMNS) {
        inside(ui, cell, |ui| {
            ui.weak(RichText::new(title).size(LABEL));
        });
    }
    if count == 0 {
        ui.add_space(8.0);
        ui.weak(RichText::new(EMPTY).size(15.0));
    }

    let present = p.filters.each_ref().map(|f| f.present.value());
    let effects = p.effects.filter.each_ref().map(|f| f.position.value() > 0);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for i in (0..ROUTES).filter(|&i| shown(open, i)).collect::<Vec<_>>() {
            let route = &routes[i];
            let (_, row) = ui.allocate_space(vec2(ui.available_width(), LINE));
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
                // Rail et poignée se voient sur le panneau dans tous les thèmes ; la valeur reste nue, comme les autres.
                let theme = theme::current();
                let quiet = &mut ui.visuals_mut().widgets.inactive;
                quiet.bg_fill = theme.trk;
                quiet.fg_stroke = Stroke::new(2.0, theme.ink);
                quiet.weak_bg_fill = Color32::TRANSPARENT;
                quiet.bg_stroke = Stroke::NONE;
                // De -100 à 100 %, par pas de 1 %.
                let response = ui
                    .horizontal_centered(|ui| slider(ui, setter, &route.amount, Some(1.0 / 200.0)))
                    .inner;
                name(ui, &response, format!("Quantité, {link}"));
            });
            inside(ui, remove, |ui| {
                ui.spacing_mut().button_padding.y = 0.0;
                let response =
                    ui.add_sized([ROW, LINE], Button::new(RichText::new("×").size(22.0)));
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
    ui.spacing_mut().interact_size.y = ui.available_height().clamp(LINE, ROW);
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

fn envelope_knobs(ui: &mut Ui, cx: &mut Cx, panel: Rect) {
    const WIDTH: f32 = 120.0;
    let env = screens::adsr(cx.params, cx.state.modulation.env);
    let labels = ["Attaque", "Déclin", "Maintien", "Relâche"];
    let gap = (panel.width() - 4.0 * WIDTH) / 5.0;
    for (i, (label, param)) in labels.into_iter().zip(env).enumerate() {
        let min = panel.min + vec2(gap + i as f32 * (WIDTH + gap), 9.0);
        inside(ui, Rect::from_min_size(min, vec2(WIDTH, 90.0)), |ui| {
            Knob::new(label, param).dial(DIAL).width(WIDTH).show(ui, cx);
        });
    }
}

/// Réglages du LFO affiché.
fn lfo_settings(ui: &mut Ui, cx: &mut Cx, panel: Rect) {
    let (p, setter) = (cx.params, cx.setter);
    let i = cx.state.modulation.lfo;
    let (lfo, title) = (&p.modulation.lfos[i], LFO_NAMES[i]);
    let place = |x: f32, y: f32, width: f32, height: f32| {
        Rect::from_min_size(panel.min + vec2(x, y), vec2(width, height))
    };
    inside(ui, place(12.0, 15.0, 72.0, 90.0), |ui| {
        if lfo.sync.value() != Sync::Free {
            // Assez clair pour garder un contraste de 4,5:1.
            ui.multiply_opacity(0.65);
        }
        let speed = Knob::new("Vitesse", &lfo.hz).dial(DIAL).width(72.0);
        speed.show(ui, cx);
    });
    for (y, label) in [(16.0, "Forme"), (56.0, "Synchro")] {
        let at = place(90.0, y, 0.0, ROW).left_center();
        let font = FontId::proportional(LABEL);
        let color = theme::current().mut_;
        ui.painter()
            .text(at, Align2::LEFT_CENTER, label, font, color);
    }
    inside(ui, place(144.0, 16.0, 126.0, ROW), |ui| {
        let shapes = (0..Shape::variants().len()).map(Shape::from_index);
        let label = format!("Forme du {title}");
        menu(ui, setter, ("shape", i), label, &lfo.shape, shapes);
    });
    inside(ui, place(144.0, 56.0, 126.0, ROW), |ui| {
        let syncs = (0..Sync::variants().len()).map(Sync::from_index);
        let label = format!("Synchro du {title}");
        menu(ui, setter, ("sync", i), label, &lfo.sync, syncs);
    });
    inside(ui, place(276.0, 16.0, 104.0, 90.0), |ui| {
        cell(ui, 104.0, "Relance par note", |ui| {
            let on = lfo.retrigger.value();
            let button = |ui: &mut Ui| tab(ui, on, if on { "Oui" } else { "Non" });
            let layout = Layout::centered_and_justified(Direction::TopDown);
            let size = vec2(72.0, ROW);
            let response = ui.allocate_ui_with_layout(size, layout, button).inner;
            name(ui, &response, format!("Relance par note du {title}"));
            if response.clicked() {
                set(setter, &lfo.retrigger, !on);
            }
        });
    });
}

/// Glissando et mode de jeu, après un trait.
fn play(ui: &mut Ui, cx: &mut Cx, panel: Rect) {
    let (p, setter) = (cx.params, cx.setter);
    let line = Stroke::new(2.0, theme::current().edge);
    let height = panel.top() + 12.0..=panel.bottom() - 14.0;
    ui.painter().vline(panel.left() + 391.0, height, line);
    let place =
        |x: f32, y: f32, width: f32| Rect::from_min_size(panel.min + vec2(x, y), vec2(width, 90.0));
    inside(ui, place(402.0, 15.0, 72.0), |ui| {
        let glide = Knob::new("Glissando", &p.glide).dial(DIAL).width(72.0);
        glide.show(ui, cx);
    });
    inside(ui, place(480.0, 16.0, 80.0), |ui| {
        cell(ui, 80.0, "Mode de jeu", |ui| {
            let names = ["Mode de jeu, poly", "Mode de jeu, mono"];
            let chosen = usize::from(p.mono.value());
            if let Some(i) = segments(ui, 40.0, &["Poly", "Mono"], &names, chosen) {
                set(setter, &p.mono, i == 1);
            }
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
    const SIZE: egui::Vec2 = vec2(1284.0, 590.0);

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
        // Toutes les lignes sont visibles sans défiler.
        let removes = w
            .nodes
            .iter()
            .filter(|node| node.0.starts_with("Retirer Macro 1"));
        let bottoms: Vec<f32> = removes.map(|node| node.2.bottom()).collect();
        assert_eq!(bottoms.len(), ROUTES);
        assert!(bottoms.iter().all(|&b| b <= SIZE.y - 10.0), "{bottoms:?}");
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
        w.click("Env 2");
        let env = |w: &Window| adsr(&w.p, 2).map(|param| param.unmodulated_normalized_value());
        let before = env(&w);
        let display = curve_in(Rect::from_min_size(pos2(708.0, 0.0), vec2(576.0, 176.0)));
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
        w.click("Mode de jeu, mono");
        assert!(w.p.mono.value());
        w.click("Mode de jeu, poly");
        assert!(!w.p.mono.value());
        assert!(w.p.modulation.lfos[0].retrigger.value());
        w.click("Relance par note");
        assert!(!w.p.modulation.lfos[0].retrigger.value());
    }
}
