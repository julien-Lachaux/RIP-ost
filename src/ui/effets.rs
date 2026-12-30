//! Vue Effets : à gauche la chaîne de chaque source ; en haut la chaîne affichée, de gauche à droite dans l'ordre du son ;
//! dessous l'effet choisi, et les effets à ajouter.

use std::time::Duration;

use egui::accesskit::Live;
use egui::{
    Align, Button, Color32, ComboBox, CursorIcon, FontFamily, FontId, Label, Layout, Painter, Rect,
    Response, RichText, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{
    CELL, Card, Edge, LABEL, STRONG, at_right, cell, focus_ring, heading, menu_item, panel_at,
    power, screen, set, slider, tab,
};
use super::knob::Knob;
use crate::dsp::SOURCES;
use crate::effects::{CHAINS, COPIES, Kind};
use crate::effects_edit::{self as edit, Copy};
use crate::effects_params::Division;
use crate::filter::FilterType;
use crate::modulation::Dest;
use crate::params::SynthParams;
use crate::theme;

const SOURCE_NAMES: [&str; SOURCES] = ["Osc 1", "Osc 2", "Osc 3", "Sub", "Bruit 1", "Bruit 2"];
/// Places dans la vue : la chaîne, l'effet choisi, puis les effets à ajouter.
const CHAIN: [Vec2; 2] = [vec2(184.0, 0.0), vec2(1100.0, 204.0)];
const EFFECT: [Vec2; 2] = [vec2(184.0, 212.0), vec2(908.0, 378.0)];
const ADD: [Vec2; 2] = [vec2(1100.0, 212.0), vec2(184.0, 378.0)];
/// Carte d'un effet dans la chaîne, puis la hauteur de ses boutons.
const CARD: Vec2 = vec2(146.0, 86.0);
const SMALL: f32 = 28.0;
/// Hauteur des autres contrôles, et largeur des boutons carrés.
const SIZE: f32 = 32.0;
/// Case d'un réglage de l'effet choisi, haute d'un bouton rotatif de 72.
const SLOT: Vec2 = vec2(140.0, 114.0);
/// Opacité d'un réglage sans effet pour l'instant : l'étiquette garde un contraste de 4,5:1.
const IDLE: f32 = 0.7;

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
    Left(Copy),
    Right(Copy),
    Delete(Copy),
    Add,
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let view = ui.max_rect();
    let place = |[min, size]: [Vec2; 2]| Rect::from_min_size(view.min + min, size);
    let used = edit::chains(cx.params);
    // Sans toucher à l'état : la chaîne ou l'effet voulu peut arriver après cette image.
    let chain = Some(cx.state.effets.chain)
        .filter(|c| used.contains(c))
        .unwrap_or(used[0]);
    let list = edit::in_chain(&cx.params.effects, chain);

    group(ui, view, "Chaîne de chaque source", |ui| {
        sources(ui, cx, &used)
    });
    group(ui, place(CHAIN), "Chaîne affichée", |ui| {
        let rect = ui.max_rect();
        screen(ui, rect);
        header(ui, cx, &used, chain);
        let cards = Rect::from_min_size(rect.min + vec2(10.0, 48.0), vec2(1080.0, 152.0));
        group(ui, cards, "Effets, dans l'ordre du son", |ui| {
            row(ui, cx, &list)
        });
    });
    group(ui, place(EFFECT), "Effet choisi", |ui| {
        panel_at(ui, ui.max_rect(), Edge::Accent, |ui| effect(ui, cx, &list));
    });
    group(ui, place(ADD), "Ajouter un effet", |ui| {
        panel_at(ui, ui.max_rect(), Edge::Plain, |ui| {
            add_buttons(ui, cx, chain)
        });
    });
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

/// Une carte par source, avec le menu de sa chaîne.
fn sources(ui: &mut Ui, cx: &mut Cx, used: &[i32]) {
    let view = ui.max_rect();
    let chains: Vec<_> = used.iter().map(|c| format!("Chaîne {c}")).collect();
    for (i, source) in cx.params.sources().into_iter().enumerate() {
        let name = SOURCE_NAMES[i];
        let card = Card {
            name,
            on: source.on.value(),
            selected: None,
            detail: "",
        };
        card.show(ui, Card::place(view, i), |ui| {
            let rect = ui.max_rect();
            let rect = rect.with_min_y(rect.bottom() - 38.0);
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                let current = used.iter().position(|c| *c == source.chain.value());
                let label = format!("{name}, chaîne d'effets");
                if let Some(chosen) = menu(ui, &label, current.unwrap_or(0), &chains) {
                    set(cx.setter, source.chain, used[chosen]);
                    cx.state.effets.message.clear();
                }
            });
        });
    }
}

