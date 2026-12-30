//! Cadre commun autour des vues : macros en haut, réglage en cours et sources de modulation en bas.

use egui::text::LayoutJob;
use egui::{
    Align2, Button, FontId, Label, LayerId, Order, Rect, Role, Sense, Ui, UiBuilder, WidgetInfo,
    vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{Edge, focus_ring, panel_at, subtitle};
use super::knob::Knob;
use crate::modulation::{Dest, Source, links};
use crate::theme;

const SOURCES: [Source; 14] = [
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
    Source::Macro1,
    Source::Macro2,
    Source::Macro3,
    Source::Macro4,
];
const MACROS: [Source; crate::modulation::MACROS] = [
    Source::Macro1,
    Source::Macro2,
    Source::Macro3,
    Source::Macro4,
];

/// Réglage affiché en bas à gauche : le dernier survolé, choisi au clavier ou changé.
pub struct Look {
    pub name: String,
    pub value: String,
    pub dest: Option<Dest>,
}

pub fn macros(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    const GAP: f32 = 8.0;
    let params = cx.params;
    let count = MACROS.len() as f32;
    let width = (rect.width() - GAP * (count - 1.0)) / count;
    for (i, source) in MACROS.into_iter().enumerate() {
        let min = rect.min + vec2(i as f32 * (width + GAP), 0.0);
        let block = Rect::from_min_size(min, vec2(width, rect.height()));
        panel_at(ui, block, Edge::Plain, |ui| {
            let (left, right) = ui.max_rect().split_left_right_at_x(block.left() + 84.0);
            // Le bouton et ses deux textes prennent toute la hauteur du bloc.
            let knob = left.with_min_y(block.top() + 4.0);
            ui.scope_builder(UiBuilder::new().max_rect(knob), |ui| {
                Knob::new(name(source), &params.modulation.macros[i].value).show(ui, cx);
            });
            let right = right.with_min_x(right.left() + 10.0);
            ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
                ui.add(Label::new(summary(cx, source)).truncate());
                let size = vec2(ui.available_width(), 28.0);
                chip(ui, cx, source, "Relier", size);
            });
        });
    }
}

/// Ce que fait une macro, en une ligne.
fn summary(cx: &Cx, source: Source) -> String {
    let routes = &cx.params.modulation.routes;
    let mut linked = links::used(routes).filter(|(_, r)| r.source.value() == source);
    match (linked.next(), linked.count()) {
        (None, _) => "Aucune liaison".into(),
        (Some((_, r)), 0) => {
            let dest = Dest::variants()[r.dest.value().to_index()];
            format!("{dest} {}", signed_percent(r.amount.value()))
        }
        (Some(_), more) => format!("{} liaisons", more + 1),
    }
}

pub fn sources(ui: &mut Ui, cx: &mut Cx) {
    const GAP: egui::Vec2 = vec2(14.0, 6.0);
    ui.spacing_mut().item_spacing = GAP;
    let width = (ui.available_width() - 7.0 * GAP.x) / 8.0;
    for row in SOURCES.chunks(8) {
        ui.horizontal(|ui| {
            for &source in row {
                let text = name(source).replace("Enveloppe", "Env");
                chip(ui, cx, source, &text, vec2(width, 38.0));
            }
        });
    }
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
    let (fill, ink) = match (armed, count) {
        (true, _) => (theme.ink, theme.bg),
        (false, 0) => (theme.ctl, theme.ink),
        _ => (theme.acc, theme.onk),
    };
    let button = Button::new(egui::RichText::new(text).color(ink))
        .fill(fill)
        .min_size(size)
        .sense(Sense::click_and_drag());
    let response = ui.add_sized(size, button);
    focus_ring(ui, &response);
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
        let galley = painter.layout_no_wrap(name(source).into(), font, theme.bg);
        let rect = Align2::LEFT_BOTTOM
            .anchor_size(at + vec2(10.0, -10.0), galley.size())
            .expand(4.0);
        painter.rect_filled(rect, 4.0, theme.ink);
        painter.galley(rect.min + vec2(4.0, 4.0), galley, theme.bg);
    }
    if response.clicked() {
        cx.state.armed = (!armed).then_some(source);
        cx.state.message.clear();
    }
}

/// Réglage en cours : son nom, sa valeur, ce qui le module, ou le dernier message.
pub fn current(ui: &mut Ui, cx: &mut Cx) {
    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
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
        "Tourne un bouton pour doser. Double-clic : retirer. Clique encore sur la source pour finir."
    } else if look.is_none() {
        "Survole un réglage pour voir sa valeur."
    } else if dest.is_none() {
        "Ce réglage ne se module pas."
    } else if linked.next().is_some() {
        "Modulé par"
    } else {
        "Pour le moduler, fais glisser une source d’en bas sur son bouton."
    };
    let font = FontId::proportional(14.0);
    let color = theme::current().mut_;
    let mut job = LayoutJob::simple(hint.into(), font, color, ui.available_width());
    job.wrap.max_rows = 3;
    ui.label(job).on_hover_text(hint);
    if cx.state.armed.is_some() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, route) in dest
            .into_iter()
            .flat_map(|d| links::onto(routes, d))
            .take(2)
        {
            let source = name(route.source.value());
            let short = source.replace("Enveloppe", "Env");
            let text = format!("{short} {} ×", signed_percent(route.amount.value()));
            let remove = ui.add(Button::new(text).min_size(vec2(0.0, 30.0)));
            focus_ring(ui, &remove);
            let remove = remove.on_hover_text("Retirer cette liaison");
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
