//! Vue Effets : à gauche la chaîne affichée, ses sources et sa liste d'effets ; à droite les réglages de chaque effet.

use std::time::Duration;

use egui::{
    Align, Button, Color32, ComboBox, Label, Layout, Rect, Response, RichText, Role, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, accesskit::Live, pos2, vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::LABEL;
use super::controls::{Edge, at_right, control, menu_item, panel_at, set, subtitle};
use super::knob::Knob;
use super::modulation::menu;
use crate::dsp::SOURCES;
use crate::effects::{CHAINS, COPIES, Kind};
use crate::effects_edit::{self as edit, Copy};
use crate::effects_params::Division;
use crate::filter::FilterType;
use crate::modulation::Dest;
use crate::params::SynthParams;
use crate::theme;

const SOURCE_NAMES: [&str; SOURCES] = ["Osc 1", "Osc 2", "Osc 3", "Sub", "Bruit 1", "Bruit 2"];
/// Hauteur de la vue dans la fenêtre.
const HEIGHT: f32 = 598.0;
const MENU: f32 = 320.0;
const CARD: f32 = 110.0;
/// Hauteur des contrôles, et largeur des boutons carrés.
const SIZE: f32 = 32.0;
const NARROW: f32 = 28.0;
const GAP: f32 = 12.0;

/// Ce que la vue retient entre deux images.
#[derive(Default)]
pub struct State {
    /// Chaîne affichée. Absente, c'est la première qui s'affiche.
    chain: i32,
    selected: Option<Copy>,
    message: String,
    /// Carte à amener à l'écran.
    reveal: Option<Copy>,
    /// Bouton qui attend le focus du clavier, après une action au clavier : l'hôte peut le faire apparaître plus tard.
    focus: Option<Focus>,
}

#[derive(Clone, PartialEq)]
enum Focus {
    Chain(i32),
    Up(Copy),
    Down(Copy),
    Delete(Copy),
    Add,
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let area = ui.available_rect_before_wrap();
    let area = area.with_max_y(area.bottom().min(area.top() + HEIGHT));
    let (menu, stack) = area.split_left_right_at_x(area.left() + MENU);
    let used = edit::chains(cx.params);
    // Sans toucher à l'état : la chaîne ou l'effet voulu peut arriver après cette image.
    let chain = Some(cx.state.effets.chain)
        .filter(|c| used.contains(c))
        .unwrap_or(used[0]);
    let list = edit::in_chain(&cx.params.effects, chain);

    let inner = panel_at(ui, menu, Edge::Plain, |ui| ui.max_rect());
    group(ui, inner, "Chaîne d'effets", |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        chain_tabs(ui, cx, &used, chain);
        sources(ui, cx, &used, chain);
        // Sous la liste : le volume, un titre et les rangées de boutons.
        let lines = Kind::ALL.len().div_ceil(2) as f32;
        let below = 20.0 + 20.0 + lines * SIZE + (lines - 1.0) * 6.0 + 3.0 * 8.0;
        rows(ui, cx, &list, ui.available_height() - below);
        let volume = &cx.params.effects.chains[chain as usize - 1].volume;
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 150.0;
            control(ui, cx.setter, "Volume", volume);
        });
        add_buttons(ui, cx, chain);
    });
    let stack = stack.with_min_x(stack.left() + GAP);
    group(ui, stack, "Réglages des effets", |ui| cards(ui, cx, &list));
    // L'hôte peut appliquer un changement après l'image en cours.
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}

fn group(ui: &mut Ui, rect: Rect, name: &str, contents: impl FnOnce(&mut Ui)) {
    let builder = UiBuilder::new()
        .id_salt(name)
        .max_rect(rect)
        .layout(Layout::top_down(Align::Min))
        .accessibility_role(Role::Group)
        .accessibility_label(name);
    ui.scope_builder(builder, contents);
}