/// Menu déroulant sur toute la largeur. Rend le choix qui vient d'être fait.
fn menu<T: AsRef<str>>(ui: &mut Ui, name: &str, current: usize, texts: &[T]) -> Option<usize> {
    let mut chosen = None;
    let text = texts[current].as_ref();
    ui.spacing_mut().interact_size.y = SIZE;
    let response = ComboBox::from_id_salt(name)
        .width(ui.available_width())
        .truncate()
        .height(320.0)
        .selected_text(text)
        .show_ui(ui, |ui| {
            for (i, text) in texts.iter().enumerate() {
                if menu_item(ui, i == current, text.as_ref()) {
                    chosen = Some(i);
                }
            }
        })
        .response;
    focus_ring(ui, &response);
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), name);
        info.current_text_value = Some(text.into());
        info
    });
    chosen
}

/// Nom de la chaîne, ce qu'elle reçoit, son volume, puis le choix, l'ajout et la suppression des chaînes.
fn header(ui: &mut Ui, cx: &mut Cx, used: &[i32], chain: i32) {
    let line = Rect::from_min_size(ui.max_rect().min + vec2(14.0, 10.0), vec2(1074.0, 34.0));
    let builder = |rect| {
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center))
    };
    // La partie droite d'abord : le texte de gauche prend la place qui reste.
    let right = ui
        .scope_builder(builder(line), |ui| {
            at_right(ui, |ui| chain_controls(ui, cx, used, chain))
        })
        .inner;
    let left = line.with_max_x(right.left() - 10.0);
    ui.scope_builder(builder(left), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        heading(ui, &format!("Chaîne {chain}"), 32.0);
        let text = match (&*cx.state.effets.message, sources_of(cx.params, chain)) {
            ("", names) if names.is_empty() => "Aucune source ne passe dans cette chaîne.".into(),
            ("", names) => format!("Reçoit {names}"),
            (message, _) => message.into(),
        };
        let label = ui.add(Label::new(strong(text)).truncate());
        ui.ctx()
            .accesskit_node_builder(label.id, |node| node.set_live(Live::Polite));
    });
}

fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .font(FontId::new(15.0, FontFamily::Name(STRONG.into())))
        .strong()
}

