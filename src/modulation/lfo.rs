//! LFO : formes intégrées ou dessinées, vitesse libre ou synchronisée au tempo.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use nice_plug::params::persist::PersistentField;
use nice_plug::prelude::Enum;

use super::LFOS;

/// Forme d'un cycle, de -1 à 1.
#[derive(Enum, Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    #[id = "sine"]
    #[name = "Sinus"]
    Sine,
    #[id = "triangle"]
    #[name = "Triangle"]
    Triangle,
    #[id = "saw_up"]
    #[name = "Rampe montante"]
    SawUp,
    #[id = "saw_down"]
    #[name = "Rampe descendante"]
    SawDown,
    #[id = "square"]
    #[name = "Carré"]
    Square,
    #[id = "drawn"]
    #[name = "Dessin"]
    Drawn,
}

/// Durée d'un cycle. Les fractions sont celles d'une ronde : 1/4 vaut une noire.
#[derive(Enum, Clone, Copy, Debug, PartialEq)]
pub enum Sync {
    #[id = "free"]
    #[name = "Libre (Hz)"]
    Free,
    #[id = "8_1"]
    #[name = "8/1"]
    Whole8,
    #[id = "4_1"]
    #[name = "4/1"]
    Whole4,
    #[id = "2_1"]
    #[name = "2/1"]
    Whole2,
    #[id = "1_1"]
    #[name = "1/1"]
    Whole,
    #[id = "1_2"]
    #[name = "1/2"]
    Half,
    #[id = "1_4d"]
    #[name = "1/4 pointé"]
    QuarterDotted,
    #[id = "1_4"]
    #[name = "1/4"]
    Quarter,
    #[id = "1_4t"]
    #[name = "1/4 triolet"]
    QuarterTriplet,
    #[id = "1_8d"]
    #[name = "1/8 pointé"]
    EighthDotted,
    #[id = "1_8"]
    #[name = "1/8"]
    Eighth,
    #[id = "1_8t"]
    #[name = "1/8 triolet"]
    EighthTriplet,
    #[id = "1_16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "1_32"]
    #[name = "1/32"]
    ThirtySecond,
}

impl Sync {
    /// Noires par cycle, `None` en vitesse libre.
    pub fn beats(self) -> Option<f64> {
        Some(match self {
            Self::Free => return None,
            Self::Whole8 => 32.0,
            Self::Whole4 => 16.0,
            Self::Whole2 => 8.0,
            Self::Whole => 4.0,
            Self::Half => 2.0,
            Self::QuarterDotted => 1.5,
            Self::Quarter => 1.0,
            Self::QuarterTriplet => 2.0 / 3.0,
            Self::EighthDotted => 0.75,
            Self::Eighth => 0.5,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::Sixteenth => 0.25,
            Self::ThirtySecond => 0.125,
        })
    }
}

#[derive(Clone, Copy)]
pub struct Lfo {
    pub shape: Shape,
    pub sync: Sync,
    pub hz: f32,
    /// Repart de zéro à chaque note ; sinon toutes les voix partagent la même phase, calée sur le morceau.
    pub retrigger: bool,
}

/// `[x, y, courbure]` : x de 0 à 1 dans le cycle, y et courbure de -1 à 1. La courbure s'applique au segment qui part
/// du point.
pub type Point = [f32; 3];

/// Cases d'un dessin fait à la souris, un point à chaque bord.
const GRID: usize = 64;
const MAX_POINTS: usize = GRID + 1;
const TABLE_LEN: usize = 256;

/// Formes dessinées, partagées entre l'interface et le thread audio. Celui-ci ne lit que les tables atomiques, donc
/// sans verrou ; une lecture pendant un dessin mélange un instant l'ancienne et la nouvelle forme.
#[derive(Clone)]
pub struct Drawings(Arc<Shared>);

struct Shared {
    points: Mutex<Vec<Vec<Point>>>,
    tables: [[AtomicU32; TABLE_LEN + 1]; LFOS],
}

impl Default for Drawings {
    fn default() -> Self {
        let new = Self(Arc::new(Shared {
            points: Mutex::new(vec![Vec::new(); LFOS]),
            tables: [const { [const { AtomicU32::new(0) }; TABLE_LEN + 1] }; LFOS],
        }));
        for lfo in 0..LFOS {
            new.draw(
                lfo,
                vec![[0.0, -1.0, 0.0], [0.5, 1.0, 0.0], [1.0, -1.0, 0.0]],
            );
        }
        new
    }
}

