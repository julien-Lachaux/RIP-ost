//! Bouton rotatif commun : souris, clavier, saisie, arc de modulation et dépôt d'une source.

use std::f32::consts::TAU;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{
    Align2, CursorIcon, EventFilter, FontId, Frame, Id, Key, Margin, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{LABEL, neon, parse, send, text};
use super::footer::{Look, name, signed_percent};
use crate::modulation::{Dest, Source, links};
use crate::theme::{self, Theme};

/// Hauteur de l'étiquette, puis de la valeur.
const ROW: f32 = 16.0;
const VALUE: f32 = 18.0;
/// Cadran pour lequel les cotes du dessin sont données, et celui par défaut.
pub const DIAL: f32 = 46.0;
const SMALL: f32 = 36.0;
/// Course de la souris pour toute la plage, en points, puis avec Maj.
const TRAVEL: f32 = 180.0;
const FINE_TRAVEL: f32 = 1600.0;
/// Quantité d'une liaison créée en déposant une source.
const DROPPED: f32 = 0.25;

pub const FULL: &str = "Les 16 liaisons sont prises : retires-en une dans la matrice.";

/// Au clavier : flèches, Page préc. et suiv., Début, Fin, Maj pour affiner, Suppr pour la valeur par défaut, Entrée
/// pour saisir.
pub struct Knob<'a, P: Param> {
    label: &'a str,
    param: &'a P,
    width: f32,
    dial: f32,
    dest: Option<Dest>,
    group: Option<&'a str>,
}

/// Début du nom d'un réglage : un mot, et son numéro s'il en a un. `None` pour un réglage seul, comme « Macro 1 ».
fn group(name: &str) -> Option<&str> {
    let word = name.find(' ')?;
    let next = &name[word + 1..];
    let number = next.find(|c: char| !c.is_ascii_digit());
    match number {
        Some(0) => Some(&name[..word]),
        Some(n) => Some(&name[..word + 1 + n]),
        None => None,
    }
}

/// Saisie en cours. Le champ prend le focus à sa première image.
#[derive(Clone)]
struct Edit {
    text: String,
    opened: bool,
}

impl<'a, P: Param> Knob<'a, P> {
    pub fn new(label: &'a str, param: &'a P) -> Self {
        Self {
            label,
            param,
            width: 74.0,
            dial: SMALL,
            dest: None,
            group: group(param.name()),
        }
    }

    /// Nom affiché dans la barre du bas avant celui du réglage. Sans lui, il vient du nom donné à l'hôte.
    pub fn group(mut self, group: &'a str) -> Self {
        self.group = Some(group);
        self
    }

    /// Nom affiché dans la barre du bas, avec les mots du bouton.
    fn title(&self, separator: &str) -> String {
        let group = self.group.map(|g| format!("{g}{separator}"));
        group.unwrap_or_default() + self.label
    }

    /// Diamètre du cadran : 36 par défaut, 46 dans une case haute de `CELL`, plus pour un réglage principal.
    pub fn dial(mut self, dial: f32) -> Self {
        self.dial = dial;
        self
    }

    /// Largeur minimale, 74 par défaut : un libellé plus long élargit le bouton.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Le réglage se module : il accepte une `Source` glissée et montre l'arc de ses liaisons. Pour une hauteur, à
    /// mettre sur les demi-tons ou l'octave, pas sur l'accord fin.
    pub fn dest(mut self, dest: Dest) -> Self {
        self.dest = Some(dest);
        self
    }

