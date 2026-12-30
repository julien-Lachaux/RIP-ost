//! Table d'un oscillateur en perspective, pour les vues Voix et Tables.

use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, vec2};

use crate::dsp::OSCS;
use crate::params::SynthParams;
use crate::theme;
use crate::warp::Warp;

/// Dessine `slices` tranches de la table de l'oscillateur `o`, de l'arrière vers l'avant, chacune cachant celles de
/// derrière, puis la tranche jouée à `position`, plus épaisse. `widths` donne ces deux épaisseurs.
pub fn stack(
    painter: &Painter,
    rect: Rect,
    params: &SynthParams,
    o: usize,
    position: f32,
    slices: usize,
    widths: [f32; 2],
) {
    let theme = theme::current();
    let osc = &params.osc[o];
    let on = osc.on.value();
    let table = osc.wavetable.shown();
    let warp = Warp::new(osc.warp.value(), osc.warp_amount.value());
    // La FM vient de l'oscillateur suivant, dessiné à la même hauteur.
    let next = &params.osc[(o + 1) % OSCS];
    let modulator = warp.is_fm().then(|| next.wavetable.shown());
    let (width, height) = (rect.width(), rect.height());
    let (margin, amplitude, shift) = (0.09 * height, 0.17 * height, 0.2 * width);
    let points = if width > 100.0 { 96 } else { 28 };
    let slice = |t: f32| -> Vec<Pos2> {
        let base = height - margin - amplitude - (height - 2.0 * (margin + amplitude)) * t;
        (0..=points)
            .map(|i| {
                let x = i as f32 / points as f32;
                let phase = x.min(0.9999);
                let m = modulator
                    .as_ref()
                    .map_or(0.0, |t| t.sample(next.position.value(), 0, phase));
                let y = table.sample(t, 0, warp.phase(phase, m)).clamp(-1.2, 1.2);
                let x = margin + shift * t + (width - 2.0 * margin - shift) * x;
                rect.min + vec2(x, base - amplitude * y)
            })
            .collect()
    };
    for i in 0..slices {
        let line = slice(1.0 - i as f32 / (slices - 1) as f32);
        fill(painter, &line, rect.bottom(), theme.dsp);
        let color = if on {
            theme.stripe(i, slices)
        } else {
            theme.trk
        };
        painter.add(Shape::line(line, Stroke::new(widths[0], color)));
    }
    let color = if on { theme.line } else { theme.mut_ };
    painter.add(Shape::line(slice(position), Stroke::new(widths[1], color)));
}

/// Remplit entre une courbe, donnée de gauche à droite, et la hauteur `base`.
pub fn fill(painter: &Painter, line: &[Pos2], base: f32, color: Color32) {
    let mut mesh = Mesh::default();
    for (i, &p) in line.iter().enumerate() {
        mesh.colored_vertex(p, color);
        mesh.colored_vertex(Pos2::new(p.x, base), color);
        if i > 0 {
            let v = 2 * i as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use egui::{RawInput, pos2};

    use super::*;

    #[test]
    fn les_tranches_tiennent_dans_leur_cadre_et_montent_avec_la_position() {
        let p = SynthParams::default();
        for size in [vec2(524.0, 174.0), vec2(64.0, 48.0)] {
            let rect = Rect::from_min_size(pos2(20.0, 30.0), size);
            let current = |position: f32| {
                let ctx = egui::Context::default();
                let mut output = ctx.run_ui(RawInput::default(), |ui| {
                    stack(ui.painter(), rect, &p, 0, position, 7, [1.0, 3.0]);
                });
                output.textures_delta.clear();
                let lines = output.shapes.iter().filter_map(|s| match &s.shape {
                    Shape::Path(path) if !path.closed => Some(path.points.clone()),
                    _ => None,
                });
                let lines: Vec<_> = lines.collect();
                assert_eq!(lines.len(), 8, "sept tranches et celle qui joue");
                for point in lines.iter().flatten() {
                    assert!(rect.contains(*point), "{point} hors de {rect}");
                }
                lines[7][0].y
            };
            assert!(current(1.0) < current(0.0));
        }
    }
}
