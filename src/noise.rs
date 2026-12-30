//! Sources de bruit : blanc, rose, brun ou sample de l'utilisateur. Aucune allocation pendant le jeu.

use std::f32::consts::TAU;

use nice_plug::prelude::Enum;

#[derive(Enum, Clone, Copy, PartialEq, Debug)]
pub enum NoiseKind {
    // Identifiants enregistrés dans les projets : ne jamais les changer.
    #[id = "white"]
    #[name = "Blanc"]
    White,
    #[id = "pink"]
    #[name = "Rose"]
    Pink,
    #[id = "brown"]
    #[name = "Brun"]
    Brown,
    #[id = "sample"]
    #[name = "Sample"]
    Sample,
}

/// Son stéréo chargé par l'utilisateur. Vide par défaut, donc muet.
#[derive(Default)]
pub struct Sample {
    pub frames: Vec<[f32; 2]>,
    /// Fréquence d'échantillonnage du fichier, en hertz.
    pub rate: f32,
}

/// Fondu entre la fin et le début d'une boucle, en secondes.
const LOOP_FADE: f64 = 0.01;
/// Touche qui joue le sample à sa hauteur d'origine quand il suit le clavier (do central).
const ROOT_KEY: f64 = 60.0;

impl Sample {
    /// Durée du fondu et longueur de la boucle, en échantillons du fichier.
    fn loop_len(&self) -> (f64, f64) {
        let fade = (f64::from(self.rate) * LOOP_FADE) as usize;
        let fade = fade.min(self.frames.len() / 2);
        (fade as f64, (self.frames.len() - fade) as f64)
    }

    // shortcut: interpolation linéaire, un sample monté de plus d'une octave se replie, à filtrer si cela s'entend.
    fn read(&self, pos: f64) -> [f32; 2] {
        let i = pos as usize;
        let at = |i: usize| self.frames.get(i).copied().unwrap_or_default();
        let (a, b, t) = (at(i), at(i.saturating_add(1)), pos.fract() as f32);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
}

/// Réglages constants entre deux événements. Hauteur, début, boucle et suivi ne concernent que les samples.
#[derive(Clone, Copy)]
pub struct NoisePatch {
    pub kind: NoiseKind,
    pub semis: f32,
    /// La hauteur suit la touche jouée et le pitch bend.
    pub track: bool,
    /// De 0 à 1.
    pub start: f32,
    pub repeat: bool,
}

/// Le bruit rose est une somme de bruits filtrés dont les coupures montent de deux octaves en deux octaves.
const POLES: usize = 6;
const PINK_HZ: [f32; POLES] = [16.0, 64.0, 256.0, 1_024.0, 4_096.0, 16_384.0];
const BROWN_HZ: f32 = 20.0;

/// Filtre passe-bas à un pôle dont le gain garde la puissance du bruit blanc.
#[derive(Clone, Copy)]
struct Pole {
    a: f32,
    gain: f32,
}

impl Pole {
    fn new(hz: f32, sample_rate: f32) -> Self {
        let a = 1.0 - (-TAU * hz / sample_rate).exp();
        Self {
            a,
            gain: ((2.0 - a) / a).sqrt(),
        }
    }

    fn tick(self, state: &mut f32, white: f32) -> f32 {
        *state += self.a * (white - *state);
        *state * self.gain
    }
}

/// Générateur commun à toutes les voix : elles tirent chacune des valeurs différentes.
pub struct Generator {
    seed: u32,
    pink: [Pole; POLES],
    brown: Pole,
}

impl Generator {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            seed: 0x9E37_79B9,
            pink: PINK_HZ.map(|hz| Pole::new(hz, sample_rate)),
            brown: Pole::new(BROWN_HZ, sample_rate),
        }
    }

    /// Bruit blanc par xorshift, de -1 à 1.
    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as i32 as f32 / i32::MAX as f32
    }
}

/// État d'une source de bruit dans une voix.
#[derive(Clone, Copy)]
pub struct NoiseVoice {
    /// En `f64` : en `f32`, la fraction se perd après quelques minutes de son.
    pos: f64,
    inc: f64,
    /// La boucle est déjà revenue au début.
    wrapped: bool,
    poles: [f32; POLES],
}

