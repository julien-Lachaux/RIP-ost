//! Tracés de la vue Voix, sans dépendance à egui : points dans un carré de côté 1, `y` vers le bas comme à l'écran.

use std::sync::LazyLock;

use crate::dsp::{SubWave, Wavetable};
use crate::filter::FilterType;
use crate::noise::{Generator, NoiseKind, NoisePatch, NoiseVoice, Sample};
use crate::wavetables::richest;

pub type Point = [f32; 2];

/// Bornes de l'axe des fréquences, en hertz.
const LOW_HZ: f32 = 20.0;
const HIGH_HZ: f32 = 20_000.0;
/// Part de la hauteur qui représente 20 dB.
const DECADE: f32 = 0.306;

/// Place d'une fréquence sur l'axe horizontal, logarithmique.
pub fn hz_to_x(hz: f32) -> f32 {
    (hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln()
}

pub fn x_to_hz(x: f32) -> f32 {
    LOW_HZ * (HIGH_HZ / LOW_HZ).powf(x.clamp(0.0, 1.0))
}

/// Hauteur de la réponse du filtre à une fréquence : 0,5 pour 0 dB. Peut sortir du carré.
pub fn filter_y(kind: FilterType, cutoff: f32, resonance: f32, hz: f32) -> f32 {
    0.5 - DECADE * kind.gain(cutoff, resonance, hz).max(1e-6).log10()
}

/// Réponse du filtre, en `points` + 1 points. Les hauteurs sont bornées juste hors du carré.
pub fn filter(kind: FilterType, cutoff: f32, resonance: f32, points: usize) -> Vec<Point> {
    (0..=points)
        .map(|i| {
            let x = i as f32 / points as f32;
            let y = filter_y(kind, cutoff, resonance, x_to_hz(x));
            [x, y.clamp(0.02, 1.03)]
        })
        .collect()
}

/// Deux périodes du sub à partir de sa phase de départ.
pub fn sub(wave: SubWave, phase: f32, points: usize) -> Vec<Point> {
    static TABLE: LazyLock<Wavetable> = LazyLock::new(|| richest(&Wavetable::new()));
    (0..=points)
        .map(|i| {
            let x = i as f32 / points as f32;
            let y = wave.sample(&TABLE, 0, (2.0 * x + phase).fract());
            [x, 0.5 - 0.39 * y]
        })
        .collect()
}

/// Cadre de l'affichage des trames, en points de la maquette.
const STACK: Point = [292.0, 118.0];
/// Trames dessinées en perspective, quelle que soit la longueur de la table.
pub const STACKED: usize = 18;

/// Une période à `position` de la table, à sa place dans la perspective : la première trame en bas à gauche.
/// `read` rend l'onde à une phase de 0 à 1.
pub fn frame(position: f32, read: impl Fn(f32) -> f32) -> Vec<Point> {
    const POINTS: usize = 96;
    (0..=POINTS)
        .map(|i| {
            let phase = i as f32 / POINTS as f32;
            let y = read(phase.min(0.9999)).clamp(-1.2, 1.2);
            [
                (12.0 + 78.0 * position + 190.0 * phase) / STACK[0],
                (92.0 - 66.0 * position - 20.0 * y) / STACK[1],
            ]
        })
        .collect()
}

/// Barres d'aperçu d'un bruit ou d'un sample.
pub const BARS: usize = 96;

/// Crête de chaque tranche du son, la plus haute ramenée à 1.
pub fn bars(frames: &[[f32; 2]]) -> [f32; BARS] {
    let len = frames.len();
    let mut bars: [f32; BARS] = std::array::from_fn(|i| {
        let start = (i * len / BARS).min(len);
        // Au moins un échantillon par barre, même pour un son très court.
        let end = ((i + 1) * len / BARS).max(start + 1).min(len);
        frames[start..end]
            .iter()
            .flatten()
            .fold(0.0, |max, s| s.abs().max(max))
    });
    let top = bars.iter().fold(0.0f32, |max, b| b.max(max));
    if top > 0.0 {
        bars = bars.map(|b| b / top);
    }
    bars
}

/// Barres d'un bruit calculé : un dixième de seconde du même générateur que le son. Vide pour un sample.
pub fn noise(kind: NoiseKind) -> [f32; BARS] {
    let mut generator = Generator::new(48_000.0);
    let patch = NoisePatch {
        kind,
        semis: 0.0,
        track: false,
        start: 0.0,
        repeat: false,
    };
    let sample = Sample::default();
    let mut voice = NoiseVoice::new(&patch, &sample);
    let sound: Vec<_> = (0..4_800)
        .map(|_| voice.tick(&patch, &sample, &mut generator))
        .collect();
    bars(&sound)
}

/// Enveloppe avec délai, dessinée d'après la position des boutons, de 0 à 1 : une durée courte reste visible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    pub delay: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

/// Points à déplacer sur la courbe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    Delay,
    Attack,
    /// Horizontalement le déclin, verticalement le maintien.
    Decay,
    Release,
}