    pub fn show(self, ui: &mut Ui, cx: &mut Cx) -> Response {
        let (param, theme) = (self.param, theme::current());
        let font = FontId::proportional(LABEL);
        let label = ui
            .painter()
            .layout_no_wrap(self.label.into(), font, theme.mut_);
        // Le cadran respire un peu quand il est grand.
        let gap = if self.dial >= DIAL { 6.0 } else { 1.0 };
        let height = ROW + gap + self.dial + 2.0 + VALUE;
        let size = vec2(self.width.max(label.size().x + 4.0), height);
        let (_, rect) = ui.allocate_space(size);
        let id = ui.scope_id().with(param.name());
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let value_rect = rect.with_min_y(rect.bottom() - VALUE);
        let edit_id = id.with("saisie");
        let edit = ui.data(|d| d.get_temp::<Edit>(edit_id));

        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let current = param.unmodulated_normalized_value();
        let mut value = None;
        let mut amount = None;
        if let Some(source) = cx.state.armed {
            amount = Some(self.dose(ui, cx, &response, source));
        } else {
            value = turned(ui, &response, param, current, 0.01);
        }
        // Entrée et Espace comptent comme un clic, sans position.
        let on_value = response
            .interact_pointer_pos()
            .is_none_or(|p| value_rect.contains(p));
        if amount.is_some() {
            // Le bouton dose une liaison : sa propre valeur ne change pas.
        } else if response.double_clicked() && !on_value {
            value = Some(param.default_normalized_value());
        } else if response.clicked() && on_value && edit.is_none() {
            let (text, opened) = (text(param, current), false);
            ui.data_mut(|d| d.insert_temp(edit_id, Edit { text, opened }));
            ui.ctx().request_repaint();
        }
        if let Some(source) = response.dnd_release_payload::<Source>() {
            // Avant le message de `link`, qu'un changement de réglage en cours effacerait.
            cx.state.look = Some(self.looked(current));
            self.link(cx, *source, DROPPED);
        }

        if ui.is_rect_visible(rect) {
            let receives = self.dest.is_some() && response.dnd_hover_payload::<Source>().is_some();
            let mut painter = ui.painter().clone();
            if amount.is_some() && self.dest.is_none() {
                painter.multiply_opacity(0.45);
            }
            if response.hovered() || receives {
                painter.rect_filled(rect, 4.0, theme.ctl);
            }
            if response.has_focus() || receives {
                let stroke = Stroke::new(2.0, theme.ink);
                painter.rect_stroke(rect, 6.0, stroke, StrokeKind::Outside);
            }
            let x = rect.center().x - label.size().x / 2.0;
            painter.galley(pos2(x, rect.top()), label, theme.mut_);
            let center = pos2(rect.center().x, rect.top() + ROW + gap + self.dial / 2.0);
            let shown = value.unwrap_or(current);
            self.paint(&painter, center, theme, shown, amount, cx);
            if edit.is_none() {
                let (text, color) = match amount.filter(|a| *a != 0.0) {
                    Some(amount) => (signed_percent(amount), theme.lit),
                    None => (text(param, shown), theme.ink),
                };
                let font = FontId::proportional(14.0);
                let at = value_rect.center();
                painter.text(at, Align2::CENTER_CENTER, text, font, color);
            }
        }
        if let Some(edit) = edit
            && let Some(typed) = self.field(ui, &response, value_rect, edit_id, edit)
        {
            value = Some(typed);
        }
        if amount.is_none() {
            send(cx.setter, param, &response, value);
        }

        let shown = value.unwrap_or(current);
        self.look(ui, cx, &response, value.is_some(), shown);
        response.widget_info(|| {
            let (name, text) = match (cx.state.armed, amount) {
                (Some(source), Some(amount)) => {
                    let name = format!("{}, modulation par {}", param.name(), name(source));
                    (name, signed_percent(amount))
                }
                _ => (param.name().into(), text(param, shown)),
            };
            let mut info = WidgetInfo::slider(ui.is_enabled(), f64::from(shown), name);
            info.current_text_value = Some(text);
            info
        });
        response.on_hover_cursor(CursorIcon::ResizeVertical)
    }