impl NoiseVoice {
    pub fn new(p: &NoisePatch, sample: &Sample) -> Self {
        Self {
            pos: f64::from(p.start.clamp(0.0, 1.0)) * sample.frames.len() as f64,
            inc: 0.0,
            wrapped: false,
            poles: [0.0; POLES],
        }
    }

    /// `pitch` en demi-tons MIDI et `bend` en demi-tons ne comptent que si le sample suit le clavier.
    pub fn tune(
        &mut self,
        p: &NoisePatch,
        sample: &Sample,
        pitch: f64,
        bend: f32,
        modulation: f32,
        sample_rate: f32,
    ) {
        let track = if p.track {
            pitch - ROOT_KEY + f64::from(bend)
        } else {
            0.0
        };
        let semis = f64::from(p.semis + modulation) + track;
        self.inc = f64::from(sample.rate / sample_rate) * (semis / 12.0).exp2();
    }

    pub fn tick(&mut self, p: &NoisePatch, sample: &Sample, generator: &mut Generator) -> [f32; 2] {
        let mono = match p.kind {
            NoiseKind::White => generator.white(),
            NoiseKind::Pink => {
                let mut sum = 0.0;
                for (i, state) in self.poles.iter_mut().enumerate() {
                    let white = generator.white();
                    sum += generator.pink[i].tick(state, white);
                }
                sum / (POLES as f32).sqrt()
            }
            NoiseKind::Brown => {
                let white = generator.white();
                generator.brown.tick(&mut self.poles[0], white)
            }
            NoiseKind::Sample => return self.play(p, sample),
        };
        [mono; 2]
    }

    /// Le sample peut être remplacé pendant la note : la position est vérifiée à chaque lecture.
    fn play(&mut self, p: &NoisePatch, sample: &Sample) -> [f32; 2] {
        let len = sample.frames.len() as f64;
        if len == 0.0 {
            return [0.0; 2];
        }
        let mut out;
        if p.repeat {
            let (fade, end) = sample.loop_len();
            if self.pos >= end {
                self.pos %= end;
                self.wrapped = true;
            }
            out = sample.read(self.pos);
            if self.wrapped && self.pos < fade {
                let t = (self.pos / fade) as f32;
                let tail = sample.read(end + self.pos);
                for (x, tail) in out.iter_mut().zip(tail) {
                    *x = *x * t.sqrt() + tail * (1.0 - t).sqrt();
                }
            }
        } else {
            out = sample.read(self.pos);
        }
        // Une note tenue après la fin du sample n'avance plus.
        self.pos = (self.pos + self.inc).min(len + self.inc.min(len));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    const PATCH: NoisePatch = NoisePatch {
        kind: NoiseKind::Sample,
        semis: 0.0,
        track: false,
        start: 0.0,
        repeat: false,
    };

    fn sine(hz: f32, rate: f32, len: usize) -> Sample {
        let frames = (0..len)
            .map(|i| (std::f64::consts::TAU * f64::from(hz / rate) * i as f64).sin() as f32)
            .map(|x| [x, -x])
            .collect();
        Sample { frames, rate }
    }

    fn render(p: &NoisePatch, sample: &Sample, pitch: f64, n: usize) -> Vec<[f32; 2]> {
        let mut g = Generator::new(SR);
        let mut v = NoiseVoice::new(p, sample);
        v.tune(p, sample, pitch, 0.0, 0.0, SR);
        (0..n).map(|_| v.tick(p, sample, &mut g)).collect()
    }

    /// Fréquence d'après les passages par zéro vers le haut.
    fn hz(x: &[[f32; 2]]) -> f32 {
        let ups = x.windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0);
        ups.count() as f32 * SR / x.len() as f32
    }