/// Proportions de la maquette, pour un cadre de 292 sur 62.
const FRAME: Point = [292.0, 62.0];
const LEFT: f32 = 10.0 / FRAME[0];
/// Largeur d'une durée à son maximum.
const SPAN: f32 = 63.0 / FRAME[0];
/// Largeur du palier de maintien.
const HOLD: f32 = 24.0 / FRAME[0];
const BASE: f32 = 56.0 / FRAME[1];
const HEIGHT: f32 = 48.0 / FRAME[1];

impl Envelope {
    pub fn handles(&self) -> [(Handle, Point); 4] {
        let start = LEFT + self.delay * SPAN;
        let top = start + self.attack * SPAN;
        let hold = top + self.decay * SPAN;
        let end = hold + HOLD + self.release * SPAN;
        [
            (Handle::Delay, [start, BASE]),
            (Handle::Attack, [top, BASE - HEIGHT]),
            (Handle::Decay, [hold, BASE - HEIGHT * self.sustain]),
            (Handle::Release, [end, BASE]),
        ]
    }

    pub fn curve(&self) -> Vec<Point> {
        const STEPS: usize = 16;
        let [(_, start), (_, top), (_, hold), (_, end)] = self.handles();
        let plateau = [hold[0] + HOLD, hold[1]];
        let mut points = vec![[LEFT, BASE], start, top];
        // Chute rapide puis lente, comme le son : courbe de Bézier dont le point de contrôle est déjà au niveau visé.
        let mut fall = |from: Point, to: Point| {
            let control = [from[0] + 0.25 * (to[0] - from[0]), to[1]];
            points.extend((1..=STEPS).map(|i| {
                let t = i as f32 / STEPS as f32;
                [0, 1].map(|c| {
                    let a = from[c] + (control[c] - from[c]) * t;
                    let b = control[c] + (to[c] - control[c]) * t;
                    a + (b - a) * t
                })
            }));
        };
        fall(top, hold);
        fall(plateau, end);
        points
    }

    /// Point le plus proche, le premier s'ils sont confondus.
    pub fn nearest(&self, at: Point) -> Handle {
        let distance = |p: Point| (0..2).map(|c| ((p[c] - at[c]) * FRAME[c]).powi(2)).sum();
        let mut best = (Handle::Delay, f32::INFINITY);
        for (handle, point) in self.handles() {
            let d: f32 = distance(point);
            if d < best.1 {
                best = (handle, d);
            }
        }
        best.0
    }