/// Numéros des chaînes, ajout et suppression.
fn chain_tabs(ui: &mut Ui, cx: &mut Cx, used: &[i32], chain: i32) {
    let (p, state) = (cx.params, &mut cx.state.effets);
    let line = vec2(ui.available_width(), SIZE);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.heading("Chaîne");
        // Les numéros se resserrent pour tenir tous sur la ligne, avec les deux boutons.
        let room = ui.available_width() - 2.0 * (SIZE + 4.0);
        let width = (room / used.len() as f32 - 4.0).min(SIZE);
        ui.spacing_mut().button_padding.x = 2.0;
        for &c in used {
            let tab = toggle(&c.to_string(), c == chain).min_size(vec2(width, SIZE));
            let sources = match sources_of(p, c) {
                names if names.is_empty() => "aucune source".into(),
                names => names,
            };
            let tab = named(ui.add(tab), format!("Chaîne {c}, {sources}"));
            focus_ring(ui, &tab, c == chain);
            take_focus(&mut state.focus, Focus::Chain(c), &tab);
            if tab.clicked() {
                state.chain = c;
                state.message.clear();
            }
        }
        at_right(ui, |ui| {
            let more = used.len() < CHAINS;
            let new = icon(ui, more, SIZE, Icon::Plus, "Nouvelle chaîne");
            if new.clicked()
                && let Some(c) = edit::add_chain(p, cx.setter)
            {
                state.chain = c;
                state.message.clear();
                state.focus = new.has_focus().then_some(Focus::Chain(c));
            }
            let delete = format!("Supprimer la chaîne {chain}");
            let delete = icon(ui, used.len() > 1, SIZE, Icon::Cross, &delete);
            if delete.clicked() {
                let moved = sources_of(p, chain);
                if let Some(next) = edit::remove_chain(p, cx.setter, chain) {
                    state.message = format!("Chaîne {chain} supprimée.");
                    if !moved.is_empty() {
                        state.message += &format!(" {moved} : chaîne {next}.");
                    }
                    state.chain = next;
                    state.focus = delete.has_focus().then_some(Focus::Chain(next));
                }
            }
        });
    });
}

/// Noms des sources d'une chaîne, séparés par des virgules.
fn sources_of(params: &SynthParams, chain: i32) -> String {
    let names = params.sources().into_iter().zip(SOURCE_NAMES);
    let names: Vec<_> = names
        .filter(|(source, _)| source.chain.value() == chain)
        .map(|(_, name)| name)
        .collect();
    names.join(", ")
}

/// Chaîne de chaque source, puis le message de la vue.
fn sources(ui: &mut Ui, cx: &mut Cx, used: &[i32], chain: i32) {
    let (p, state, t) = (cx.params, &mut cx.state.effets, theme::current());
    subtitle(ui, "Chaîne de chaque source");
    let sources = p.sources();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for row in 0..SOURCES / 2 {
            ui.columns(2, |columns| {
                for (i, ui) in columns.iter_mut().enumerate() {
                    let s = 2 * row + i;
                    let current = sources[s].chain.value();
                    ui.horizontal(|ui| {
                        let color = if current == chain { t.ink } else { t.mut_ };
                        let cell = Layout::left_to_right(Align::Center);
                        let label = ui
                            .allocate_ui_with_layout(vec2(44.0, SIZE), cell, |ui| {
                                ui.set_min_width(44.0);
                                ui.colored_label(color, SOURCE_NAMES[s])
                            })
                            .inner;
                        ui.spacing_mut().interact_size.y = SIZE;
                        ComboBox::from_id_salt(label.id)
                            .width(ui.available_width())
                            .selected_text(format!("Chaîne {current}"))
                            .show_ui(ui, |ui| {
                                for &c in used {
                                    if menu_item(ui, c == current, &format!("Chaîne {c}")) {
                                        set(cx.setter, sources[s].chain, c);
                                        state.message.clear();
                                    }
                                }
                            })
                            .response
                            .labelled_by(label.id);
                    });
                }
            });
        }
    });
    let text = if !state.message.is_empty() {
        &state.message
    } else if sources.iter().any(|s| s.chain.value() == chain) {
        "Le son passe de haut en bas."
    } else {
        "Aucune source ne passe dans cette chaîne."
    };
    let label = ui.weak(text);
    ui.ctx()
        .accesskit_node_builder(label.id, |node| node.set_live(Live::Polite));
}

