//! Filtre d'état variable stéréo à 12 dB par octave, en intégration trapézoïdale. Écrit d'après les équations publiées
//! par Andrew Simper (Cytomic, « Solving the continuous SVF equations using trapezoidal integration »).

use std::f32::consts::PI;

use nice_plug::prelude::Enum;

use crate::effects::flush;

#[derive(Enum, Clone, Copy, PartialEq, Debug)]
pub enum FilterType {
    // Identifiants enregistrés dans les projets : ne jamais les changer.
    #[id = "off"]
    #[name = "Désactivé"]
    Off,
    #[id = "low"]
    #[name = "Passe-bas"]
    Low,
    #[id = "band"]
    #[name = "Passe-bande"]
    Band,
    #[id = "high"]
    #[name = "Passe-haut"]
    High,
}

/// Amortissement 1/Q : de 1,41 (réponse plate) à 0,0625 (+24 dB à la coupure), jamais nul.
fn damping(resonance: f32) -> f32 {
    (0.5 - 4.5 * resonance.clamp(0.0, 1.0)).exp2()
}

impl FilterType {
    /// Gain à la fréquence `hz`, pour le dessin. Celui du filtre analogique : l'écart ne se voit que près de Nyquist.
    pub fn gain(self, cutoff: f32, resonance: f32, hz: f32) -> f32 {
        let w = hz / cutoff;
        let band = damping(resonance) * w;
        let out = match self {
            Self::Off => return 1.0,
            Self::Low => 1.0,
            Self::Band => band,
            Self::High => w * w,
        };
        out / (1.0 - w * w).hypot(band)
    }
}

/// Coefficients d'un filtre, communs à toutes les sources qui le partagent.
#[derive(Clone, Copy)]
pub struct Coeffs {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl Coeffs {
    /// `cutoff` en cycles par échantillon, `resonance` de 0 à 1.
    pub fn new(cutoff: f32, resonance: f32) -> Self {
        // À 0,5 la tangente est infinie.
        let g = (PI * cutoff.clamp(1e-4, 0.49)).tan();
        let k = damping(resonance);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { k, a1, a2, a3 }
    }
}

/// Mémoire du filtre, par canal.
#[derive(Clone, Copy, Default)]
pub struct Filter {
    state: [[f32; 2]; 2],
}

impl Filter {
    pub fn process(&mut self, kind: FilterType, coeffs: &Coeffs, x: [f32; 2]) -> [f32; 2] {
        if kind == FilterType::Off {
            return x;
        }
        let Coeffs { k, a1, a2, a3 } = *coeffs;
        let mut out = [0.0; 2];
        for ((x, out), [s1, s2]) in x.into_iter().zip(&mut out).zip(&mut self.state) {
            let v3 = x - *s2;
            let band = a1 * *s1 + a2 * v3;
            let low = *s2 + a2 * *s1 + a3 * v3;
            *s1 = flush(2.0 * band - *s1);
            *s2 = flush(2.0 * low - *s2);
            *out = match kind {
                FilterType::Off => x,
                FilterType::Low => low,
                FilterType::Band => k * band,
                FilterType::High => x - k * band - low,
            };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gain en dB à la fréquence `f`, coupure `fc`, en cycles par échantillon.
    fn gain_db(kind: FilterType, fc: f32, resonance: f32, f: f32) -> f32 {
        let mut filter = Filter::default();
        let power: f32 = (0..20_000)
            .map(|i| (std::f64::consts::TAU * f64::from(f) * f64::from(i)).sin() as f32)
            .map(|x| filter.process(kind, &Coeffs::new(fc, resonance), [x, x])[1])
            .skip(10_000)
            .map(|y| y * y)
            .sum();
        10.0 * (power / 5_000.0).log10()
    }

    #[test]
    fn chaque_type_laisse_passer_sa_bande() {
        use FilterType::*;
        let fc = 0.02;
        assert!(gain_db(Low, fc, 0.0, 0.002).abs() < 0.1);
        assert!((gain_db(Low, fc, 0.0, fc) + 3.0).abs() < 0.2);
        // Deux octaves au-dessus : 12 dB par octave.
        assert!((gain_db(Low, fc, 0.0, 0.08) + 24.0).abs() < 1.5);
        assert!(gain_db(High, fc, 0.0, 0.2).abs() < 0.1);
        assert!((gain_db(High, fc, 0.0, 0.005) + 24.0).abs() < 1.5);
        assert!(gain_db(Band, fc, 0.5, fc).abs() < 0.1);
        assert!(gain_db(Band, fc, 0.5, 0.002) < -20.0);
        assert!(gain_db(Band, fc, 0.5, 0.2) < -20.0);
        assert!(gain_db(Off, fc, 1.0, fc).abs() < 0.1);
    }

    #[test]
    fn le_gain_dessine_est_celui_du_son() {
        use FilterType::*;
        for kind in [Off, Low, Band, High] {
            for (resonance, f) in [(0.0, 0.002), (0.5, 0.01), (1.0, 0.009), (0.3, 0.04)] {
                let drawn = 20.0 * kind.gain(0.01, resonance, f).log10();
                let heard = gain_db(kind, 0.01, resonance, f);
                assert!((drawn - heard).abs() < 0.5, "{kind:?} {drawn} {heard}");
            }
        }
    }

    #[test]
    fn la_resonance_renforce_la_coupure() {
        assert!((gain_db(FilterType::Low, 0.02, 1.0, 0.02) - 24.0).abs() < 1.0);
    }

    #[test]
    fn la_memoire_retombe_a_zero_sans_nombre_denormal() {
        let mut f = Filter::default();
        f.process(FilterType::Low, &Coeffs::new(0.01, 0.5), [1.0; 2]);
        for _ in 0..100_000 {
            let y = f.process(FilterType::Low, &Coeffs::new(0.01, 0.5), [0.0; 2]);
            assert!(!y[0].is_subnormal() && !f.state[0][0].is_subnormal());
        }
        assert_eq!(f.state, [[0.0; 2]; 2]);
    }

    #[test]
    fn stable_aux_extremes_meme_en_mouvement() {
        for kind in [FilterType::Low, FilterType::Band, FilterType::High] {
            let mut f = Filter::default();
            for i in 0..100_000 {
                let cutoff = if i / 7 % 2 == 0 { 0.0 } else { 10.0 };
                let x = if i / 50 % 2 == 0 { 1.0 } else { -1.0 };
                let y = f.process(kind, &Coeffs::new(cutoff, 1.0), [x, -x]);
                assert!(y.iter().all(|y| y.abs() < 100.0), "{kind:?} {y:?}");
            }
        }
    }
}
