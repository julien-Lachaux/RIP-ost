//! Vue Réglages : un thème par drapeau, et l'animation des réglages modulés.

use egui::{
    Align2, FontFamily, FontId, Id, Rect, Response, Role, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo, vec2,
};

use super::controls::{Edge, STRONG, at_right, focus_ring, heading, panel_at, subtitle, tab};
use super::{Cx, logo};
use crate::theme::{self, Group, THEMES, Theme};

const COLUMNS: usize = 8;
const GAP: f32 = 8.0;
const CARD: f32 = 82.0;
/// Place du contour de focus autour des cartes.
const RING: f32 = 5.0;
const FLAG: Vec2 = vec2(84.0, 50.0);

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let rect = ui.max_rect();
    panel_at(ui, rect, Edge::Accent, |ui| {
        ui.horizontal(|ui| {
            heading(ui, "Thème", 26.0);
            subtitle(ui, theme::current().name);
            at_right(ui, |ui| {
                ui.weak("Animer les réglages modulés");
                let on = theme::animated();
                let response = tab(ui, on, if on { "Oui" } else { "Non" });
                response.widget_info(|| {
                    let label = "Animer les réglages modulés";
                    WidgetInfo::selected(Role::Button, true, on, label)
                });
                if response.clicked() {
                    keep(cx, "Ce choix", theme::animate(!on));
                }
            });
        });
        if let Some(index) = gallery(ui, theme::current()) {
            keep(cx, "Ce thème", theme::select(index));
            ui.ctx().request_repaint();
        }
    });
}

/// Annonce qu'une préférence n'a pas pu être enregistrée.
fn keep(cx: &mut Cx, what: &str, result: Result<(), String>) {
    cx.state.message = match result {
        Ok(()) => String::new(),
        Err(e) => format!("{what} ne sera pas gardé à la prochaine ouverture : {e}"),
    };
}

/// Une carte par drapeau, par groupe. Rend l'indice du thème choisi.
fn gallery(ui: &mut Ui, current: &Theme) -> Option<usize> {
    let mut chosen = None;
    ScrollArea::vertical().show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (group, title) in Group::ALL {
            subtitle(ui, title);
            let members = || THEMES.iter().enumerate().filter(|(_, t)| t.group == group);
            let rows = members().count().div_ceil(COLUMNS) as f32;
            let (_, area) = ui.allocate_space(vec2(
                ui.available_width(),
                rows * (CARD + GAP) - GAP + 2.0 * RING,
            ));
            let area = area.shrink(RING);
            let width = (area.width() + GAP) / COLUMNS as f32 - GAP;
            for (place, (i, theme)) in members().enumerate() {
                let cell = vec2((place % COLUMNS) as f32, (place / COLUMNS) as f32);
                let min = area.min + cell * vec2(width + GAP, CARD + GAP);
                let rect = Rect::from_min_size(min, vec2(width, CARD));
                if card(ui, rect, theme, theme.key == current.key).clicked() {
                    chosen = Some(i);
                }
            }
        }
    });
    chosen
}

fn card(ui: &mut Ui, rect: Rect, theme: &Theme, selected: bool) -> Response {
    // Identifiant fixe : le focus reste sur la carte quand un message apparaît au-dessus.
    let response = ui.interact(rect, Id::unique(("theme", theme.key)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, theme.name));
    let now = theme::current();
    let (fill, ink) = if selected {
        (now.ink, now.bg)
    } else {
        (now.dsp, now.ink)
    };
    let border = match (selected, response.hovered()) {
        (true, _) => now.ink,
        (_, true) => now.mut_,
        _ => now.cap,
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        4.0,
        fill,
        Stroke::new(2.0, border),
        StrokeKind::Inside,
    );
    let flag = Align2::CENTER_TOP.anchor_size(rect.center_top() + vec2(0.0, 6.0), FLAG);
    // Le bordeaux détache les bandes noires du fond de la carte, et le filet clair les détache du bordeaux.
    let band = Rect::from_x_y_ranges(rect.x_range(), rect.top()..=flag.bottom() + 4.0);
    painter.rect_filled(band.intersect(rect.shrink(2.0)), 0.0, theme::BEHIND_FLAGS);
    if !theme.flag(painter, flag) {
        painter.rect_filled(flag, 0.0, now.bg);
        sign(painter, flag.shrink(1.0), theme);
    }
    painter.rect_stroke(flag, 0.0, Stroke::new(1.0, now.mut_), StrokeKind::Outside);
    let font = FontId::new(15.0, FontFamily::Name(STRONG.into()));
    let at = rect.center_bottom() - vec2(0.0, 5.0);
    painter.text(at, Align2::CENTER_BOTTOM, theme.name, font, ink);
    focus_ring(ui, &response);
    response
}

/// Signe du logo, au milieu de `rect`. Il occupe 76 points de haut sur les 80 du logo, à partir de 2.
fn sign(painter: &egui::Painter, rect: Rect, theme: &Theme) {
    let scale = rect.height() / 76.0;
    let min = rect.center() - scale * vec2(38.0, 40.0);
    let whole = Rect::from_min_size(min, scale * vec2(226.0, 80.0));
    logo(painter, whole, theme::SIGN, theme);
}

#[cfg(test)]
mod tests {
    use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput};

    use super::*;

    /// Une image de la galerie. Rend le thème choisi et la zone dessinée.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> (Option<usize>, Rect) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1260.0, 536.0))),
            events,
            ..Default::default()
        };
        let mut result = (None, Rect::NOTHING);
        super::super::dress(ctx);
        let mut output = ctx.run_ui(input, |ui| {
            result = (gallery(ui, &THEMES[0]), ui.min_rect());
        });
        output.textures_delta.clear();
        result
    }

    fn key(key: Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn chaque_theme_se_choisit_au_clavier() {
        for confirm in [Key::Enter, Key::Space] {
            let ctx = egui::Context::default();
            frame(&ctx, vec![]);
            for expected in 0..THEMES.len() {
                assert_eq!(frame(&ctx, vec![key(Key::Tab, true)]).0, None);
                let chosen = frame(&ctx, vec![key(confirm, true)]).0;
                assert_eq!(chosen, Some(expected));
                frame(&ctx, vec![key(confirm, false)]);
            }
        }
    }

    #[test]
    fn le_focus_reste_sur_la_carte_quand_un_message_apparait() {
        let ctx = egui::Context::default();
        let run = |message: bool, events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut chosen = None;
            let mut output = ctx.run_ui(input, |ui| {
                if message {
                    ui.label("Échec");
                }
                chosen = gallery(ui, &THEMES[0]);
            });
            output.textures_delta.clear();
            chosen
        };
        run(false, vec![]);
        for _ in 0..3 {
            run(false, vec![key(Key::Tab, true)]);
        }
        run(true, vec![]);
        assert_eq!(run(true, vec![key(Key::Enter, true)]), Some(2));
    }

    #[test]
    fn un_clic_choisit_la_carte_sous_la_souris() {
        let ctx = egui::Context::default();
        let drawn = frame(&ctx, vec![]).1;
        for (at, expected) in [((0.05, 0.12), 0), ((0.3, 0.12), 2), ((0.05, 0.4), 8)] {
            let pos = drawn.lerp_inside(vec2(at.0, at.1));
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(&ctx, vec![Event::PointerMoved(pos)]);
            frame(&ctx, vec![button(true)]);
            assert_eq!(frame(&ctx, vec![button(false)]).0, Some(expected));
        }
    }
}