    /// Montre ce réglage dans la barre du bas dès qu'on le survole, le choisit au clavier ou le change.
    fn look(&self, ui: &Ui, cx: &mut Cx, response: &Response, changed: bool, value: f32) {
        let name = self.title(" · ");
        let same = cx.state.look.as_ref().is_some_and(|l| l.name == name);
        let entered = response.hovered() && ui.input(|i| i.pointer.is_moving());
        if !same && !(entered || changed || response.gained_focus()) {
            return;
        }
        if !same {
            cx.state.message.clear();
        }
        cx.state.look = Some(self.looked(value));
    }

    fn looked(&self, value: f32) -> Look {
        Look {
            name: self.title(" · "),
            value: text(self.param, value),
            dest: self.dest,
        }
    }

    /// Règle la quantité de la liaison entre `source` et ce réglage, et la rend. Double-clic ou Suppr la retire.
    fn dose(&self, ui: &Ui, cx: &mut Cx, response: &Response, source: Source) -> f32 {
        let routes = &cx.params.modulation.routes;
        let linked = self
            .dest
            .and_then(|dest| links::onto(routes, dest).find(|(_, r)| r.source.value() == source));
        // Pendant un glissement, la liaison reste celle du début : l'hôte voit un seul geste.
        let slot_id = response.id.with("liaison");
        let dragging = !response.drag_started() && (response.dragged() || response.drag_stopped());
        let slot = if dragging {
            ui.data(|d| d.get_temp::<usize>(slot_id))
        } else {
            linked.map(|(i, _)| i)
        };
        let current = slot.map_or(0.0, |i| routes[i].amount.value());

        let erase = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
        if response.double_clicked() || erase {
            if let Some(dest) = self.dest {
                links::disconnect(routes, cx.setter, source, dest);
            }
            return 0.0;
        }
        // Une quantité va de -100 à 100 %.
        let empty = &routes[0].amount;
        let turned = turned(ui, response, empty, (current + 1.0) / 2.0, 0.005);
        let slot = match (slot, turned) {
            (None, Some(_)) if !dragging => self.link(cx, source, 0.0),
            _ => slot,
        };
        if response.drag_started() {
            ui.data_mut(|d| match slot {
                Some(i) => {
                    d.insert_temp(slot_id, i);
                }
                None => {
                    d.remove::<usize>(slot_id);
                }
            });
        }
        let Some(i) = slot else { return 0.0 };
        send(cx.setter, &routes[i].amount, response, turned);
        turned.map_or(current, |n| n * 2.0 - 1.0)
    }

    fn link(&self, cx: &mut Cx, source: Source, amount: f32) -> Option<usize> {
        let Some(dest) = self.dest else {
            cx.state.message = format!("{} : ce réglage ne se module pas.", self.title(", "));
            return None;
        };
        let routes = &cx.params.modulation.routes;
        let linked = links::connect(routes, cx.setter, source, dest, amount);
        cx.state.message = if linked.is_some() {
            String::new()
        } else {
            FULL.into()
        };
        linked
    }

