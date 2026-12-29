//! Vue Réglages : galerie des thèmes.

use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, TextWrapMode, Ui, Vec2, WidgetInfo, WidgetText, pos2, vec2,
};

use crate::theme::{self, THEMES, Theme};

const COLUMNS: usize = 4;
const GAP: f32 = 12.0;

#[derive(Default)]
pub struct State {
    /// Échec du dernier enregistrement du thème.
    error: Option<String>,
}

pub fn show(ui: &mut Ui, state: &mut State) {
    ui.horizontal(|ui| {
        ui.heading("Thème");
        ui.weak(theme::current().name);
    });
    if let Some(error) = &state.error {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!("Ce choix ne sera pas gardé à la prochaine ouverture : {error}"),
        );
    }
    if let Some(index) = gallery(ui, theme::current()) {
        state.error = theme::select(index).err();
        ui.ctx().request_repaint();
    }
}

/// Une carte par thème, sur toute la place restante. Rend l'indice du thème choisi.
fn gallery(ui: &mut Ui, current: &Theme) -> Option<usize> {
    let rows = THEMES.len().div_ceil(COLUMNS);
    let space = ui.available_rect_before_wrap();
    let size = vec2(
        (space.width() - GAP * (COLUMNS + 1) as f32) / COLUMNS as f32,
        (space.height() - GAP * (rows + 1) as f32) / rows as f32,
    )
    .max(vec2(120.0, 90.0));
    let mut chosen = None;
    for (i, theme) in THEMES.iter().enumerate() {
        let cell = vec2((i % COLUMNS) as f32, (i / COLUMNS) as f32);
        // La marge laisse la place du contour de focus.
        let min = space.min + Vec2::splat(GAP) + cell * (size + Vec2::splat(GAP));
        let selected = theme.key == current.key;
        if card(ui, Rect::from_min_size(min, size), theme, selected).clicked() {
            chosen = Some(i);
        }
    }
    chosen
}

fn card(ui: &mut Ui, rect: Rect, theme: &Theme, selected: bool) -> Response {
    ui.allocate_rect(rect, Sense::hover());
    // Identifiant fixe : le focus reste sur la carte quand un message apparaît au-dessus.
    let response = ui.interact(rect, Id::new(("theme", theme.key)), Sense::click());
    response.widget_info(|| {
        let label = format!("{}, {}", theme.name, theme.credit);
        WidgetInfo::selected(Role::RadioButton, true, selected, label)
    });
    let ink = ui.visuals().strong_text_color();
    let painter = ui.painter();
    let radius = CornerRadius::same(8);
    painter.rect_filled(rect, radius, theme.bg);
    if selected {
        painter.rect_stroke(rect, radius, Stroke::new(3.0, ink), StrokeKind::Outside);
    }
    // Le contour de focus est détaché de la carte, pour ne pas ressembler à celui du thème choisi.
    if response.has_focus() {
        let around = rect.expand(5.0);
        painter.rect_stroke(
            around,
            CornerRadius::same(12),
            Stroke::new(2.0, ink),
            StrokeKind::Inside,
        );
    } else if response.hovered() && !selected {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, ink), StrokeKind::Outside);
    }

    let inner = rect.shrink(8.0);
    let text = |text: &str, size, color, bottom: f32, width| {
        let galley = WidgetText::from(text).into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            width,
            FontId::proportional(size),
        );
        let at = Align2::LEFT_BOTTOM.anchor_size(pos2(inner.left(), bottom), galley.size());
        painter.galley_with_override_text_color(at.min, galley, color);
    };
    text(
        theme.credit,
        13.0,
        theme.mut_,
        inner.bottom(),
        inner.width(),
    );
    let name_bottom = inner.bottom() - 19.0;
    text(
        theme.name,
        15.0,
        theme.ink,
        name_bottom,
        inner.width() - 24.0,
    );
    if selected {
        let at = pos2(inner.right() - 16.0, name_bottom - 16.0);
        let tick = [(1.5, 7.5), (5.5, 11.5), (14.0, 2.0)].map(|(x, y)| at + vec2(x, y));
        painter.add(Shape::line(tick.to_vec(), Stroke::new(2.5, theme.ink)));
    }
    let preview = Rect::from_min_max(inner.min, pos2(inner.right(), name_bottom - 24.0));
    draw_preview(&painter.with_clip_rect(preview), preview, theme);
    response
}

/// Aperçu : un afficheur avec deux ondes, et deux boutons rotatifs.
fn draw_preview(painter: &egui::Painter, rect: Rect, theme: &Theme) {
    painter.rect_filled(rect, CornerRadius::same(5), theme.pan);
    let screen = Rect::from_min_max(
        rect.min + Vec2::splat(8.0),
        pos2(rect.left() + 0.58 * rect.width(), rect.bottom() - 8.0),
    );
    painter.rect_filled(screen, CornerRadius::same(4), theme.dsp);
    let line = |wave: fn(f32) -> f32, color: Color32, width: f32| {
        let points = (0..=64).map(|i| {
            let x = i as f32 / 64.0;
            screen.lerp_inside(vec2(0.05 + 0.9 * x, 0.5 - 0.32 * wave(x)))
        });
        painter.add(Shape::line(points.collect(), Stroke::new(width, color)));
    };
    line(|_| 0.0, theme.grid, 1.0);
    line(|x| 1.0 - 2.0 * (2.0 * x).fract(), theme.da, 2.5);
    line(|x| (x * 2.0 * std::f32::consts::TAU).sin(), theme.db, 2.5);
    for (x, color, modulated) in [(0.7, theme.a, true), (0.89, theme.b, false)] {
        let center = pos2(rect.left() + x * rect.width(), rect.center().y);
        arc(
            painter,
            center,
            15.0,
            0.0..=1.0,
            Stroke::new(3.5, theme.trk),
        );
        arc(painter, center, 15.0, 0.0..=0.6, Stroke::new(3.5, color));
        if modulated {
            let stroke = Stroke::new(2.5, theme.modulation);
            arc(painter, center, 19.0, 0.6..=0.85, stroke);
        }
        painter.circle_filled(center, 10.5, theme.cap);
    }
}

/// Arc d'un bouton rotatif : 270° de course, de 0 à 1.
fn arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    range: std::ops::RangeInclusive<f32>,
    stroke: Stroke,
) {
    let points = (0..=32).map(|i| {
        let turn = egui::lerp(range.clone(), i as f32 / 32.0);
        let angle = (turn * 270.0 - 225.0).to_radians();
        center + radius * Vec2::angled(angle)
    });
    painter.add(Shape::line(points.collect(), stroke));
}

#[cfg(test)]
mod tests {
    use egui::{Event, Key, Modifiers, PointerButton, RawInput};

    use super::*;

    /// Une image de la galerie. Rend le thème choisi et la zone dessinée.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> (Option<usize>, Rect) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1248.0, 598.0))),
            events,
            ..Default::default()
        };
        let mut result = (None, Rect::NOTHING);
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
        for (at, expected) in [((0.1, 0.1), 0), ((0.4, 0.5), 5), ((0.9, 0.9), 11)] {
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

    #[test]
    fn la_galerie_tient_dans_la_vue() {
        let ctx = egui::Context::default();
        let drawn = frame(&ctx, vec![]).1;
        assert!(
            drawn.width() <= 1248.0 && drawn.height() <= 598.0,
            "{drawn:?}"
        );
    }
}