/// Liste des effets, dans l'ordre du son. Le nom se glisse pour changer d'ordre.
fn rows(ui: &mut Ui, cx: &mut Cx, list: &[Copy], height: f32) {
    let (p, setter) = (cx.params, cx.setter);
    let state = &mut cx.state.effets;
    let selected = selected(state, list);
    let last = list.len().saturating_sub(1);
    let scroll = ScrollArea::vertical()
        .id_salt("liste")
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false);
    scroll.show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
        let mut rects = Vec::with_capacity(list.len());
        let mut dragged = None;
        for (i, &copy) in list.iter().enumerate() {
            let name = edit::name_in(list, copy);
            // Un identifiant par effet : le focus du clavier le suit quand il change de place.
            let size = vec2(ui.available_width(), SIZE);
            let row = effect_ui(ui, "ligne", copy, &name)
                .max_rect(Rect::from_min_size(ui.cursor().min, size))
                .layout(Layout::left_to_right(Align::Center));
            let row = ui.scope_builder(row, |ui| {
                power(ui, setter, p.effects.get(copy.0, copy.1).on, &name);
                let width = ui.available_width() - 3.0 * (NARROW + 4.0);
                let on = selected == Some(copy);
                let button = toggle(&name, on)
                    .right_text("")
                    .truncate()
                    .sense(Sense::click_and_drag())
                    .min_size(vec2(width, SIZE));
                let button = visible(ui.add(button)).accessible_name(&name);
                focus_ring(ui, &button, on);
                if button.clicked() || button.drag_started() {
                    state.selected = Some(copy);
                    state.reveal = Some(copy);
                }
                if button.dragged() || button.drag_stopped() {
                    dragged = Some((i, button));
                }

                let up = icon(ui, i > 0, NARROW, Icon::Up, &format!("Monter {name}"));
                let down = icon(
                    ui,
                    i < last,
                    NARROW,
                    Icon::Down,
                    &format!("Descendre {name}"),
                );
                take_focus(&mut state.focus, Focus::Up(copy), &up);
                take_focus(&mut state.focus, Focus::Down(copy), &down);
                if up.clicked() {
                    edit::move_to(&p.effects, setter, copy, i - 1);
                    state.selected = Some(copy);
                    // En haut de la liste, ce bouton se désactive : l'autre prend le focus.
                    state.focus = (i == 1 && up.has_focus()).then_some(Focus::Down(copy));
                }
                if down.clicked() {
                    edit::move_to(&p.effects, setter, copy, i + 1);
                    state.selected = Some(copy);
                    state.focus = (i + 1 == last && down.has_focus()).then_some(Focus::Up(copy));
                }

                let delete = format!("Supprimer {name}");
                let delete = icon(ui, true, NARROW, Icon::Cross, &delete);
                take_focus(&mut state.focus, Focus::Delete(copy), &delete);
                if delete.clicked() {
                    edit::remove(p, setter, copy);
                    state.message.clear();
                    let next = list.get(i + 1).or(list[..i].last()).copied();
                    if selected == Some(copy) {
                        state.selected = next;
                    }
                    let focus = next.map_or(Focus::Add, Focus::Delete);
                    state.focus = delete.has_focus().then_some(focus);
                }
            });
            rects.push(row.response.rect);
        }
        if let Some((from, button)) = dragged {
            let to = drop_rank(ui, &rects, from, &button);
            if to != from {
                edit::move_to(&p.effects, setter, list[from], to);
            }
        }
    });
}

/// Montre où l'effet glissé se posera. Rend sa nouvelle place au relâchement de la souris, sinon `from` : l'hôte ne
/// reçoit qu'un déplacement.
fn drop_rank(ui: &Ui, rects: &[Rect], from: usize, button: &Response) -> usize {
    let Some(pointer) = button.interact_pointer_pos() else {
        return from;
    };
    let below = rects.iter().position(|r| pointer.y < r.bottom());
    let to = below.unwrap_or(rects.len() - 1);
    if button.drag_stopped() {
        // Échap arrête aussi le glissement, sans relâcher : rien ne bouge.
        let released = ui.input(|i| i.pointer.any_released());
        return if released { to } else { from };
    }
    if to != from {
        let y = if to > from {
            rects[to].bottom() + 2.0
        } else {
            rects[to].top() - 2.0
        };
        let stroke = Stroke::new(3.0, theme::current().ink);
        ui.painter().hline(rects[to].x_range(), y, stroke);
    }
    from
}

fn add_buttons(ui: &mut Ui, cx: &mut Cx, chain: i32) {
    let (effects, state) = (&cx.params.effects, &mut cx.state.effets);
    subtitle(ui, "Ajouter à la fin");
    ui.spacing_mut().item_spacing.y = 6.0;
    for pair in Kind::ALL.chunks(2) {
        ui.columns(2, |columns| {
            for (ui, &kind) in columns.iter_mut().zip(pair) {
                let name = edit::name(kind);
                let button = Button::new(format!("+ {name}"))
                    .right_text("")
                    .min_size(vec2(ui.available_width(), SIZE));
                let free = edit::free(effects, kind).is_some();
                let button = named(ui.add_enabled(free, button), format!("Ajouter {name}"))
                    .on_disabled_hover_text(format!(
                        "{COPIES} effets de ce type au plus, toutes chaînes confondues."
                    ));
                take_focus(&mut state.focus, Focus::Add, &button);
                if button.clicked() {
                    let added = edit::add(effects, cx.setter, chain, kind);
                    state.selected = added;
                    state.reveal = added;
                    state.message.clear();
                }
            }
        });
    }
}