fn chain_controls(ui: &mut Ui, cx: &mut Cx, used: &[i32], chain: i32) {
    let (p, state) = (cx.params, &mut cx.state.effets);
    ui.spacing_mut().item_spacing.x = 8.0;
    ui.spacing_mut().slider_width = 120.0;
    let label = ui.weak("Volume");
    let volume = &p.effects.chains[chain as usize - 1].volume;
    slider(ui, cx.setter, volume, None).labelled_by(label.id);
    ui.add_space(8.0);
    // Le contour de focus ne touche pas l'onglet voisin, choisi et parfois clair.
    ui.spacing_mut().item_spacing.x = 6.0;
    for &c in used {
        let square = Layout::centered_and_justified(egui::Direction::LeftToRight);
        let tab = ui.allocate_ui_with_layout(vec2(SIZE, SIZE), square, |ui| {
            ui.spacing_mut().button_padding.x = 2.0;
            tab(ui, c == chain, &c.to_string())
        });
        let sources = match sources_of(p, c) {
            names if names.is_empty() => "aucune source".into(),
            names => names,
        };
        let tab = named(tab.inner, format!("Chaîne {c}, {sources}"));
        take_focus(&mut state.focus, Focus::Chain(c), &tab);
        if tab.clicked() {
            state.chain = c;
            state.message.clear();
        }
    }
    ui.add_space(4.0);
    let square = vec2(SIZE, SIZE);
    let more = used.len() < CHAINS;
    let new = icon(ui, more, square, Icon::Plus, "Nouvelle chaîne");
    if new.clicked()
        && let Some(c) = edit::add_chain(p, cx.setter)
    {
        state.chain = c;
        state.message.clear();
        state.focus = new.has_focus().then_some(Focus::Chain(c));
    }
    let delete = format!("Supprimer la chaîne {chain}");
    let delete = icon(ui, used.len() > 1, square, Icon::Cross, &delete);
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

/// Cartes des effets. Une carte se glisse pour changer d'ordre.
fn row(ui: &mut Ui, cx: &mut Cx, list: &[Copy]) {
    if list.is_empty() {
        let text = RichText::new("Aucun effet : le son sort tel quel.").size(16.0);
        ui.add_space(42.0);
        ui.label(text);
        return;
    }
    let (p, setter) = (cx.params, cx.setter);
    let selected = selected(&cx.state.effets, list);
    let last = list.len() - 1;
    // La molette fait défiler la rangée.
    ui.style_mut().always_scroll_the_only_direction = true;
    let scroll = ScrollArea::horizontal()
        .id_salt("chaîne")
        .auto_shrink(false);
    scroll.show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut rects = Vec::with_capacity(list.len());
        let mut dragged = None;
        ui.horizontal(|ui| {
            // Place du contour de focus.
            ui.add_space(4.0);
            for (i, &copy) in list.iter().enumerate() {
                let name = edit::name_in(list, copy);
                let (_, rect) = ui.allocate_space(vec2(CARD.x, 4.0 + CARD.y + 4.0 + SMALL + 4.0));
                let rect = Rect::from_min_size(rect.min + vec2(0.0, 4.0), CARD);
                rects.push(rect);
                // Un identifiant par effet : le focus du clavier le suit quand il change de place.
                let builder = effect_ui(ui, "carte", copy, &name).max_rect(rect);
                let lines = curve_of(cx, copy);
                let state = &mut cx.state.effets;
                ui.scope_builder(builder, |ui| {
                    let on = p.effects.get(copy.0, copy.1).on.value();
                    let card = card(ui, rect, &name, on, selected == Some(copy), &lines);
                    if state.reveal == Some(copy) {
                        state.reveal = None;
                        ui.scroll_to_rect(rect.expand(4.0), None);
                    }
                    if card.clicked() || card.drag_started() {
                        state.selected = Some(copy);
                    }
                    if card.dragged() || card.drag_stopped() {
                        dragged = Some((i, card));
                    }

                    let below = rect.translate(vec2(0.0, CARD.y + 4.0));
                    let below = UiBuilder::new()
                        .max_rect(below.with_max_y(below.top() + SMALL))
                        .layout(Layout::left_to_right(Align::Center));
                    ui.scope_builder(below, |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let size = vec2((CARD.x - 8.0) / 3.0, SMALL);
                        let left = icon(ui, i > 0, size, Icon::Left, &format!("Avancer {name}"));
                        let right =
                            icon(ui, i < last, size, Icon::Right, &format!("Reculer {name}"));
                        take_focus(&mut state.focus, Focus::Left(copy), &left);
                        take_focus(&mut state.focus, Focus::Right(copy), &right);
                        if left.clicked() {
                            edit::move_to(&p.effects, setter, copy, i - 1);
                            state.selected = Some(copy);
                            state.reveal = Some(copy);
                            // Au bout de la rangée, ce bouton se désactive : l'autre prend le focus.
                            let end = i == 1 && left.has_focus();
                            state.focus = end.then_some(Focus::Right(copy));
                        }
                        if right.clicked() {
                            edit::move_to(&p.effects, setter, copy, i + 1);
                            state.selected = Some(copy);
                            state.reveal = Some(copy);
                            let end = i + 1 == last && right.has_focus();
                            state.focus = end.then_some(Focus::Left(copy));
                        }
                        let delete =
                            icon(ui, true, size, Icon::Cross, &format!("Supprimer {name}"));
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
                });
            }
            ui.add_space(4.0);
        });
        if let Some((from, card)) = dragged {
            let to = drop_rank(ui, &rects, from, &card);
            if to != from {
                edit::move_to(&p.effects, setter, list[from], to);
            }
        }
    });
}

