//! Modes de déformation d'un oscillateur : ils changent la phase de lecture de la table, pas la table elle-même.

use nice_plug::prelude::Enum;

use crate::dsp::Wavetable;

/// Rapport de fréquence de la synchro à fond, en octaves.
const SYNC_OCTAVES: f32 = 4.0;
/// Pente maximale du bend à fond, en octaves.
const BEND_OCTAVES: f32 = 3.0;
/// Écart de phase de la FM à fond, en cycles, pour un modulateur d'amplitude 1.
const FM_CYCLES: f32 = 1.0;
/// Part de l'octave occupée par le fondu entre deux niveaux de table.
const FADE: f32 = 0.25;

/// Les `id` sont enregistrés dans les projets : ne jamais les renommer.
#[derive(Enum, Clone, Copy, Debug, PartialEq)]
pub enum WarpMode {
    #[id = "off"]
    #[name = "Aucune"]
    Off,
    /// L'onde est lue plus vite et repart de zéro à chaque période de la note.
    #[id = "sync"]
    #[name = "Sync"]
    Sync,
    /// Resserre l'onde vers le milieu de la période.
    #[id = "bend_plus"]
    #[name = "Bend +"]
    BendPlus,
    /// Resserre l'onde vers les bords de la période.
    #[id = "bend_minus"]
    #[name = "Bend -"]
    BendMinus,
    /// Modulation de phase par l'oscillateur suivant, avant son réglage de niveau.
    #[id = "fm"]
    #[name = "FM"]
    Fm,
}

#[derive(Clone, Copy)]
pub struct Warp {
    mode: WarpMode,
    /// Sync : rapport de fréquence. Bend : pente au milieu de la période. FM : écart de phase en cycles.
    depth: f32,
}

impl Warp {
    #[cfg(test)]
    pub const OFF: Self = Self {
        mode: WarpMode::Off,
        depth: 0.0,
    };

    /// `amount` de 0 à 1. À construire une fois par échantillon et non par voix : l'exponentielle est coûteuse.
    pub fn new(mode: WarpMode, amount: f32) -> Self {
        let depth = match mode {
            WarpMode::Off => 0.0,
            WarpMode::Sync => (amount * SYNC_OCTAVES).exp2(),
            WarpMode::BendPlus => (amount * BEND_OCTAVES).exp2(),
            WarpMode::BendMinus => (-amount * BEND_OCTAVES).exp2(),
            WarpMode::Fm => amount * FM_CYCLES,
        };
        Self { mode, depth }
    }

    pub fn is_fm(self) -> bool {
        self.mode == WarpMode::Fm
    }

    /// Phase lue après déformation, pour le dessin : sans les protections contre le repliement de `read`.
    pub fn phase(self, phase: f32, modulator: f32) -> f32 {
        match self.mode {
            WarpMode::Off => phase,
            WarpMode::Sync => wrap(phase * self.depth),
            WarpMode::BendPlus | WarpMode::BendMinus => bend(phase, self.depth).0,
            WarpMode::Fm => wrap(phase + self.depth * modulator),
        }
    }

    /// Lit la table à `phase` après déformation. `level` est le niveau sans déformation, `inc` est en cycles par
    /// échantillon, sous 0,5. `modulator` contient les deux dernières valeurs de l'oscillateur suivant, la plus récente
    /// d'abord.
    // Sans `inline(always)`, l'appel par voix d'unisson coûte jusqu'à un tiers du rendu.
    #[inline(always)]
    pub fn read(
        self,
        table: &Wavetable,
        position: f32,
        level: usize,
        inc: f32,
        phase: f32,
        modulator: [f32; 2],
    ) -> f32 {
        // Lue plus vite qu'un demi-cycle par échantillon, même la fondamentale se replierait.
        let fastest = || 0.5 / inc;
        match self.mode {
            WarpMode::Off => table.sample(position, level, phase),
            WarpMode::Sync => {
                let ratio = self.depth.min(fastest());
                let read = |phase: f32| banded(table, position, inc * ratio, phase);
                let out = read(wrap(phase * ratio));
                match poly_blep(phase, inc) {
                    0.0 => out,
                    blep => out + 0.5 * (read(0.0) - read(wrap(ratio))) * blep,
                }
            }
            WarpMode::BendPlus | WarpMode::BendMinus => {
                let (phase, slope) = bend(phase, self.depth.clamp(2.0 * inc, fastest()));
                banded(table, position, inc * slope, phase)
            }
            // shortcut: un indice élevé dans l'aigu se replie, à suréchantillonner si cela s'entend.
            WarpMode::Fm => {
                let inc = (inc + self.depth * (modulator[0] - modulator[1])).abs();
                banded(
                    table,
                    position,
                    inc,
                    wrap(phase + self.depth * modulator[0]),
                )
            }
        }
    }
}