/// Une carte par effet : nom, courbe et réglages.
fn cards(ui: &mut Ui, cx: &mut Cx, list: &[Copy]) {
    if list.is_empty() {
        let rect = ui.max_rect();
        panel_at(ui, rect, Edge::Accent, |ui| {
            ui.centered_and_justified(|ui| {
                ui.weak(
                    "Aucun effet : le son sort tel quel. Ajoute un effet dans le menu de gauche.",
                )
            });
        });
        return;
    }
    ScrollArea::vertical()
        .id_salt("pile")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = GAP;
            for &copy in list {
                let size = vec2(ui.available_width(), CARD);
                let (_, rect) = ui.allocate_space(size);
                let name = edit::name_in(list, copy);
                let builder = effect_ui(ui, "carte", copy, &name).max_rect(rect);
                ui.scope_builder(builder, |ui| card(ui, cx, list, copy, &name));
            }
        });
}

fn card(ui: &mut Ui, cx: &mut Cx, list: &[Copy], copy: Copy, name: &str) {
    let t = theme::current();
    let rect = ui.max_rect();
    let state = &mut cx.state.effets;
    if ui.rect_contains_pointer(rect) && ui.input(|i| i.pointer.primary_pressed()) {
        state.selected = Some(copy);
    }
    if state.reveal == Some(copy) {
        state.reveal = None;
        ui.scroll_to_rect(rect, Some(Align::TOP));
    }
    let inner = panel_at(ui, rect, Edge::Accent, |ui| ui.max_rect());
    if selected(state, list) == Some(copy) {
        let stroke = Stroke::new(2.0, t.mut_);
        ui.painter()
            .rect_stroke(rect, 8.0, stroke, StrokeKind::Inside);
    }

    let effect = cx.params.effects.get(copy.0, copy.1);
    let (title, rest) = inner.split_left_right_at_x(inner.left() + 168.0);
    let (preview, knobs) = rest.split_left_right_at_x(rest.left() + 16.0 + 300.0);
    let title = UiBuilder::new()
        .max_rect(title)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(title, |ui| {
        power(ui, cx.setter, effect.on, name);
        ui.add(Label::new(RichText::new(name).heading()).truncate())
            .on_hover_text(format!(
                "Dans l'automation : {}",
                effect.on.name().trim_end_matches(" Actif")
            ));
    });

    ui.scope(|ui| {
        if !effect.on.value() {
            ui.multiply_opacity(0.5);
        }
        let lines = edit::curve(&cx.params.effects, copy);
        curve(ui, preview.with_min_x(preview.left() + 16.0), &lines, name);
        let knobs = knobs.with_min_x(knobs.left() + 16.0);
        let sync = (copy.0 == Kind::Delay).then(|| &cx.params.effects.delay[copy.1].sync);
        let kind = (copy.0 == Kind::Filter).then(|| &cx.params.effects.filter[copy.1].kind);
        // « Passe-bande » tient sur une ligne.
        let menu_width = if sync.is_some() || kind.is_some() {
            120.0
        } else {
            0.0
        };
        let width = (knobs.width() - menu_width) / effect.knobs.len() as f32;
        let cell = |left: f32, width: f32, label: &str| {
            let left = knobs.left() + left;
            let cell = Rect::from_min_size(pos2(left, knobs.center().y - 36.0), vec2(width, 72.0));
            UiBuilder::new()
                .id_salt(label)
                .max_rect(cell)
                .layout(Layout::top_down(Align::Center))
        };
        if let Some(sync) = sync {
            ui.scope_builder(cell(0.0, menu_width, "Synchro"), |ui| {
                small(ui, "Synchro");
                let divisions = (0..Division::variants().len()).map(Division::from_index);
                let label = format!("{name} Synchro");
                menu(ui, cx.setter, "synchro", label, sync, divisions);
            });
        }
        let synced = sync.is_some_and(|s| s.value() != Division::Free);
        if let Some(kind) = kind {
            ui.scope_builder(cell(0.0, menu_width, "Type"), |ui| {
                small(ui, "Type");
                // Sans « Désactivé » : l'interrupteur de la carte s'en charge.
                let kinds = [FilterType::Low, FilterType::Band, FilterType::High];
                let label = format!("{name} Type");
                menu(ui, cx.setter, "type", label, kind, kinds.into_iter());
            });
        }
        for (i, (label, param)) in effect.knobs.into_iter().enumerate() {
            ui.scope_builder(cell(menu_width + i as f32 * width, width, label), |ui| {
                if synced && label == "Durée" {
                    ui.multiply_opacity(0.6);
                }
                // Le nom de l'hôte porte le numéro de l'exemplaire, pas celui affiché.
                let mut knob = Knob::new(label, param).group(name);
                if kind.is_some() && label == "Coupure" {
                    knob = knob.dest(Dest::EffectFilter1Cutoff.nth(copy.1));
                }
                visible(knob.show(ui, cx)).accessible_name(format!("{name} {label}"))
            });
        }
    });
}