    /// Champ de saisie, et valeur validée par Entrée ou en quittant le champ. Échap annule.
    fn field(
        &self,
        ui: &mut Ui,
        knob: &Response,
        rect: Rect,
        id: Id,
        mut edit: Edit,
    ) -> Option<f32> {
        if !edit.opened {
            let mut state = TextEditState::default();
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(edit.text.chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
        }
        let field = TextEdit::singleline(&mut edit.text)
            .id(id)
            .font(FontId::proportional(14.0))
            .align(Align2::CENTER_CENTER)
            .margin(Margin::ZERO)
            .frame(Frame::NONE.fill(theme::current().bg));
        let field = ui.put(rect, field);
        let name = format!("{}, saisir une valeur", self.param.name());
        field.widget_info(|| WidgetInfo::text_edit(true, "", &edit.text, &name));
        if field.has_focus() {
            edit.opened = true;
            ui.data_mut(|d| d.insert_temp(id, edit));
            return None;
        }
        ui.data_mut(|d| d.remove::<Edit>(id));
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        let cancelled = pressed(Key::Escape);
        if cancelled || pressed(Key::Enter) {
            knob.request_focus();
        }
        // Sans `lost_focus`, la vue a été quittée pendant la saisie.
        (field.lost_focus() && !cancelled)
            .then(|| parse(self.param, &edit.text))
            .flatten()
    }

    fn paint(
        &self,
        painter: &Painter,
        center: Pos2,
        theme: &Theme,
        value: f32,
        dosed: Option<f32>,
        cx: &Cx,
    ) {
        let size = self.dial / DIAL;
        let at = |radius: f32, value: f32| polar(center, radius * size, value);
        let arc = |radius: f32, from: f32, to: f32| -> Vec<Pos2> {
            let steps = (0..=48).map(|i| egui::lerp(from..=to, i as f32 / 48.0));
            steps.map(|v| at(radius, v)).collect()
        };
        let rail = Stroke::new(1.4 * size, theme.trk);
        painter.add(Shape::line(arc(20.5, 0.0, 1.0), rail));
        // Le néon suit la valeur modulée, le repère reste sur la valeur réglée.
        let zero = origin(self.param);
        let lit = match self.dest {
            Some(dest) if dosed.is_none() => moved(self.param, dest, value, cx.offset(dest)),
            _ => value,
        };
        if (lit - zero).abs() >= 0.004 {
            let strength = (lit - zero).abs() / zero.max(1.0 - zero);
            neon(painter, arc(20.5, zero, lit), 3.0 * size, strength);
        }
        if let Some(dest) = self.dest {
            let routes = &cx.params.modulation.routes;
            let sum = || {
                links::onto(routes, dest)
                    .map(|(_, r)| r.amount.value())
                    .sum()
            };
            let end = modulated(self.param, dest, value, dosed.unwrap_or_else(sum));
            if (end - value).abs() >= 0.004 {
                let stroke = Stroke::new(3.0 * size, theme.ink);
                painter.add(Shape::line(arc(27.0, value, end), stroke));
            }
        }
        painter.circle_filled(center + vec2(0.0, 2.0 * size), 16.0 * size, theme.bg);
        painter.circle_filled(center, 16.0 * size, theme.cap);
        painter.circle_filled(center, 11.8 * size, theme.ctl);
        let hand = [at(3.0, value), at(15.5, value)];
        painter.line_segment(hand, Stroke::new(2.2 * size, theme.ink));
    }
}

/// Valeur normalisée d'un réglage à cet instant, modulation de la dernière note comprise : pour animer une courbe.
pub fn live<P: Param>(cx: &Cx, param: &P, dest: Dest) -> f32 {
    let value = param.unmodulated_normalized_value();
    moved(param, dest, value, cx.offset(dest))
}

/// Valeur demandée par la souris ou le clavier. `step` est le pas des flèches d'un réglage continu.
fn turned<P: Param>(
    ui: &Ui,
    response: &Response,
    param: &P,
    current: f32,
    step: f32,
) -> Option<f32> {
    let fine = ui.input(|i| i.modifiers.shift);
    if response.dragged() || response.drag_stopped() {
        // Position sans arrondi, gardée à part : un réglage à crans ne bougerait jamais d'un petit geste.
        let start = if response.drag_started() {
            None
        } else {
            ui.data(|d| d.get_temp::<f32>(response.id))
        };
        let travel = if fine { FINE_TRAVEL } else { TRAVEL };
        let moved = start.unwrap_or(current) - response.drag_delta().y / travel;
        let moved = moved.clamp(0.0, 1.0);
        ui.data_mut(|d| d.insert_temp(response.id, moved));
        return Some(moved);
    }
    if !response.has_focus() {
        return None;
    }
    let arrows = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
    let presses = |key| ui.input(|i| i.num_presses(key)) as f32;
    if presses(Key::Delete) + presses(Key::Backspace) > 0.0 {
        return Some(param.default_normalized_value());
    }
    if presses(Key::Home) > 0.0 {
        return Some(0.0);
    }
    if presses(Key::End) > 0.0 {
        return Some(1.0);
    }
    let step = match param.step_count() {
        Some(steps) => 1.0 / steps as f32,
        None if fine => step / 10.0,
        None => step,
    };
    let count = presses(Key::ArrowUp) + presses(Key::ArrowRight)
        - presses(Key::ArrowDown)
        - presses(Key::ArrowLeft)
        + 10.0 * (presses(Key::PageUp) - presses(Key::PageDown));
    (count != 0.0).then(|| (current + count * step).clamp(0.0, 1.0))
}

/// Départ de l'arc de valeur : le zéro d'un réglage qui va du négatif au positif, sinon le minimum.
fn origin<P: Param>(param: &P) -> f32 {
    let ptr = param.as_ptr();
    // SAFETY: `ptr` vient de `param`, emprunté pendant tout l'appel.
    unsafe {
        if ptr.preview_plain(0.0) < 0.0 && ptr.preview_plain(1.0) > 0.0 {
            ptr.preview_normalized(0.0)
        } else {
            0.0
        }
    }
}

/// Position normalisée d'un réglage placé en `value`, une fois modulé de `amount`.
fn modulated<P: Param>(param: &P, dest: Dest, value: f32, amount: f32) -> f32 {
    shifted(param, value, |plain| dest.shifted(plain, amount))
}

/// La même pour un décalage déjà calculé par le moteur.
fn moved<P: Param>(param: &P, dest: Dest, value: f32, offset: f32) -> f32 {
    if offset == 0.0 {
        return value;
    }
    shifted(param, value, |plain| dest.moved(plain, offset))
}

fn shifted<P: Param>(param: &P, value: f32, shift: impl Fn(f32) -> f32) -> f32 {
    let ptr = param.as_ptr();
    // SAFETY: `ptr` vient de `param`, emprunté pendant tout l'appel.
    let plain = unsafe { ptr.preview_plain(value) };
    let shifted = shift(plain);
    let end = match param.step_count() {
        // Le moteur module aussi entre les crans.
        Some(steps) => value + (shifted - plain) / steps as f32,
        // SAFETY: comme plus haut.
        None => unsafe { ptr.preview_normalized(shifted) },
    };
    end.clamp(0.0, 1.0)
}

/// Point du cadran : 270 degrés, ouverts vers le bas.
fn polar(center: Pos2, radius: f32, value: f32) -> Pos2 {
    let angle = (value * 0.75 - 0.625) * TAU;
    center + radius * vec2(angle.cos(), angle.sin())
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, RawInput};