impl Drawings {
    /// Remplace un dessin. Un dessin invalide est refusé (`false`) : il peut venir d'un preset téléchargé.
    pub fn draw(&self, lfo: usize, points: Vec<Point>) -> bool {
        let valid = lfo < LFOS
            && (1..=MAX_POINTS).contains(&points.len())
            && points.iter().all(|[x, y, c]| {
                (0.0..=1.0).contains(x) && (-1.0..=1.0).contains(y) && (-1.0..=1.0).contains(c)
            })
            && points.is_sorted_by(|a, b| a[0] <= b[0]);
        if !valid {
            return false;
        }
        for (i, cell) in self.0.tables[lfo].iter().enumerate() {
            let y = interpolate(&points, i as f32 / TABLE_LEN as f32);
            cell.store(y.to_bits(), Relaxed);
        }
        self.0.points.lock().unwrap_or_else(|e| e.into_inner())[lfo] = points;
        true
    }

    /// Copie une forme dans le dessin, pour la retoucher. À appeler au début d'un geste.
    #[cfg_attr(not(test), expect(dead_code))]
    pub fn trace(&self, lfo: usize, shape: Shape) {
        self.draw(lfo, self.grid(lfo, shape));
    }

    /// Trait de crayon entre deux positions `[x, y]`, x de 0 à 1 et y de -1 à 1. Ce qui dépasse est ramené au bord.
    #[cfg_attr(not(test), expect(dead_code))]
    pub fn paint(&self, lfo: usize, from: [f32; 2], to: [f32; 2]) {
        let cell = |x: f32| (x.clamp(0.0, 1.0) * GRID as f32).round() as usize;
        let ((a, y0), (b, y1)) = ((cell(from[0]), from[1]), (cell(to[0]), to[1]));
        let mut points = self.grid(lfo, Shape::Drawn);
        for (i, point) in points
            .iter_mut()
            .enumerate()
            .take(a.max(b) + 1)
            .skip(a.min(b))
        {
            let t = if a == b {
                1.0
            } else {
                (i as f32 - a as f32) / (b as f32 - a as f32)
            };
            point[1] = (y0 + (y1 - y0) * t).clamp(-1.0, 1.0);
        }
        self.draw(lfo, points);
    }

    fn grid(&self, lfo: usize, shape: Shape) -> Vec<Point> {
        let x = |i: usize| i as f32 / GRID as f32;
        (0..=GRID)
            .map(|i| [x(i), self.value(lfo, shape, x(i)).clamp(-1.0, 1.0), 0.0])
            .collect()
    }

    fn sample(&self, lfo: usize, phase: f32) -> f32 {
        let x = phase * TABLE_LEN as f32;
        let i = (x as usize).min(TABLE_LEN - 1);
        let read = |i: usize| f32::from_bits(self.0.tables[lfo][i].load(Relaxed));
        read(i) + (read(i + 1) - read(i)) * (x - i as f32)
    }

    /// `phase` dans [0, 1].
    pub fn value(&self, lfo: usize, shape: Shape, phase: f32) -> f32 {
        match shape {
            Shape::Sine => (std::f32::consts::TAU * phase).sin(),
            Shape::Triangle => 1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(),
            Shape::SawUp => 2.0 * phase - 1.0,
            Shape::SawDown => 1.0 - 2.0 * phase,
            Shape::Square if phase < 0.5 => 1.0,
            Shape::Square => -1.0,
            Shape::Drawn => self.sample(lfo, phase),
        }
    }
}