/// Étiquette d'un menu, comme celle d'un bouton rotatif.
fn small(ui: &mut Ui, text: &str) {
    ui.weak(RichText::new(text).size(LABEL));
}

fn curve(ui: &mut Ui, rect: Rect, lines: &[Vec<[f32; 2]>], name: &str) {
    let t = theme::current();
    let response = ui.allocate_rect(rect, Sense::hover());
    response.widget_info(|| {
        WidgetInfo::labeled(Role::Image, ui.is_enabled(), format!("Aperçu : {name}"))
    });
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 6.0, t.dsp);
    painter.hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.grid));
    for line in lines {
        let points = line.iter().map(|&[x, y]| rect.lerp_inside(vec2(x, y)));
        painter.line(points.collect(), Stroke::new(2.0, t.line));
    }
}

/// Zone d'un effet, avec un identifiant qui ne dépend pas de sa place.
fn effect_ui(ui: &Ui, part: &str, (kind, n): Copy, name: &str) -> UiBuilder {
    UiBuilder::new()
        .scope_id(ui.scope_id().with((part, kind.slot(n))))
        .accessibility_role(Role::Group)
        .accessibility_label(name)
}

/// Effet choisi, sinon le premier de la chaîne.
fn selected(state: &State, list: &[Copy]) -> Option<Copy> {
    let chosen = state.selected.filter(|c| list.contains(c));
    chosen.or(list.first().copied())
}

fn power(ui: &mut Ui, setter: &ParamSetter, on: &BoolParam, name: &str) {
    let button = toggle("", on.value());
    let color = if on.value() {
        theme::current().bg
    } else {
        theme::current().ink
    };
    let button = ui.add(button.min_size(vec2(SIZE, SIZE)));
    draw(ui, &button, Icon::Power, color);
    focus_ring(ui, &button, on.value());
    if named(visible(button), format!("Activer {name}")).clicked() {
        set(setter, on, !on.value());
    }
}

/// Bouton à deux états. Actif, il prend la couleur du texte : l'écart se voit sans distinguer les teintes.
fn toggle(text: &str, on: bool) -> Button<'static> {
    let t = theme::current();
    if on {
        Button::new(RichText::new(text).color(t.bg)).fill(t.ink)
    } else {
        Button::new(text.to_owned())
    }
    .selected(on)
}

/// Le contour de focus d'egui a la couleur d'un bouton actif : il lui en faut un autre, à l'intérieur.
fn focus_ring(ui: &Ui, button: &Response, on: bool) {
    if on && button.has_focus() {
        let stroke = Stroke::new(2.0, theme::current().bg);
        let rect = button.rect.shrink(2.0);
        ui.painter()
            .rect_stroke(rect, 4.0, stroke, StrokeKind::Inside);
    }
}

enum Icon {
    Power,
    Plus,
    Cross,
    Up,
    Down,
}

/// Bouton sans texte : le nom sert à la bulle d'aide et aux lecteurs d'écran.
fn icon(ui: &mut Ui, enabled: bool, width: f32, icon: Icon, name: &str) -> Response {
    let button = Button::new("").min_size(vec2(width, SIZE));
    let response = ui.add_enabled(enabled, button);
    let fade = if enabled { 1.0 } else { 0.4 };
    let color = theme::current().ink.gamma_multiply(fade);
    draw(ui, &response, icon, color);
    named(visible(response), name)
}