/// Carte d'un effet : voyant, nom et courbe.
fn card(
    ui: &mut Ui,
    rect: Rect,
    name: &str,
    on: bool,
    selected: bool,
    lines: &[Vec<[f32; 2]>],
) -> Response {
    let t = theme::current();
    let id = ui.scope_id().with("choisir");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let (fill, border, ink) = match selected {
        true => (t.acc, t.acc, t.onk),
        false if response.hovered() => (t.ctl, t.trk, t.ink),
        false => (t.pan, t.edge, t.ink),
    };
    let border = Stroke::new(2.0, border);
    ui.painter()
        .rect(rect, 4.0, fill, border, StrokeKind::Inside);
    let light = match (on, selected) {
        (false, _) => Color32::TRANSPARENT,
        (true, true) => t.onk,
        (true, false) => t.lit,
    };
    let lamp = rect.min + vec2(16.0, 17.0);
    ui.painter().circle(lamp, 5.0, light, Stroke::new(1.5, ink));
    let title = Rect::from_min_max(
        rect.min + vec2(28.0, 6.0),
        pos2(rect.right() - 6.0, rect.top() + 28.0),
    );
    let title = UiBuilder::new()
        .max_rect(title)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(title, |ui| {
        let text = strong(name).color(ink);
        ui.add(Label::new(text).truncate().selectable(false));
    });
    let preview = Rect::from_min_max(rect.min + vec2(10.0, 32.0), rect.max - vec2(10.0, 8.0));
    curve(&screen(ui, preview), preview, lines, 2.2, on);
    focus_ring(ui, &response);
    let state = if on { "" } else { ", à l'arrêt" };
    let label = format!("{name}{state}");
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &label));
    response.on_hover_cursor(CursorIcon::Grab)
}

/// Montre où l'effet glissé se posera. Rend sa nouvelle place au relâchement de la souris, sinon `from` : l'hôte ne
/// reçoit qu'un déplacement.
fn drop_rank(ui: &Ui, rects: &[Rect], from: usize, card: &Response) -> usize {
    let Some(pointer) = card.interact_pointer_pos() else {
        return from;
    };
    let before = rects.iter().position(|r| pointer.x < r.right());
    let to = before.unwrap_or(rects.len() - 1);
    if card.drag_stopped() {
        // Échap arrête aussi le glissement, sans relâcher : rien ne bouge.
        let released = ui.input(|i| i.pointer.any_released());
        return if released { to } else { from };
    }
    if to != from {
        let x = if to > from {
            rects[to].right() + 3.0
        } else {
            rects[to].left() - 3.0
        };
        let stroke = Stroke::new(3.0, theme::current().ink);
        ui.painter().vline(x, rects[to].y_range(), stroke);
    }
    from
}

