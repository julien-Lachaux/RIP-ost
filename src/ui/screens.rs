//! Écrans de l'enveloppe et du LFO affichés, communs aux vues Voix et Modulation.

use egui::{
    CursorIcon, EventFilter, Id, Key, Pos2, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo,
    vec2,
};
use nice_plug::prelude::*;

use super::Cx;
use super::controls::{focus_ring, screen, set};
use super::waves;
use crate::modulation::lfo::{GRID, Shape};
use crate::modulation::params::EnvParams;
use crate::params::SynthParams;
use crate::theme;

/// Repère des tracés, étiré à la taille de l'écran.
pub const DISPLAY: [f32; 2] = [418.0, 90.0];
/// Pas des flèches haut et bas dans un dessin de LFO, sur une amplitude de -1 à 1.
pub const KEY_STEP: f32 = 0.05;

/// Point de la souris dans le repère de `DISPLAY`, tant que le bouton est enfoncé sur l'écran.
fn pointer(response: &Response) -> Option<[f32; 2]> {
    let pos = response
        .is_pointer_button_down_on()
        .then(|| response.interact_pointer_pos())??;
    let at = (pos - response.rect.min) / response.rect.size();
    Some([at.x * DISPLAY[0], at.y * DISPLAY[1]])
}

/// Passage du repère de `DISPLAY` à l'écran.
fn placed(rect: Rect) -> impl Fn([f32; 2]) -> Pos2 {
    let scale = rect.size() / vec2(DISPLAY[0], DISPLAY[1]);
    move |[x, y]| rect.min + vec2(x, y) * scale
}

/// Courbe de l'enveloppe `state.modulation.env`, avec ses trois points à glisser.
pub fn envelope(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let setter = cx.setter;
    let state = &mut cx.state.modulation;
    let env = adsr(cx.params, state.env);
    // Les boutons rotatifs font la même chose au clavier : ni focus ni nom pour cette courbe.
    let response = ui.interact(rect, Id::unique("écran de l'enveloppe"), Sense::DRAG);
    let values = env.map(|param| param.unmodulated_normalized_value());
    if let Some(at) = pointer(&response) {
        let start = response.drag_started() || ui.input(|i| i.pointer.primary_pressed());
        if start {
            state.handle = nearest(values, at);
            for &i in HANDLES[state.handle] {
                setter.begin_set_parameter(env[i]);
            }
        }
        let new = drag(values, state.handle, at);
        for &i in HANDLES[state.handle] {
            if new[i] != values[i] {
                setter.set_parameter_normalized(env[i], new[i]);
            }
        }
    }
    if response.drag_stopped() {
        for &i in HANDLES[state.handle] {
            setter.end_set_parameter(env[i]);
        }
    }

    let theme = theme::current();
    let (painter, place) = (screen(ui, rect), placed(rect));
    let curve: Vec<Pos2> = outline(values).into_iter().map(&place).collect();
    waves::fill(&painter, &curve, place([0.0, FLOOR]).y, theme.acc);
    painter.line(curve, Stroke::new(3.0, theme.line));
    for handle in handles(values) {
        let stroke = Stroke::new(2.5, theme.line);
        painter.circle(place(handle), 5.5, theme.dsp, stroke);
    }
    response.on_hover_cursor(CursorIcon::Grab);
}

/// Courbe du LFO `state.modulation.lfo`. Le crayon, ou les flèches, la transforment en dessin.
pub fn lfo(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let setter = cx.setter;
    let state = &mut cx.state.modulation;
    let lfo = state.lfo;
    let drawings = &cx.params.modulation.drawings;
    let shape = &cx.params.modulation.lfos[lfo].shape;
    let id = Id::unique("écran du LFO");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let label = format!("Dessin du LFO {}, flèches pour le retoucher", lfo + 1);
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
    const MIDDLE: f32 = DISPLAY[1] / 2.0;
    const HEIGHT: f32 = 37.0;
    // Une forme intégrée devient le point de départ du dessin.
    let start = || {
        if shape.value() != Shape::Drawn {
            drawings.trace(lfo, shape.value());
            set(setter, shape, Shape::Drawn);
        }
    };
    if let Some([x, y]) = pointer(&response) {
        let at = [x / DISPLAY[0], (MIDDLE - y) / HEIGHT];
        if state.pencil.is_none() {
            response.request_focus();
            start();
        }
        drawings.paint(lfo, state.pencil.unwrap_or(at), at);
        state.pencil = Some(at);
        state.cell = (at[0].clamp(0.0, 1.0) * GRID as f32).round() as usize;
    } else {
        state.pencil = None;
    }

    let theme = theme::current();
    let (painter, place) = (screen(ui, rect), placed(rect));
    if response.has_focus() {
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        let presses = |key| ui.input(|i| i.num_presses(key));
        state.cell = (state.cell + presses(Key::ArrowRight))
            .saturating_sub(presses(Key::ArrowLeft))
            .min(GRID);
        let steps = presses(Key::ArrowUp) as f32 - presses(Key::ArrowDown) as f32;
        let x = state.cell as f32 / GRID as f32;
        if steps != 0.0 {
            start();
            let y = drawings.value(lfo, Shape::Drawn, x) + steps * KEY_STEP;
            drawings.paint(lfo, [x, y], [x, y]);
        }
        let x = place([x * DISPLAY[0], 0.0]).x;
        let stroke = Stroke::new(3.0, theme.lit);
        painter.vline(x, rect.y_range(), stroke);
    }

    let grid = Stroke::new(1.0, theme.grid);
    for quarter in 1..4 {
        let x = place([DISPLAY[0] * quarter as f32 / 4.0, 0.0]).x;
        painter.vline(x, rect.y_range(), grid);
    }
    painter.hline(rect.x_range(), rect.center().y, grid);
    const STEPS: usize = 4 * GRID;
    let curve = (0..=STEPS).map(|i| {
        let x = i as f32 / STEPS as f32;
        let y = drawings.value(lfo, shape.value(), x);
        place([x * DISPLAY[0], MIDDLE - y * HEIGHT])
    });
    painter.line(curve.collect(), Stroke::new(3.0, theme.line));
    focus_ring(ui, &response);
}