/// Les dessins ne dépendent d'aucune police.
fn draw(ui: &Ui, button: &Response, icon: Icon, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let at = |x: f32, y: f32| button.rect.center() + vec2(x, y);
    let lines: &[[(f32, f32); 2]] = match icon {
        Icon::Power => &[[(0.0, -7.0), (0.0, 0.0)]],
        Icon::Plus => &[[(-5.0, 0.0), (5.0, 0.0)], [(0.0, -5.0), (0.0, 5.0)]],
        Icon::Cross => &[[(-4.5, -4.5), (4.5, 4.5)], [(4.5, -4.5), (-4.5, 4.5)]],
        Icon::Up => &[[(-5.0, 2.5), (0.0, -2.5)], [(0.0, -2.5), (5.0, 2.5)]],
        Icon::Down => &[[(-5.0, -2.5), (0.0, 2.5)], [(0.0, 2.5), (5.0, -2.5)]],
    };
    for &[a, b] in lines {
        ui.painter()
            .line_segment([at(a.0, a.1), at(b.0, b.1)], stroke);
    }
    if let Icon::Power = icon {
        // Un cercle ouvert en haut.
        let arc = (0..=24).map(|i| {
            let angle = 0.7 + i as f32 / 24.0 * (std::f32::consts::TAU - 1.4);
            at(6.0 * angle.sin(), -6.0 * angle.cos())
        });
        ui.painter().line(arc.collect(), stroke);
    }
}

fn named(response: Response, name: impl Into<String>) -> Response {
    let name = name.into();
    response.accessible_name(&name).on_hover_text(name)
}