    /// Puissance moyenne autour de `f`, en dB.
    fn band_db(x: &[f32], f: f32) -> f32 {
        let power = |f: f32| {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, s) in x.iter().enumerate() {
                let (sin, cos) = (std::f64::consts::TAU * f64::from(f / SR) * i as f64
                    % std::f64::consts::TAU)
                    .sin_cos();
                re += f64::from(*s) * cos;
                im += f64::from(*s) * sin;
            }
            re * re + im * im
        };
        let mean = (0..60)
            .map(|k| power(f * (0.9 + 0.2 * k as f32 / 60.0)))
            .sum::<f64>()
            / 60.0;
        10.0 * mean.log10() as f32
    }

    #[test]
    fn chaque_couleur_a_sa_pente_et_la_meme_puissance() {
        for (kind, slope) in [
            (NoiseKind::White, 0.0),
            (NoiseKind::Pink, -3.0),
            (NoiseKind::Brown, -6.0),
        ] {
            let p = NoisePatch { kind, ..PATCH };
            let x: Vec<f32> = render(&p, &Sample::default(), 60.0, 2 * SR as usize)
                .iter()
                .map(|x| x[0])
                .collect();
            // Cinq octaves de 200 à 6400 Hz.
            let measured = (band_db(&x, 6_400.0) - band_db(&x, 200.0)) / 5.0;
            assert!((measured - slope).abs() < 0.7, "{kind:?} : {measured} dB");
            let rms = (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt();
            assert!((rms - 1.0 / 3f32.sqrt()).abs() < 0.12, "{kind:?} : {rms}");
        }
    }

    #[test]
    fn le_sample_joue_juste_quelle_que_soit_sa_frequence() {
        for rate in [22_050.0, 44_100.0, 96_000.0] {
            let s = sine(440.0, rate, 2 * rate as usize);
            let x = render(&PATCH, &s, 72.0, SR as usize);
            assert!((hz(&x) - 440.0).abs() <= 1.0, "sans suivi du clavier");
            assert_eq!(x[100][0], -x[100][1], "stéréo gardée");
            let track = NoisePatch {
                track: true,
                ..PATCH
            };
            assert!((hz(&render(&track, &s, 72.0, SR as usize / 2)) - 880.0).abs() <= 2.0);
            let low = NoisePatch {
                semis: -12.0,
                ..PATCH
            };
            assert!((hz(&render(&low, &s, 72.0, SR as usize)) - 220.0).abs() <= 1.0);
        }
    }

    #[test]
    fn la_fin_d_un_long_fichier_reste_juste() {
        // Au-delà de 2^23, un `f32` n'a plus de fraction : à mi-vitesse, chaque échantillon serait joué deux fois.
        let len = (1 << 23) + 100_000;
        let s = Sample {
            frames: (0..len).map(|i| [(i % 100) as f32, 0.0]).collect(),
            rate: SR,
        };
        let mut p = PATCH;
        p.semis = -12.0;
        p.start = (1 << 23) as f32 / len as f32;
        let x = render(&p, &s, 60.0, 50);
        let steps = x
            .windows(2)
            .filter(|w| (w[1][0] - w[0][0] - 0.5).abs() < 0.01);
        assert!(steps.count() >= 47);
    }

    #[test]
    fn la_boucle_continue_sans_clic_et_la_lecture_simple_s_arrete() {
        // Pas un nombre entier de périodes : sans fondu, la boucle sauterait.
        let s = sine(100.0, SR, 10_000 + 120);
        let x = render(&PATCH, &s, 60.0, 30_000);
        assert!(x[11_000..].iter().all(|x| *x == [0.0; 2]));
        let p = NoisePatch {
            repeat: true,
            ..PATCH
        };
        let x = render(&p, &s, 60.0, 50_000);
        let jump = x.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
        assert!(jump.fold(0.0, f32::max) < 0.05);
        assert!(x[45_000..].iter().any(|x| x[0].abs() > 0.5));
    }

    #[test]
    fn changer_de_sample_pendant_la_note_ne_deborde_pas() {
        let long = sine(100.0, SR, 10_000);
        let mut g = Generator::new(SR);
        for repeat in [false, true] {
            for start in [0.0, 0.9, 1.0, f32::MAX] {
                for semis in [-48.0, 48.0, 5_000.0] {
                    let p = NoisePatch {
                        repeat,
                        start,
                        semis,
                        ..PATCH
                    };
                    let mut v = NoiseVoice::new(&p, &long);
                    for len in [10_000, 0, 1, 2, 3, 700] {
                        let s = sine(100.0, SR, len);
                        v.tune(&p, &s, 127.0, 0.0, 0.0, SR);
                        for _ in 0..1_000 {
                            let x = v.tick(&p, &s, &mut g);
                            assert!(x.iter().all(|x| x.abs() <= 1.5));
                        }
                    }
                }
            }
        }
    }
}
