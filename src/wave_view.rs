//! Dessin de l'onde d'un oscillateur.

use egui::{
    CornerRadius, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
};

use crate::dsp::Wavetable;

const VIEW_HEIGHT: f32 = 56.0;

/// Onde de la table à cette position, avant les modulations et la déformation.
pub fn waveform(ui: &mut Ui, table: &Wavetable, position: f32) {
    let size = vec2(ui.available_width(), VIEW_HEIGHT);
    let (response, painter) = ui.allocate_painter(size, Sense::hover());
    describe(&response, Role::Image, "Forme de l'onde");
    let visuals = ui.visuals();
    let border = visuals.widgets.noninteractive.bg_stroke;
    painter.rect(
        response.rect,
        CornerRadius::ZERO,
        visuals.extreme_bg_color,
        border,
        StrokeKind::Inside,
    );
    painter.hline(response.rect.x_range(), response.rect.center().y, border);
    let points = response.rect.width().max(1.0) as usize;
    let wave = (0..=points).map(|i| {
        let phase = i as f32 / points as f32;
        (phase, table.sample(position, 0, phase))
    });
    curve(ui, &painter, response.rect, wave);
}

pub fn describe(response: &Response, role: Role, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(role, true, label));
}

/// `wave` donne des points `(phase, amplitude)`.
fn curve(ui: &Ui, painter: &Painter, rect: Rect, wave: impl Iterator<Item = (f32, f32)>) {
    // Une série de Fourier tronquée dépasse un peu 1 : la marge évite de couper ses crêtes.
    const MARGIN: f32 = 0.84;
    let scale = rect.height() / 2.0 * MARGIN;
    let points = wave
        .map(|(x, y)| {
            pos2(
                rect.left() + x * rect.width(),
                rect.center().y - y.clamp(-1.0 / MARGIN, 1.0 / MARGIN) * scale,
            )
        })
        .collect();
    let color = ui.visuals().strong_text_color();
    painter.line(points, Stroke::new(1.5, color));
}