/// egui ne fait pas défiler une liste jusqu'au focus du clavier.
fn visible(response: Response) -> Response {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// Donne le focus au bouton attendu dès qu'il est actif.
fn take_focus(wanted: &mut Option<Focus>, this: Focus, response: &Response) {
    if response.enabled() && *wanted == Some(this) {
        response.request_focus();
        *wanted = None;
    }
}

#[cfg(test)]
mod tests {
    use egui::accesskit::{Action, ActionRequest, Node, NodeId, TreeId, TreeUpdate};
    use egui::{Context, Event, Key, Modifiers, PointerButton, RawInput};

    use super::*;
    use crate::browser::Browser;
    use crate::modulation::{Source, links};
    use crate::ui::{self, testing::Host};

    /// Fenêtre d'essai, à la taille de la vue dans la maquette.
    struct Window {
        ctx: Context,
        params: SynthParams,
        state: ui::State,
        tree: TreeUpdate,
    }

    const SCREEN: egui::Vec2 = vec2(1248.0, 598.0);

    impl Window {
        fn new() -> Self {
            let ctx = Context::default();
            ctx.enable_accesskit();
            let mut window = Self {
                ctx,
                params: SynthParams::default(),
                state: ui::State::new(Browser::new(None)),
                tree: TreeUpdate {
                    nodes: Vec::new(),
                    tree: None,
                    tree_id: TreeId::ROOT,
                    focus: NodeId(0),
                },
            };
            window.frame(vec![]);
            window.frame(vec![]);
            window
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), SCREEN)),
                events,
                ..Default::default()
            };
            let host = Host::default();
            let setter = ParamSetter::new(&host);
            let (params, state) = (&self.params, &mut self.state);
            let mut output = self.ctx.run_ui(input, |ui| {
                let mut cx = Cx {
                    params,
                    setter: &setter,
                    state,
                };
                show(ui, &mut cx);
            });
            output.textures_delta.clear();
            self.tree = output.platform_output.accesskit_update.unwrap();
        }

        fn find(&self, name: &str) -> &(NodeId, Node) {
            let mut nodes = self.tree.nodes.iter();
            nodes
                .find(|(_, n)| n.role() != Role::Group && n.label() == Some(name))
                .unwrap_or_else(|| panic!("{name} introuvable"))
        }

        fn center(&self, name: &str) -> egui::Pos2 {
            let b = self.find(name).1.bounds().unwrap();
            pos2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0)
        }

        fn button(&mut self, pos: egui::Pos2, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        fn click(&mut self, name: &str) {
            let pos = self.center(name);
            self.button(pos, true);
            self.button(pos, false);
            self.frame(vec![]);
            self.frame(vec![]);
        }

        /// Comme un clic, mais au clavier.
        fn press(&mut self, name: &str) {
            let request = ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node: self.find(name).0,
                data: None,
            };
            self.frame(vec![Event::AccessKitActionRequest(request)]);
            self.key(Key::Enter);
        }

        fn key(&mut self, key: Key) {
            for pressed in [true, false] {
                self.frame(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
            self.frame(vec![]);
        }

        fn focus(&self) -> &str {
            let mut nodes = self.tree.nodes.iter();
            let node = nodes.find(|(id, _)| *id == self.tree.focus);
            node.and_then(|(_, n)| n.label()).unwrap_or_default()
        }

        fn names(&self) -> Vec<String> {
            let list = edit::in_chain(&self.params.effects, self.state.effets.chain.max(1));
            list.iter().map(|&c| edit::name_in(&list, c)).collect()
        }

        fn says(&self, text: &str) -> bool {
            let mut nodes = self.tree.nodes.iter();
            nodes.any(|(_, n)| n.value() == Some(text) || n.label() == Some(text))
        }
    }

    #[test]
    fn ajouter_deplacer_et_supprimer_au_clavier() {
        let mut w = Window::new();
        assert!(
            w.says("Aucun effet : le son sort tel quel. Ajoute un effet dans le menu de gauche.")
        );
        for name in ["Ajouter Distorsion", "Ajouter Delay", "Ajouter Distorsion"] {
            w.click(name);
        }
        assert_eq!(w.names(), ["Distorsion 1", "Delay", "Distorsion 2"]);
        assert_eq!(w.state.effets.selected, Some((Kind::Distortion, 1)));

        // Le focus suit l'effet, puis passe à l'autre bouton en haut de la liste.
        w.press("Monter Distorsion 2");
        assert_eq!(w.names(), ["Distorsion 1", "Distorsion 2", "Delay"]);
        w.press("Monter Delay");
        assert_eq!(w.focus(), "Monter Delay");
        w.key(Key::Enter);
        assert_eq!(w.names(), ["Delay", "Distorsion 1", "Distorsion 2"]);
        assert_eq!(w.focus(), "Descendre Delay");

        w.press("Supprimer Distorsion 1");
        assert_eq!(w.focus(), "Supprimer Distorsion");
        w.key(Key::Enter);
        assert_eq!(w.focus(), "Supprimer Delay");
        w.key(Key::Enter);
        assert!(w.names().is_empty());
        assert_eq!(w.focus(), "Ajouter Distorsion");
    }

    #[test]
    fn glisser_un_nom_change_l_ordre_au_relachement() {
        let mut w = Window::new();
        for name in ["Ajouter Chorus", "Ajouter Delay", "Ajouter Compresseur"] {
            w.click(name);
        }
        let (from, to) = (w.center("Chorus"), w.center("Compresseur"));
        w.button(from, true);
        w.frame(vec![Event::PointerMoved(from + vec2(0.0, 20.0))]);
        w.frame(vec![Event::PointerMoved(to)]);
        assert_eq!(w.names(), ["Chorus", "Delay", "Compresseur"]);
        w.button(to, false);
        assert_eq!(w.names(), ["Delay", "Compresseur", "Chorus"]);

        // Échap annule.
        let (from, to) = (w.center("Chorus"), w.center("Delay"));
        w.button(from, true);
        w.frame(vec![Event::PointerMoved(from - vec2(0.0, 20.0))]);
        w.frame(vec![Event::PointerMoved(to)]);
        w.key(Key::Escape);
        w.button(to, false);
        assert_eq!(w.names(), ["Delay", "Compresseur", "Chorus"]);
    }

    #[test]
    fn les_chaines_s_ajoutent_et_se_suppriment() {
        let mut w = Window::new();
        assert!(w.find("Supprimer la chaîne 1").1.is_disabled());
        w.press("Nouvelle chaîne");
        assert!(w.says("Aucune source ne passe dans cette chaîne."));
        assert_eq!(w.focus(), "Chaîne 2, aucune source");
        w.click("Ajouter Chorus");
        assert_eq!(edit::in_chain(&w.params.effects, 2).len(), 1);
        let host = Host::default();
        let setter = ParamSetter::new(&host);
        set(&setter, w.params.sources()[3].chain, 2);
        w.frame(vec![]);
        assert!(w.says("Le son passe de haut en bas."));
        w.press("Supprimer la chaîne 2");
        assert!(w.says("Chaîne 2 supprimée. Sub : chaîne 1."));
        assert_eq!(
            w.focus(),
            "Chaîne 1, Osc 1, Osc 2, Osc 3, Sub, Bruit 1, Bruit 2"
        );
        for _ in 1..CHAINS {
            w.click("Nouvelle chaîne");
        }
        assert!(w.find("Nouvelle chaîne").1.is_disabled());
    }

    #[test]
    fn la_barre_du_bas_montre_le_numero_de_la_carte() {
        let mut w = Window::new();
        // La première distorsion prise est dans la chaîne 1 : l'hôte appelle les suivantes 2 et 3.
        w.click("Ajouter Distorsion");
        w.click("Nouvelle chaîne");
        w.click("Ajouter Distorsion");
        w.click("Ajouter Distorsion");
        w.press("Distorsion 1 Gain");
        assert_eq!(w.state.look.as_ref().unwrap().name, "Distorsion 1 · Gain");
    }

    #[test]
    fn le_clavier_suit_l_ordre_de_l_ecran() {
        let mut w = Window::new();
        w.press("Nouvelle chaîne");
        w.key(Key::Tab);
        assert_eq!(w.focus(), "Nouvelle chaîne");
        w.key(Key::Tab);
        assert_eq!(w.focus(), "Supprimer la chaîne 2");
    }

    #[test]
    fn couper_un_effet_et_atteindre_la_limite() {
        let mut w = Window::new();
        for _ in 0..COPIES {
            w.click("Ajouter Delay");
        }
        assert!(w.find("Ajouter Delay").1.is_disabled());
        assert!(!w.find("Ajouter Chorus").1.is_disabled());
        w.click("Activer Delay 1");
        assert!(!w.params.effects.delay[0].on.value());
    }

    #[test]
    fn synchroniser_un_delay_puis_le_remplacer() {
        let mut w = Window::new();
        w.click("Ajouter Delay");
        w.click("Delay Synchro : Libre");
        w.click("1/8 pointé");
        let sync = |w: &Window| w.params.effects.delay[0].sync.value();
        assert_eq!(sync(&w), Division::EighthDotted);
        w.find("Delay Synchro : 1/8 pointé");
        // Un delay ajouté repart de ses réglages par défaut.
        w.click("Supprimer Delay");
        w.click("Ajouter Delay");
        assert_eq!(sync(&w), Division::Free);
    }

    #[test]
    fn un_filtre_retire_perd_son_type_et_ses_liaisons() {
        let mut w = Window::new();
        w.click("Ajouter Filtre");
        w.click("Filtre Type : Passe-bas");
        w.click("Passe-haut");
        let kind = |w: &Window| w.params.effects.filter[0].kind.value();
        assert_eq!(kind(&w), FilterType::High);
        let host = Host::default();
        let setter = ParamSetter::new(&host);
        let onto = |w: &Window, dest| links::onto(&w.params.modulation.routes, dest).count();
        for dest in [Dest::EffectFilter1Cutoff, Dest::EffectFilter2Cutoff] {
            let routes = &w.params.modulation.routes;
            links::connect(routes, &setter, Source::Env2, dest, 0.5);
        }
        w.click("Supprimer Filtre");
        assert_eq!(onto(&w, Dest::EffectFilter1Cutoff), 0);
        assert_eq!(onto(&w, Dest::EffectFilter2Cutoff), 1);
        w.click("Ajouter Filtre");
        assert_eq!(kind(&w), FilterType::Low);
    }

    #[test]
    fn tout_tient_dans_la_vue() {
        let mut w = Window::new();
        for _ in 1..CHAINS {
            w.click("Nouvelle chaîne");
        }
        for kind in Kind::ALL {
            w.click(&format!("Ajouter {}", edit::name(kind)));
        }
        let [a, b] = ["Distorsion", "Chorus"].map(|n| w.center(&format!("Monter {n}")).y);
        assert_eq!(b - a, SIZE + 6.0);
        let hidden = |name: &str| {
            ["Monter", "Descendre", "Supprimer", "Activer"]
                .iter()
                .any(|p| name.starts_with(p))
        };
        for (_, node) in &w.tree.nodes {
            let name = node.label().unwrap_or_default();
            // Les listes défilent : leurs lignes peuvent dépasser.
            if node.role() != Role::Button || hidden(name) || w.names().iter().any(|n| n == name) {
                continue;
            }
            let b = node.bounds().unwrap();
            assert!(
                b.x0 >= 0.0 && b.x1 <= f64::from(MENU - GAP) + 0.5,
                "{name} {b:?}"
            );
            assert!(
                b.y0 >= 0.0 && b.y1 <= f64::from(SCREEN.y - GAP) + 0.5,
                "{name} {b:?}"
            );
        }
    }
}