fn add_buttons(ui: &mut Ui, cx: &mut Cx, chain: i32) {
    let (effects, state) = (&cx.params.effects, &mut cx.state.effets);
    ui.spacing_mut().item_spacing.y = 2.0;
    heading(ui, "Ajouter", 22.0);
    ui.weak(RichText::new("à la fin de la chaîne").size(LABEL));
    ui.add_space(6.0);
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.spacing_mut().button_padding.x = 12.0;
    for kind in Kind::ALL {
        let name = edit::name(kind);
        let button = Button::new(format!("+   {name}"))
            .right_text("")
            .min_size(vec2(ui.available_width(), 36.0));
        let free = edit::free(effects, kind).is_some();
        let button = ui.add_enabled(free, button);
        focus_ring(ui, &button);
        let button = named(button, format!("Ajouter {name}")).on_disabled_hover_text(format!(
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
}

/// L'effet choisi : nom, marche ou arrêt, grande courbe et réglages.
fn effect(ui: &mut Ui, cx: &mut Cx, list: &[Copy]) {
    let Some(copy) = selected(&cx.state.effets, list) else {
        let text = RichText::new("Ajoute un effet avec les boutons de droite.").size(16.0);
        ui.centered_and_justified(|ui| ui.label(text));
        return;
    };
    let name = &edit::name_in(list, copy);
    let builder = effect_ui(ui, "réglages", copy, name).max_rect(ui.max_rect());
    ui.scope_builder(builder, |ui| {
        let inner = ui.max_rect();
        let effects = &cx.params.effects;
        let effect = effects.get(copy.0, copy.1);
        let on = effect.on.value();

        let title = UiBuilder::new()
            .max_rect(
                inner
                    .with_max_y(inner.top() + 62.0)
                    .translate(vec2(4.0, 0.0)),
            )
            .layout(Layout::left_to_right(Align::Center));
        ui.scope_builder(title, |ui| {
            heading(ui, name, 26.0).on_hover_text(format!(
                "Dans l'automation : {}",
                effect.on.name().trim_end_matches(" Actif")
            ));
        });
        let corner = Rect::from_min_size(pos2(inner.right() - 74.0, inner.top()), vec2(70.0, CELL));
        ui.scope_builder(UiBuilder::new().max_rect(corner), |ui| {
            let label = if on { "Marche" } else { "Arrêt" };
            if cell(ui, 70.0, label, |ui| power(ui, on, name)).clicked() {
                set(cx.setter, effect.on, !on);
            }
        });

        let min = inner.min + vec2(4.0, 72.0);
        let preview = Rect::from_min_size(min, vec2(400.0, 250.0));
        let painter = screen(ui, preview);
        let grid = Stroke::new(1.0, theme::current().grid);
        for part in [0.25, 0.5, 0.75] {
            painter.vline(preview.left() + part * 400.0, preview.y_range(), grid);
        }
        painter.hline(preview.x_range(), preview.center().y, grid);
        curve(&painter, preview, &curve_of(cx, copy), 4.0, on);
        ui.allocate_rect(preview, Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Image, true, format!("Aperçu : {name}")));

        // Le menu éventuel, puis les boutons rotatifs, par rangées de trois.
        let option = usize::from(matches!(copy.0, Kind::Delay | Kind::Filter));
        let count = option + effect.knobs.len();
        let area = Rect::from_min_max(
            pos2(preview.right() + 20.0, preview.top()),
            pos2(inner.right() - 4.0, preview.bottom()),
        );
        let slot = |i: usize| {
            let rows = count.div_ceil(3) as f32;
            let across = (count - i / 3 * 3).min(3) as f32;
            let x = (i % 3) as f32 - across / 2.0;
            let y = (i / 3) as f32 - rows / 2.0;
            let gap = 22.0;
            let min = area.center() + vec2(x * SLOT.x, y * (SLOT.y + gap) + gap / 2.0);
            UiBuilder::new()
                .id_salt(i)
                .max_rect(Rect::from_min_size(min, SLOT))
        };
        let mut synced = false;
        ui.scope_builder(slot(0), |ui| {
            if !on {
                ui.multiply_opacity(IDLE);
            }
            match copy.0 {
                Kind::Delay => {
                    let sync = &effects.delay[copy.1].sync;
                    synced = sync.value() != Division::Free;
                    let all = (0..Division::variants().len()).map(Division::from_index);
                    choice(
                        ui,
                        cx.setter,
                        name,
                        "Synchro",
                        sync,
                        &all.collect::<Vec<_>>(),
                    );
                }
                Kind::Filter => {
                    // Sans « Désactivé » : le bouton marche/arrêt s'en charge.
                    let kinds = [FilterType::Low, FilterType::Band, FilterType::High];
                    let kind = &effects.filter[copy.1].kind;
                    choice(ui, cx.setter, name, "Type", kind, &kinds);
                }
                _ => {}
            }
        });
        for (i, (label, param)) in effect.knobs.into_iter().enumerate() {
            ui.scope_builder(slot(option + i), |ui| {
                if !on || (synced && label == "Durée") {
                    ui.multiply_opacity(IDLE);
                }
                // Le nom de l'hôte porte le numéro de l'exemplaire, pas celui affiché.
                let mut knob = Knob::new(label, param).dial(72.0).width(SLOT.x).group(name);
                if let (Some(dest), "Coupure") = (cutoff(copy), label) {
                    knob = knob.dest(dest);
                }
                knob.show(ui, cx).accessible_name(format!("{name} {label}"))
            });
        }
    });
}

/// Réglage à choix, sous son étiquette.
fn choice<T: Enum + PartialEq + Clone + 'static>(
    ui: &mut Ui,
    setter: &ParamSetter,
    effect: &str,
    label: &str,
    param: &EnumParam<T>,
    options: &[T],
) {
    let texts: Vec<_> = options
        .iter()
        .map(|o| T::variants()[o.clone().to_index()])
        .collect();
    let value = param.value();
    let current = options.iter().position(|o| *o == value).unwrap_or(0);
    let chosen = cell(ui, SLOT.x, label, |ui| {
        ui.set_max_width(124.0);
        menu(ui, &format!("{effect} {label}"), current, &texts)
    });
    if let Some(i) = chosen {
        set(setter, param, options[i].clone());
    }
}

/// Destination de modulation de la coupure, pour un filtre.
fn cutoff((kind, n): Copy) -> Option<Dest> {
    (kind == Kind::Filter).then(|| Dest::EffectFilter1Cutoff.nth(n))
}

/// Courbe d'un effet. Celle d'un filtre suit sa coupure modulée.
fn curve_of(cx: &Cx, copy: Copy) -> Vec<Vec<[f32; 2]>> {
    let offset = cutoff(copy).map_or(0.0, |dest| cx.offset(dest));
    edit::curve(&cx.params.effects, copy, offset)
}

fn curve(painter: &Painter, rect: Rect, lines: &[Vec<[f32; 2]>], width: f32, on: bool) {
    let color = theme::current().line;
    let color = if on { color } else { color.gamma_multiply(0.5) };
    for line in lines {
        let points = line.iter().map(|&[x, y]| rect.lerp_inside(vec2(x, y)));
        let stroke = Stroke::new(width, color);
        painter.add(Shape::line(points.collect(), stroke));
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

enum Icon {
    Plus,
    Cross,
    Left,
    Right,
}

/// Bouton sans texte : le nom sert à la bulle d'aide et aux lecteurs d'écran. Le dessin ne dépend d'aucune police.
fn icon(ui: &mut Ui, enabled: bool, size: Vec2, icon: Icon, name: &str) -> Response {
    let response = ui.add_enabled(enabled, Button::new("").min_size(size));
    let fade = if enabled { 1.0 } else { 0.45 };
    let stroke = Stroke::new(2.0, theme::current().ink.gamma_multiply(fade));
    let lines: &[[(f32, f32); 2]] = match icon {
        Icon::Plus => &[[(-5.0, 0.0), (5.0, 0.0)], [(0.0, -5.0), (0.0, 5.0)]],
        Icon::Cross => &[[(-4.5, -4.5), (4.5, 4.5)], [(4.5, -4.5), (-4.5, 4.5)]],
        Icon::Left => &[[(2.5, -5.0), (-2.5, 0.0)], [(-2.5, 0.0), (2.5, 5.0)]],
        Icon::Right => &[[(-2.5, -5.0), (2.5, 0.0)], [(2.5, 0.0), (-2.5, 5.0)]],
    };
    let at = |(x, y)| response.rect.center() + vec2(x, y);
    for &[a, b] in lines {
        ui.painter().line_segment([at(a), at(b)], stroke);
    }
    focus_ring(ui, &response);
    named(response, name)
}

fn named(response: Response, name: impl Into<String>) -> Response {
    let name = name.into();
    response.accessible_name(&name).on_hover_text(name)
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

    const SCREEN: egui::Vec2 = vec2(1284.0, 590.0);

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
        assert!(w.says("Aucun effet : le son sort tel quel."));
        for name in ["Ajouter Distorsion", "Ajouter Delay", "Ajouter Distorsion"] {
            w.click(name);
        }
        assert_eq!(w.names(), ["Distorsion 1", "Delay", "Distorsion 2"]);
        w.find("Aperçu : Distorsion 2");
        assert_eq!(w.state.effets.selected, Some((Kind::Distortion, 1)));

        // Le focus suit l'effet, puis passe à l'autre bouton au bout de la rangée.
        w.press("Avancer Distorsion 2");
        assert_eq!(w.names(), ["Distorsion 1", "Distorsion 2", "Delay"]);
        w.press("Avancer Delay");
        assert_eq!(w.focus(), "Avancer Delay");
        w.key(Key::Enter);
        assert_eq!(w.names(), ["Delay", "Distorsion 1", "Distorsion 2"]);
        assert_eq!(w.focus(), "Reculer Delay");

        w.press("Supprimer Distorsion 1");
        assert_eq!(w.focus(), "Supprimer Distorsion");
        w.key(Key::Enter);
        assert_eq!(w.focus(), "Supprimer Delay");
        w.key(Key::Enter);
        assert!(w.names().is_empty());
        assert_eq!(w.focus(), "Ajouter Distorsion");
    }

    #[test]
    fn glisser_une_carte_change_l_ordre_au_relachement() {
        let mut w = Window::new();
        for name in ["Ajouter Chorus", "Ajouter Delay", "Ajouter Compresseur"] {
            w.click(name);
        }
        let (from, to) = (w.center("Chorus"), w.center("Compresseur"));
        w.button(from, true);
        w.frame(vec![Event::PointerMoved(from + vec2(20.0, 0.0))]);
        w.frame(vec![Event::PointerMoved(to)]);
        assert_eq!(w.names(), ["Chorus", "Delay", "Compresseur"]);
        w.button(to, false);
        assert_eq!(w.names(), ["Delay", "Compresseur", "Chorus"]);

        // Échap annule.
        let (from, to) = (w.center("Chorus"), w.center("Delay"));
        w.button(from, true);
        w.frame(vec![Event::PointerMoved(from - vec2(20.0, 0.0))]);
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
        assert!(w.says("Reçoit Sub"));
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
        w.press("Distorsion 2 Gain");
        assert_eq!(w.state.look.as_ref().unwrap().name, "Distorsion 2 · Gain");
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
        w.click("Delay 1");
        w.click("Delay 1, en marche");
        assert!(!w.params.effects.delay[0].on.value());
        w.find("Delay 1, à l'arrêt");
    }

    #[test]
    fn synchroniser_un_delay_puis_le_remplacer() {
        let mut w = Window::new();
        w.click("Ajouter Delay");
        w.click("Delay Synchro");
        w.click("1/8 pointé");
        let sync = |w: &Window| w.params.effects.delay[0].sync.value();
        assert_eq!(sync(&w), Division::EighthDotted);
        assert_eq!(w.find("Delay Synchro").1.value(), Some("1/8 pointé"));
        // Un delay ajouté repart de ses réglages par défaut.
        w.click("Supprimer Delay");
        w.click("Ajouter Delay");
        assert_eq!(sync(&w), Division::Free);
    }

    #[test]
    fn un_filtre_retire_perd_son_type_et_ses_liaisons() {
        let mut w = Window::new();
        w.click("Ajouter Filtre effet");
        w.click("Filtre effet Type");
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
        w.click("Supprimer Filtre effet");
        assert_eq!(onto(&w, Dest::EffectFilter1Cutoff), 0);
        assert_eq!(onto(&w, Dest::EffectFilter2Cutoff), 1);
        w.click("Ajouter Filtre effet");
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
        // Sept effets différents tiennent sans défiler.
        for (_, node) in &w.tree.nodes {
            let Some(b) = node.bounds().filter(|_| node.role() != Role::Group) else {
                continue;
            };
            let name = node.label().or(node.value()).unwrap_or_default();
            let inside = b.x0 >= 0.0
                && b.y0 >= 0.0
                && b.x1 <= f64::from(SCREEN.x)
                && b.y1 <= f64::from(SCREEN.y);
            assert!(inside, "{name} {b:?}");
        }
        // Un huitième fait défiler la rangée jusqu'à lui.
        w.click("Ajouter Delay");
        for _ in 0..60 {
            w.frame(vec![]);
        }
        let last = w.find("Delay 2").1.bounds().unwrap();
        assert!(last.x1 <= f64::from(SCREEN.x), "{last:?}");
    }
}