/// Partie fractionnaire, dans [0, 1]. `fract` et `rem_euclid` appellent une fonction de la libm sur x86-64 de base.
fn wrap(x: f32) -> f32 {
    let r = x - x as i32 as f32;
    if r < 0.0 { r + 1.0 } else { r }
}

/// Phase déformée et pente locale. La pente vaut `k` au milieu de la période et `1/k` aux bords, sans cassure.
fn bend(phase: f32, k: f32) -> (f32, f32) {
    let half = |u: f32| {
        let r = 1.0 / (u + (1.0 - u) * k);
        (0.5 * u * r, k * r * r)
    };
    if phase < 0.5 {
        half(2.0 * phase)
    } else {
        let (y, slope) = half(2.0 - 2.0 * phase);
        (1.0 - y, slope)
    }
}

/// Lecture dont la richesse suit la vitesse locale `inc`. La vitesse change en continu et un saut de niveau s'entendrait :
/// un fondu relie deux niveaux au début de chaque octave, le reste ne lit qu'un niveau.
fn banded(table: &Wavetable, position: f32, inc: f32, phase: f32) -> f32 {
    let harmonics = (0.5 / inc.max(f32::MIN_POSITIVE)).clamp(1.0, 1024.0);
    // `log2` coûterait trop cher par voix : l'exposant du flottant donne le niveau, la mantisse la place dans l'octave.
    let bits = harmonics.to_bits();
    let high = (bits >> 23) as usize - 127;
    let octave = f32::from_bits(bits & 0x007F_FFFF | 0x3F80_0000) - 1.0;
    let b = table.sample(position, high, phase);
    if octave >= FADE || high == 0 {
        return b;
    }
    let a = table.sample(position, high - 1, phase);
    a + (b - a) * octave / FADE
}