/// Enregistrement dans le projet de l'hôte.
impl PersistentField<'_, Vec<Vec<Point>>> for Drawings {
    fn set(&self, drawings: Vec<Vec<Point>>) {
        for (lfo, points) in drawings.into_iter().enumerate().take(LFOS) {
            self.draw(lfo, points);
        }
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&Vec<Vec<Point>>) -> R,
    {
        f(&self.0.points.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// `points` : non vide, trié par x.
fn interpolate(points: &[Point], x: f32) -> f32 {
    let next = points.partition_point(|p| p[0] <= x);
    if next == 0 {
        return points[0][1];
    }
    let [x0, y0, curve] = points[next - 1];
    let Some([x1, y1, _]) = points.get(next) else {
        return y0;
    };
    let t = (x - x0) / (x1 - x0);
    let k = curve * 8.0;
    let t = if k.abs() < 1e-3 {
        t
    } else {
        (k * t).exp_m1() / k.exp_m1()
    };
    y0 + (y1 - y0) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formes_integrees() {
        let d = Drawings::default();
        for (shape, expected) in [
            (Shape::Sine, [0.0, 1.0, 0.0, -1.0]),
            (Shape::Triangle, [0.0, 1.0, 0.0, -1.0]),
            (Shape::SawUp, [-1.0, -0.5, 0.0, 0.5]),
            (Shape::SawDown, [1.0, 0.5, 0.0, -0.5]),
            (Shape::Square, [1.0, 1.0, -1.0, -1.0]),
            (Shape::Drawn, [-1.0, 0.0, 1.0, 0.0]),
        ] {
            for (i, want) in expected.into_iter().enumerate() {
                let got = d.value(0, shape, i as f32 / 4.0);
                assert!((got - want).abs() < 1e-5, "{shape:?} {i} : {got}");
            }
            assert!(d.value(0, shape, 1.0).abs() <= 1.0);
        }
    }

    #[test]
    fn le_dessin_suit_ses_points_et_sa_courbure() {
        let d = Drawings::default();
        // Saut vertical à 0,5 puis palier.
        assert!(d.draw(1, vec![[0.0, -1.0, 1.0], [0.5, 1.0, 0.0], [0.5, 0.25, 0.0]]));
        assert!(d.value(1, Shape::Drawn, 0.25) < -0.9, "départ lent");
        assert!((d.value(1, Shape::Drawn, 0.75) - 0.25).abs() < 1e-6);
        // Les autres LFO gardent leur dessin.
        assert!((d.value(0, Shape::Drawn, 0.5) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn un_dessin_invalide_est_refuse() {
        let d = Drawings::default();
        for bad in [
            vec![],
            vec![[0.0, 0.0, 0.0]; MAX_POINTS + 1],
            vec![[0.5, 0.0, 0.0], [0.2, 0.0, 0.0]],
            vec![[0.0, f32::NAN, 0.0]],
            vec![[0.0, 1.5, 0.0]],
            vec![[f32::INFINITY, 0.0, 0.0]],
        ] {
            assert!(!d.draw(0, bad));
        }
        assert!(!d.draw(LFOS, vec![[0.0; 3]]));
        assert_eq!(d.value(0, Shape::Drawn, 0.5), 1.0);
    }

    #[test]
    fn un_trait_de_crayon_ne_change_que_ses_cases() {
        let d = Drawings::default();
        let at = |x| d.value(0, Shape::Drawn, x);
        let close = |x, want: f32| assert!((at(x) - want).abs() < 1e-5, "{x} : {}", at(x));
        d.trace(0, Shape::Square);
        close(0.25, 1.0);
        close(0.75, -1.0);

        // De droite à gauche, comme de gauche à droite.
        for (from, to) in [([0.25, 0.0], [0.5, -1.0]), ([0.5, -1.0], [0.25, 0.0])] {
            d.trace(0, Shape::Square);
            d.paint(0, from, to);
            close(0.25, 0.0);
            close(0.375, -0.5);
            close(0.5, -1.0);
            close(0.125, 1.0);
            close(0.75, -1.0);
        }
        // Un clic, puis un trait qui sort du cadre.
        d.paint(0, [0.125, 0.3], [0.125, 0.3]);
        close(0.125, 0.3);
        close(0.0625, 1.0);
        d.paint(0, [0.75, 5.0], [9.0, 5.0]);
        close(0.75, 1.0);
        close(1.0, 1.0);
        // Position illisible : le dessin reste.
        d.paint(0, [0.125, f32::NAN], [0.125, f32::NAN]);
        close(0.125, 0.3);
    }

    #[test]
    fn les_dessins_survivent_a_l_enregistrement() {
        let (a, b) = (Drawings::default(), Drawings::default());
        assert!(a.draw(2, vec![[0.0, 0.5, 0.0]]));
        b.set(a.map(Clone::clone));
        assert_eq!(b.value(2, Shape::Drawn, 0.3), 0.5);
    }
}