    use super::*;
    use crate::browser::Browser;
    use crate::modulation::ROUTES;
    use crate::params::SynthParams;
    use crate::ui::State;
    use crate::ui::testing::{Host, key};

    struct Bench {
        ctx: egui::Context,
        host: Host,
        params: SynthParams,
        state: State,
        time: f64,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                ctx: egui::Context::default(),
                host: Host::default(),
                params: SynthParams::default(),
                state: State::new(Browser::new(None)),
                time: 0.0,
            }
        }

        fn frame<P: Param>(
            &mut self,
            param: fn(&SynthParams) -> &P,
            dest: Option<Dest>,
            events: Vec<Event>,
        ) -> Response {
            self.time += 0.02;
            let input = RawInput {
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut response = None;
            let mut output = self.ctx.run_ui(input, |ui| {
                let cx = &mut Cx {
                    params: &self.params,
                    setter: &ParamSetter::new(&self.host),
                    state: &mut self.state,
                };
                let mut knob = Knob::new("Test", param(&self.params));
                knob.dest = dest;
                response = Some(knob.show(ui, cx));
            });
            output.textures_delta.clear();
            response.unwrap()
        }

        /// Une image par événement, puis une image au repos.
        fn play<P: Param>(&mut self, param: fn(&SynthParams) -> &P, events: Vec<Vec<Event>>) {
            for events in events {
                self.frame(param, None, events);
            }
            self.frame(param, None, vec![]);
        }
    }

    fn button(pos: Pos2, pressed: bool) -> Vec<Event> {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            },
        ]
    }

    fn click(pos: Pos2) -> Vec<Vec<Event>> {
        vec![button(pos, true), button(pos, false)]
    }

    #[test]
    fn un_glissement_lent_tourne_un_reglage_a_crans_en_un_seul_geste() {
        let mut b = Bench::new();
        let semis: fn(&SynthParams) -> &IntParam = |p| &p.osc[0].semis;
        let center = b.frame(semis, None, vec![]).rect.center();
        let mut events = vec![button(center, true)];
        // 90 points vers le haut, un par un : la moitié de la plage de 48 demi-tons.
        events.extend((1..=90).map(|y| vec![Event::PointerMoved(center - vec2(0.0, y as f32))]));
        events.push(button(center - vec2(0.0, 90.0), false));
        b.play(semis, events);
        // egui attend quelques points avant de reconnaître un glissement.
        let value = b.params.osc[0].semis.value();
        assert!((21..=24).contains(&value), "{value}");
        let calls = b.host.take();
        let ends = |name| calls.iter().filter(|c| **c == name).count();
        assert_eq!((calls[0], ends("begin"), ends("end")), ("begin", 1, 1));
        assert_eq!(calls.last(), Some(&"end"));
    }

    #[test]
    fn le_clavier_regle_borne_et_remet_la_valeur_par_defaut() {
        let mut b = Bench::new();
        let fine: fn(&SynthParams) -> &FloatParam = |p| &p.osc[0].fine;
        b.play(fine, vec![vec![], key(Key::Tab)]);
        for (k, expected) in [
            (Key::ArrowUp, 2.0),
            (Key::ArrowRight, 4.0),
            (Key::ArrowDown, 2.0),
            (Key::PageUp, 22.0),
            (Key::End, 100.0),
            (Key::PageUp, 100.0),
            (Key::Home, -100.0),
            (Key::Delete, 0.0),
        ] {
            b.play(fine, vec![key(k)]);
            let value = b.params.osc[0].fine.value();
            assert!((value - expected).abs() < 0.06, "{k:?} : {value}");
        }
        // Rien n'est envoyé à la borne : sept gestes pour huit touches.
        assert_eq!(b.host.take(), ["begin", "set", "end"].repeat(7));
    }

    #[test]
    fn le_double_clic_remet_la_valeur_par_defaut() {
        let mut b = Bench::new();
        let level: fn(&SynthParams) -> &FloatParam = |p| &p.osc[1].level;
        let rect = b.frame(level, None, vec![]).rect;
        b.play(level, vec![key(Key::Tab), key(Key::End)]);
        assert_eq!(b.params.osc[1].level.value(), 1.0);
        let twice = [click(rect.center()), click(rect.center())].concat();
        b.play(level, twice);
        assert_eq!(b.params.osc[1].level.value(), 0.5);
    }

    #[test]
    fn la_valeur_se_saisit_au_clavier_et_a_la_souris() {
        let mut b = Bench::new();
        let position: fn(&SynthParams) -> &FloatParam = |p| &p.osc[0].position;
        let rect = b.frame(position, None, vec![]).rect;
        let typed = |text: &str| vec![Event::Text(text.into())];

        // Ouvrir puis valider sans rien changer garde 2/3, affiché « 67 % ».
        b.play(position, vec![key(Key::Tab), key(Key::Enter), vec![]]);
        b.play(position, vec![key(Key::Enter)]);
        assert!(b.host.take().is_empty());

        // Échap annule, et le bouton reprend le focus.
        b.play(position, vec![key(Key::Enter), vec![], typed("12")]);
        b.play(position, vec![key(Key::Escape)]);
        assert!(b.host.take().is_empty());
        assert!(b.frame(position, None, vec![]).has_focus());

        b.play(position, vec![key(Key::Enter), vec![], typed("35")]);
        b.play(position, vec![key(Key::Enter)]);
        assert_eq!(b.host.take(), ["begin", "set", "end"]);
        assert!((b.params.osc[0].position.value() - 0.35).abs() < 1e-4);

        // À la souris, sur la valeur ; cliquer ailleurs valide.
        b.play(position, click(rect.center_bottom() - vec2(0.0, 5.0)));
        b.play(position, vec![typed("abc"), typed("40")]);
        b.play(position, click(rect.right_bottom() + vec2(200.0, 200.0)));
        assert!(b.host.take().is_empty(), "« abc40 » n'est pas une valeur");
        b.play(position, click(rect.center_bottom() - vec2(0.0, 5.0)));
        b.play(position, vec![typed("40")]);
        b.play(position, click(rect.right_bottom() + vec2(200.0, 200.0)));
        assert!((b.params.osc[0].position.value() - 0.4).abs() < 1e-4);
    }

    #[test]
    fn deposer_une_source_cree_une_liaison() {
        let mut b = Bench::new();
        let level: fn(&SynthParams) -> &FloatParam = |p| &p.osc[1].level;
        let dest = Some(Dest::Osc2Level);
        let center = b.frame(level, dest, vec![]).rect.center();
        let drop = |b: &mut Bench, source, dest| {
            b.frame(level, dest, button(pos2(500.0, 500.0), true));
            egui::DragAndDrop::set_payload(&b.ctx, source);
            b.frame(level, dest, vec![Event::PointerMoved(center)]);
            b.frame(level, dest, button(center, false));
            b.frame(level, dest, vec![]);
        };
        drop(&mut b, Source::Lfo1, dest);
        let linked = |b: &Bench| links::used(&b.params.modulation.routes).count();
        let route = &b.params.modulation.routes[0];
        assert!(route.source.value() == Source::Lfo1 && route.dest.value() == Dest::Osc2Level);
        assert_eq!(route.amount.value(), DROPPED);
        assert_eq!(
            b.params.osc[1].level.value(),
            0.5,
            "le bouton ne tourne pas"
        );

        drop(&mut b, Source::Lfo1, dest);
        assert_eq!(linked(&b), 1);
        assert!(b.state.message.is_empty());

        drop(&mut b, Source::Lfo2, None);
        assert_eq!(linked(&b), 1);
        assert!(!b.state.message.is_empty());

        for i in 0..ROUTES {
            let (routes, setter) = (&b.params.modulation.routes, ParamSetter::new(&b.host));
            links::connect(routes, &setter, Source::Env2, Dest::from_index(i), 0.1);
        }
        assert_eq!(linked(&b), ROUTES);
        drop(&mut b, Source::Lfo3, dest);
        assert_eq!(b.state.message, FULL);
    }

    #[test]
    fn une_source_choisie_se_dose_en_tournant_le_bouton() {
        let mut b = Bench::new();
        let level: fn(&SynthParams) -> &FloatParam = |p| &p.osc[1].level;
        let dest = Some(Dest::Osc2Level);
        let center = b.frame(level, dest, vec![]).rect.center();
        b.state.armed = Some(Source::Lfo1);
        // Un glissement de 90 points : environ la moitié de la course de -100 à 100 %.
        b.frame(level, dest, button(center, true));
        for y in 1..=90 {
            let to = center - vec2(0.0, y as f32);
            b.frame(level, dest, vec![Event::PointerMoved(to)]);
        }
        b.frame(level, dest, button(center - vec2(0.0, 90.0), false));
        b.frame(level, dest, vec![]);
        let amount = |b: &Bench| b.params.modulation.routes[0].amount.value();
        assert!((0.8..=1.0).contains(&amount(&b)), "{}", amount(&b));
        assert_eq!(
            b.params.osc[1].level.value(),
            0.5,
            "le réglage ne bouge pas"
        );
        let used = |b: &Bench| links::used(&b.params.modulation.routes).count();
        assert_eq!(used(&b), 1);
        // La création, en gestes courts, puis un seul geste pour tout le glissement.
        let calls = b.host.take();
        let count = |name| calls.iter().filter(|c| **c == name).count();
        assert_eq!((count("begin"), count("end")), (4, 4), "{calls:?}");

        let before = amount(&b);
        b.frame(level, dest, key(Key::ArrowDown));
        assert!((before - amount(&b) - 0.01).abs() < 1e-4);
        b.frame(level, dest, key(Key::Delete));
        assert_eq!(used(&b), 0);

        // Un réglage qui ne se module pas ne change rien.
        b.host.take();
        b.frame(level, None, key(Key::ArrowUp));
        assert!(b.host.take().is_empty());
        assert!(b.state.message.contains("ne se module pas"));
    }

    #[test]
    fn le_refus_d_une_source_deposee_reste_affiche() {
        let mut b = Bench::new();
        let level: fn(&SynthParams) -> &FloatParam = |p| &p.osc[1].level;
        let center = b.frame(level, None, vec![]).rect.center();
        b.state.look = Some(Look {
            name: "Autre réglage".into(),
            value: String::new(),
            dest: None,
        });
        // Une source glissée depuis la barre du bas.
        b.frame(level, None, button(pos2(1.0, 1.0), true));
        egui::DragAndDrop::set_payload(&b.ctx, Source::Lfo1);
        b.frame(level, None, vec![Event::PointerMoved(center)]);
        b.frame(level, None, button(center, false));
        for x in 1..4 {
            let to = center + vec2(x as f32, 0.0);
            b.frame(level, None, vec![Event::PointerMoved(to)]);
        }
        assert!(
            b.state.message.contains("ne se module pas"),
            "{:?}",
            b.state.message
        );
    }

    #[test]
    fn la_barre_du_bas_separe_le_groupe_du_reglage() {
        for (name, expected) in [
            ("Osc 1 Accord fin", Some("Osc 1")),
            ("Filtre 6 Coupure", Some("Filtre 6")),
            ("Sub Niveau", Some("Sub")),
            ("Macro 1", None),
            ("Glissando", None),
        ] {
            assert_eq!(group(name), expected, "{name}");
        }
        let mut b = Bench::new();
        let fine: fn(&SynthParams) -> &FloatParam = |p| &p.osc[0].fine;
        let center = b.frame(fine, None, vec![]).rect.center();
        b.play(fine, click(center));
        // Le mot est celui du bouton, « Test » ici, pas celui de l'hôte.
        assert_eq!(b.state.look.unwrap().name, "Osc 1 · Test");
    }

    #[test]
    fn l_arc_suit_les_unites_du_moteur() {
        let p = SynthParams::default();
        let at = |param: &FloatParam, plain| param.preview_normalized(plain);
        let cutoff = &p.filters[0].cutoff;
        // Un huitième de 96 demi-tons : une octave.
        let end = modulated(cutoff, Dest::Filter1Cutoff, at(cutoff, 500.0), 0.125);
        assert!((cutoff.preview_plain(end) - 1000.0).abs() < 1.0);
        let end = modulated(cutoff, Dest::Filter1Cutoff, at(cutoff, 15_000.0), 1.0);
        assert_eq!(end, 1.0);
        // 24 demi-tons à 100 % : la moitié de la plage, dans les trois unités.
        for (from, to) in [
            (0.5, modulated(&p.osc[0].semis, Dest::Osc1Pitch, 0.5, 0.5)),
            (0.0, modulated(&p.sub.octave, Dest::SubPitch, 0.0, 0.5)),
        ] {
            assert!((to - from - 0.25).abs() < 1e-5, "{from} {to}");
        }
        let end = modulated(&p.noise[0].semis, Dest::Noise1Pitch, 0.5, 1.0);
        assert!((end - 0.75).abs() < 1e-5);
        assert_eq!(origin(&p.osc[0].pan), 0.5);
        assert_eq!(origin(&p.osc[0].level), 0.0);
    }
}