/// Correction polynomiale d'un saut de hauteur 2 au passage de la phase par zéro.
fn poly_blep(phase: f32, inc: f32) -> f32 {
    if phase < inc {
        let x = phase / inc;
        2.0 * x - x * x - 1.0
    } else if phase > 1.0 - inc {
        let x = (phase - 1.0) / inc;
        2.0 * x + x * x + 1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;

    static TABLE: LazyLock<Wavetable> = LazyLock::new(Wavetable::new);
    const MODES: [WarpMode; 5] = [
        WarpMode::Off,
        WarpMode::Sync,
        WarpMode::BendPlus,
        WarpMode::BendMinus,
        WarpMode::Fm,
    ];
    const SINE: f32 = 0.0;
    const SAW: f32 = 2.0 / 3.0;
    const LEN: usize = 48_000;

    /// `cycles` périodes en `LEN` échantillons, modulées par un sinus de `modulator` périodes.
    fn render(warp: Warp, position: f32, cycles: usize, modulator: usize) -> Vec<f32> {
        render_start(warp, position, cycles, modulator, LEN)
    }

    /// Les `len` premiers échantillons de `render`.
    fn render_start(
        warp: Warp,
        position: f32,
        cycles: usize,
        modulator: usize,
        len: usize,
    ) -> Vec<f32> {
        let phase = |cycles: usize, i: usize| ((cycles * i) % LEN) as f32 / LEN as f32;
        let sine = |i: usize| (std::f32::consts::TAU * phase(modulator, i)).sin();
        (0..len)
            .map(|i| {
                let modulator = [sine(i), sine(i + LEN - 1)];
                let inc = cycles as f32 / LEN as f32;
                let level = Wavetable::mip_level(inc);
                warp.read(&TABLE, position, level, inc, phase(cycles, i), modulator)
            })
            .collect()
    }

    /// Amplitude de la composante qui fait `cycles` périodes en `LEN` échantillons.
    fn magnitude(x: &[f32], cycles: usize) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, s) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * ((cycles * i) % LEN) as f64 / LEN as f64;
            re += f64::from(*s) * a.cos();
            im += f64::from(*s) * a.sin();
        }
        (2.0 * re.hypot(im) / LEN as f64) as f32
    }

    #[test]
    fn a_zero_un_sinus_reste_intact() {
        for mode in MODES {
            let x = render(Warp::new(mode, 0.0), SINE, 440, 440);
            assert!((magnitude(&x, 440) - 1.0).abs() < 0.001, "{mode:?}");
            assert!(magnitude(&x, 880) < 0.001, "{mode:?}");
        }
    }

    #[test]
    fn la_synchro_multiplie_la_frequence() {
        // Un quart de course : une octave, donc un rapport entier et aucun saut.
        let warp = Warp::new(WarpMode::Sync, 0.25);
        let x = render(warp, SINE, 440, 0);
        assert!((magnitude(&x, 880) - 1.0).abs() < 0.001);
        assert!(magnitude(&x, 440) < 0.001);
    }

    #[test]
    fn la_synchro_garde_la_note_et_limite_le_repliement() {
        // Rapport 2,25 : saut maximal d'un sinus. Les harmoniques de 3520 Hz au-delà de la 6e se replient.
        let warp = Warp::new(WarpMode::Sync, 2.25f32.log2() / SYNC_OCTAVES);
        let x = render(warp, SINE, 3520, 0);
        assert!(magnitude(&x, 3520) > 0.1);
        let naive: Vec<f32> = (0..LEN)
            .map(|i| {
                let phase = ((3520 * i) % LEN) as f32 / LEN as f32;
                let inc = 2.25 * 3520.0 / LEN as f32;
                banded(&TABLE, SINE, inc, (phase * 2.25).fract())
            })
            .collect();
        // Repliées entre 5 et 20 kHz. La 7e, collée à Nyquist, l'est à peine de moitié.
        for h in 8..13 {
            let alias = LEN - h * 3520;
            let (with, without) = (magnitude(&x, alias), magnitude(&naive, alias));
            assert!(with < 0.5 * without, "h{h} : {with} contre {without}");
        }
    }

    #[test]
    fn le_bend_est_croissant_continu_et_sa_pente_est_juste() {
        for k in [0.125, 0.5, 1.0, 2.0, 8.0] {
            assert_eq!(bend(0.0, k).0, 0.0);
            assert!((bend(0.5, k).0 - 0.5).abs() < 1e-6);
            let mut previous = 0.0;
            for i in 1..=1000 {
                let (y, _) = bend(i as f32 / 1000.0, k);
                let (_, slope) = bend((i as f32 - 0.5) / 1000.0, k);
                assert!(y > previous);
                assert!(((y - previous) * 1000.0 - slope).abs() < 0.02 * slope);
                previous = y;
            }
            assert!((previous - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn le_bend_enrichit_un_sinus_sans_changer_la_note() {
        for mode in [WarpMode::BendPlus, WarpMode::BendMinus] {
            let x = render(Warp::new(mode, 0.7), SINE, 440, 0);
            assert!(magnitude(&x, 440) > 0.3, "{mode:?}");
            assert!(magnitude(&x, 880) > 0.1, "{mode:?}");
            assert!(magnitude(&x, 660) < 0.001, "{mode:?}");
        }
    }

    #[test]
    fn la_fm_cree_les_bandes_laterales_attendues() {
        // Indice 0,2 pi : J0 = 0,904 et J1 = 0,299.
        let warp = Warp::new(WarpMode::Fm, 0.1);
        let x = render(warp, SINE, 440, 1320);
        assert!((magnitude(&x, 440) - 0.904).abs() < 0.005);
        assert!((magnitude(&x, 1760) - 0.299).abs() < 0.005);
        assert!((magnitude(&x, 880) - 0.299).abs() < 0.005);
    }

    #[test]
    fn reglages_extremes_sans_valeur_infinie() {
        for mode in MODES {
            for amount in [0.0, 0.33, 1.0] {
                for (position, cycles) in [(SAW, 1), (1.0, 8), (SAW, 12_544), (1.0, 23_999)] {
                    let x = render_start(Warp::new(mode, amount), position, cycles, 23_999, 4800);
                    assert!(x.iter().all(|s| s.abs() < 4.0), "{mode:?} {amount}");
                }
            }
        }
    }
}
