//! Barre du bas : sources de modulation, macros et réglage en cours.

use egui::{Align2, Button, FontId, LayerId, Order, Role, Sense, Ui, WidgetInfo, vec2};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::subtitle;
use super::knob::Knob;
use crate::modulation::{Dest, Source, links};
use crate::theme;

const SOURCES: [Source; 10] = [
    Source::Env1,
    Source::Env2,
    Source::Env3,
    Source::Lfo1,
    Source::Lfo2,
    Source::Lfo3,
    Source::Lfo4,
    Source::Velocity,
    Source::Pressure,
    Source::Wheel,
];
const MACROS: [Source; crate::modulation::MACROS] = [
    Source::Macro1,
    Source::Macro2,
    Source::Macro3,
    Source::Macro4,
];
const GAP: f32 = 6.0;

/// Réglage affiché dans la barre du bas : le dernier survolé, choisi au clavier ou changé.
pub struct Look {
    pub name: String,
    pub value: String,
    pub dest: Option<Dest>,
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    ui.horizontal_top(|ui| {
        section(ui, 520.0, |ui| sources(ui, cx));
        ui.add_space(30.0);
        section(ui, 330.0, |ui| macros(ui, cx));
        ui.add_space(30.0);
        section(ui, ui.available_width(), |ui| current(ui, cx));
    });
}

fn section(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn sources(ui: &mut Ui, cx: &mut Cx) {
    subtitle(ui, "Sources de modulation");
    let width = (ui.available_width() - 4.0 * GAP) / 5.0;
    for row in SOURCES.chunks(5) {
        ui.horizontal(|ui| {
            for &source in row {
                chip(ui, cx, source, name(source), vec2(width, 36.0));
            }
        });
    }
}

fn macros(ui: &mut Ui, cx: &mut Cx) {
    let params = cx.params;
    ui.horizontal(|ui| {
        for (m, source) in params.modulation.macros.iter().zip(MACROS) {
            ui.vertical(|ui| {
                ui.set_width(74.0);
                Knob::new(name(source), &m.value).show(ui, cx);
                chip(ui, cx, source, "Relier", vec2(74.0, 32.0));
            });
        }
    });
}

pub fn name(source: Source) -> &'static str {
    Source::variants()[source.to_index()]
}

/// Bouton d'une source, à glisser sur un réglage ou à choisir pour doser ses liaisons.
fn chip(ui: &mut Ui, cx: &mut Cx, source: Source, text: &str, size: egui::Vec2) {
    let theme = theme::current();
    let count = links::used(&cx.params.modulation.routes)
        .filter(|(_, r)| r.source.value() == source)
        .count();
    let armed = cx.state.armed == Some(source);
    let text = if count > 0 {
        format!("{text} ×{count}")
    } else {
        text.into()
    };
    let (fill, ink) = if armed {
        (theme.modulation, theme.on_mod)
    } else {
        (theme.ctl, theme.ink)
    };
    let button = Button::new(egui::RichText::new(text).color(ink))
        .fill(fill)
        .min_size(size)
        .sense(Sense::click_and_drag());
    let response = ui.add_sized(size, button);
    response.widget_info(|| {
        let links = match count {
            0 => "aucune liaison".into(),
            1 => "1 liaison".into(),
            n => format!("{n} liaisons"),
        };
        let label = format!("{}, {links}", name(source));
        WidgetInfo::selected(Role::Button, true, armed, label)
    });
    response.dnd_set_drag_payload(source);
    if response.dragged()
        && let Some(at) = ui.ctx().pointer_interact_pos()
    {
        let layer = LayerId::new(Order::Tooltip, response.id);
        let painter = ui.ctx().layer_painter(layer);
        let font = FontId::proportional(14.0);
        let galley = painter.layout_no_wrap(name(source).into(), font, theme.on_mod);
        let rect = Align2::LEFT_BOTTOM
            .anchor_size(at + vec2(10.0, -10.0), galley.size())
            .expand(4.0);
        painter.rect_filled(rect, 4.0, theme.modulation);
        painter.galley(rect.min + vec2(4.0, 4.0), galley, theme.on_mod);
    }
    if response.clicked() {
        cx.state.armed = (!armed).then_some(source);
        cx.state.message.clear();
    }
}

fn current(ui: &mut Ui, cx: &mut Cx) {
    let routes = &cx.params.modulation.routes;
    let look = cx.state.look.as_ref();
    let title = match (cx.state.armed, look) {
        (Some(source), _) => format!("Relier {}", name(source)),
        (None, Some(look)) => format!("{} : {}", look.name, look.value),
        (None, None) => "Réglage en cours".into(),
    };
    subtitle(ui, &title);
    let dest = look.and_then(|l| l.dest);
    let mut linked = dest.into_iter().flat_map(|d| links::onto(routes, d));
    let hint = if !cx.state.message.is_empty() {
        &cx.state.message
    } else if cx.state.armed.is_some() {
        "Tourne un bouton non estompé pour doser la modulation. Double-clic ou Suppr pour la retirer. Échap pour finir."
    } else if look.is_none() {
        "Survole un réglage pour voir sa valeur."
    } else if dest.is_none() {
        "Ce réglage ne se module pas."
    } else if linked.next().is_some() {
        "Modulé par :"
    } else {
        "Fais glisser une source sur ce bouton, ou clique sur la source puis tourne le bouton."
    };
    ui.weak(hint);
    if cx.state.armed.is_some() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, route) in dest
            .into_iter()
            .flat_map(|d| links::onto(routes, d))
            .take(4)
        {
            let source = name(route.source.value());
            let text = format!("{source} {} ×", signed_percent(route.amount.value()));
            let remove = ui.button(text).on_hover_text("Retirer cette liaison");
            remove.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("Retirer {source}"))
            });
            if remove.clicked() {
                links::remove(routes, cx.setter, i);
            }
        }
    });
}

pub fn signed_percent(amount: f32) -> String {
    format!("{:+.0} %", amount * 100.0).replace('-', "−")
}