/// Attaque, déclin, maintien et relâchement de l'enveloppe `i` : ampli, filtres, 2 ou 3.
pub fn adsr(p: &SynthParams, i: usize) -> [&FloatParam; 4] {
    let env: &EnvParams = match i {
        0 => &p.env,
        1 => &p.filter_env,
        2 => &p.modulation.env2,
        _ => &p.modulation.env3,
    };
    [&env.attack, &env.decay, &env.sustain, &env.release]
}

/// Réglages que chaque point de l'enveloppe déplace.
const HANDLES: [&[usize]; 3] = [&[0], &[1, 2], &[3]];
const LEFT: f32 = 10.0;
/// Largeur d'une durée au maximum, puis du palier de maintien.
const SEGMENT: f32 = 122.0;
const PLATEAU: f32 = 32.0;
/// Ordonnées de 100 % et de 0.
const PEAK: f32 = 12.0;
const FLOOR: f32 = 80.0;

/// Points d'attaque, de déclin et de relâchement, d'après les valeurs normalisées.
pub fn handles([attack, decay, sustain, release]: [f32; 4]) -> [[f32; 2]; 3] {
    let a = LEFT + attack * SEGMENT;
    let d = a + decay * SEGMENT;
    let r = d + PLATEAU + release * SEGMENT;
    [[a, PEAK], [d, FLOOR - sustain * (FLOOR - PEAK)], [r, FLOOR]]
}

fn nearest(values: [f32; 4], [x, y]: [f32; 2]) -> usize {
    let distance = |[hx, hy]: [f32; 2]| (hx - x).hypot(hy - y);
    let handles = handles(values).map(distance);
    (0..3)
        .min_by(|&i, &j| handles[i].total_cmp(&handles[j]))
        .unwrap_or(0)
}

/// Valeurs normalisées après avoir amené un point sous la souris.
fn drag(mut values: [f32; 4], handle: usize, [x, y]: [f32; 2]) -> [f32; 4] {
    let [[a, _], [d, _], _] = handles(values);
    let length = |from: f32| ((x - from) / SEGMENT).clamp(0.0, 1.0);
    match handle {
        0 => values[0] = length(LEFT),
        1 => {
            values[1] = length(a);
            values[2] = ((FLOOR - y) / (FLOOR - PEAK)).clamp(0.0, 1.0);
        }
        _ => values[3] = length(d + PLATEAU),
    }
    values
}

/// Tracé de l'enveloppe. Les descentes sont exponentielles, comme dans le moteur.
fn outline(values: [f32; 4]) -> Vec<[f32; 2]> {
    let [a, d, r] = handles(values);
    let fall = |from: [f32; 2], to: [f32; 2]| {
        (0..=16).map(move |i| {
            let t = i as f32 / 16.0;
            let left = ((-5.0 * t).exp() - (-5.0f32).exp()) / (1.0 - (-5.0f32).exp());
            [
                from[0] + (to[0] - from[0]) * t,
                to[1] + (from[1] - to[1]) * left,
            ]
        })
    };
    let mut points = vec![[LEFT, FLOOR]];
    points.extend(fall(a, d));
    points.extend(fall([d[0] + PLATEAU, d[1]], r));
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amener_un_point_quelque_part_l_y_place() {
        let values = [0.2, 0.3, 0.5, 0.4];
        for i in 0..3 {
            let at = handles(values)[i];
            assert_eq!(nearest(values, at), i);
            let target = [at[0] + 10.0, if i == 1 { at[1] - 10.0 } else { at[1] }];
            let moved = handles(drag(values, i, target))[i];
            assert!((moved[0] - target[0]).abs() < 1e-3 && (moved[1] - target[1]).abs() < 1e-3);
            // Hors du cadre, les valeurs restent dans leurs bornes.
            for far in [[-1e4, -1e4], [1e4, 1e4]] {
                let new = drag(values, i, far);
                assert!(new.iter().all(|v| (0.0..=1.0).contains(v)), "{new:?}");
            }
        }
        // Toutes les durées au maximum tiennent dans l'afficheur.
        assert!(handles([1.0; 4])[2][0] <= DISPLAY[0]);
        assert!(outline([0.0; 4]).iter().flatten().all(|v| v.is_finite()));
    }
}