    /// Réglages après déplacement d'un point. Les autres durées ne changent pas.
    pub fn drag(mut self, handle: Handle, [x, y]: Point) -> Self {
        let [(_, start), (_, top), (_, hold), _] = self.handles();
        let time = |from: f32| ((x - from) / SPAN).clamp(0.0, 1.0);
        match handle {
            Handle::Delay => self.delay = time(LEFT),
            Handle::Attack => self.attack = time(start[0]),
            Handle::Decay => {
                self.decay = time(top[0]);
                self.sustain = ((BASE - y) / HEIGHT).clamp(0.0, 1.0);
            }
            Handle::Release => self.release = time(hold[0] + HOLD),
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENV: Envelope = Envelope {
        delay: 0.2,
        attack: 0.3,
        decay: 0.5,
        sustain: 0.6,
        release: 0.4,
    };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn l_axe_des_frequences_va_de_20_hz_a_20_khz() {
        assert!(close(hz_to_x(20.0), 0.0) && close(hz_to_x(20_000.0), 1.0));
        assert!(close(hz_to_x(x_to_hz(0.37)), 0.37));
        assert_eq!(x_to_hz(-1.0), 20.0);
    }

    #[test]
    fn la_courbe_du_filtre_suit_son_type() {
        let y =
            |kind, resonance, x: f32| filter(kind, 632.0, resonance, 100)[(x * 100.0) as usize][1];
        for (kind, low, high) in [
            (FilterType::Off, 0.5, 0.5),
            (FilterType::Low, 0.5, 1.03),
            (FilterType::Band, 0.91, 0.91),
            (FilterType::High, 1.03, 0.5),
        ] {
            assert!((y(kind, 0.0, 0.0) - low).abs() < 0.03, "{kind:?}");
            assert!((y(kind, 0.0, 1.0) - high).abs() < 0.03, "{kind:?}");
        }
        // +24 dB à la coupure.
        assert!((y(FilterType::Low, 1.0, 0.5) - (0.5 - 1.2 * DECADE)).abs() < 0.01);
    }

    #[test]
    fn le_sub_montre_deux_periodes_depuis_sa_phase() {
        let sine = sub(SubWave::Sine, 0.25, 100);
        assert!(close(sine[0][1], 0.11) && close(sine[25][1], 0.89));
        assert!(close(sine[50][1], 0.11));
        for wave in [
            SubWave::Triangle,
            SubWave::Saw,
            SubWave::Square,
            SubWave::Pulse,
        ] {
            let points = sub(wave, 0.0, 256);
            assert!(
                points.iter().all(|p| (0.0..=1.0).contains(&p[1])),
                "{wave:?}"
            );
        }
    }

    #[test]
    fn les_trames_tiennent_dans_leur_cadre() {
        for position in [0.0, 0.5, 1.0] {
            for level in [-1.0, 1.0] {
                let points = frame(position, |_| level);
                assert!(points.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
            }
        }
        assert!(frame(1.0, |_| 0.0)[0][1] < frame(0.0, |_| 0.0)[0][1]);
    }

    #[test]
    fn la_deformation_dessinee_est_celle_du_son() {
        use crate::warp::{Warp, WarpMode::*};
        let table = Wavetable::new();
        for mode in [Off, Sync, BendPlus, BendMinus, Fm] {
            let warp = Warp::new(mode, 0.4);
            for i in 1..50 {
                let phase = i as f32 / 50.0;
                let drawn = table.sample(0.0, 0, warp.phase(phase, 0.3));
                let heard = warp.read(&table, 0.0, 0, 1e-5, phase, [0.3; 2]);
                assert!((drawn - heard).abs() < 1e-3, "{mode:?} {phase}");
            }
        }
    }

    #[test]
    fn les_barres_gardent_les_cretes() {
        assert_eq!(bars(&[]), [0.0; BARS]);
        assert_eq!(bars(&[[0.0; 2]; 10]), [0.0; BARS]);
        // Plus court que le nombre de barres.
        assert_eq!(bars(&[[0.5, 0.0]; 3]), [1.0; BARS]);
        let mut sound = vec![[0.1, 0.0]; 9_600];
        sound[150] = [0.0, -0.4];
        let b = bars(&sound);
        assert_eq!(b[1], 1.0);
        assert!(close(b[0], 0.25) && close(b[95], 0.25));
    }

    #[test]
    fn chaque_bruit_a_son_apercu() {
        let rough = |kind| {
            let b = noise(kind);
            assert_eq!(b.iter().copied().fold(0.0, f32::max), 1.0);
            b.iter().sum::<f32>() / BARS as f32
        };
        assert!(rough(NoiseKind::White) > rough(NoiseKind::Pink));
        assert!(noise(NoiseKind::Brown) != noise(NoiseKind::Pink));
        assert_eq!(noise(NoiseKind::Sample), [0.0; BARS]);
    }

    #[test]
    fn deplacer_un_point_de_l_enveloppe_regle_sa_valeur() {
        for (handle, point) in ENV.handles() {
            assert_eq!(ENV.nearest(point), handle);
            // Un point relâché où il était ne change rien.
            let same = ENV.drag(handle, point);
            let values = |e: Envelope| [e.delay, e.attack, e.decay, e.sustain, e.release];
            assert!((0..5).all(|i| close(values(same)[i], values(ENV)[i])));
            // Hors du cadre, les réglages restent bornés.
            for far in [[-9.0, -9.0], [9.0, 9.0]] {
                let e = ENV.drag(handle, far);
                assert!(values(e).iter().all(|v| (0.0..=1.0).contains(v)));
            }
        }
        let e = ENV.drag(Handle::Decay, [0.5, BASE]);
        assert_eq!((e.sustain, e.attack, e.release), (0.0, 0.3, 0.4));
    }

    #[test]
    fn la_courbe_de_l_enveloppe_passe_par_ses_points_et_tient_dans_le_cadre() {
        let full = Envelope {
            delay: 1.0,
            attack: 1.0,
            decay: 1.0,
            sustain: 1.0,
            release: 1.0,
        };
        for env in [ENV, full] {
            let curve = env.curve();
            for (_, p) in env.handles() {
                assert!(curve.iter().any(|q| close(q[0], p[0]) && close(q[1], p[1])));
            }
            assert!(curve.is_sorted_by(|a, b| a[0] <= b[0] + 1e-6));
            assert!(curve.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        }
    }
}
