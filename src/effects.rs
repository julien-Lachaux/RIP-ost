//! Effets après le mélange des voix : distorsion, chorus, delay, réverbération, égaliseur, compresseur. Aucune
//! dépendance au framework de plugin, aucune allocation après `Effects::new`.
//!
//! Écrit d'après des méthodes publiées : anticrénelage par primitive (Parker, Zavalishin, Le Bivic, 2016), réseau de
//! retards bouclés à matrice de Householder (Jot), filtres du « Audio EQ Cookbook » (Bristow-Johnson).

use std::f64::consts::{LN_2, TAU};

type Stereo = [f32; 2];

/// Durée maximale du delay, en secondes.
pub const MAX_DELAY: f32 = 2.0;
/// En dessous (-100 dB), la sortie compte comme silencieuse.
const SILENCE: f32 = 1e-5;
const CUT_SECONDS: f32 = 0.01;
const LOW_SHELF_HZ: f64 = 200.0;
const HIGH_SHELF_HZ: f64 = 5000.0;

/// Réglages de la chaîne. Un `mix` nul coupe l'effet, qui ne coûte alors rien.
#[derive(Clone, Copy)]
pub struct Settings {
    pub distortion_mix: f32,
    pub drive_db: f32,
    pub chorus_mix: f32,
    pub chorus_hz: f32,
    /// De 0 à 1.
    pub chorus_depth: f32,
    pub delay_mix: f32,
    pub delay_seconds: f32,
    /// Strictement inférieur à 1.
    pub delay_feedback: f32,
    pub reverb_mix: f32,
    /// Temps de chute de 60 dB, en secondes.
    pub reverb_decay: f32,
    /// De 0 (brillant) à 1 (sombre).
    pub reverb_damping: f32,
    pub eq_mix: f32,
    pub eq_low_db: f32,
    pub eq_mid_hz: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub comp_mix: f32,
    pub comp_threshold_db: f32,
    pub comp_ratio: f32,
    pub comp_attack: f32,
    pub comp_release: f32,
    pub comp_makeup_db: f32,
}

/// Sans cela, les queues descendent jusqu'aux nombres dénormaux, très lents à calculer.
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-15 { 0.0 } else { x }
}

/// Part du chemin parcourue à chaque échantillon par un lissage de constante `seconds`.
fn one_pole(seconds: f64, sample_rate: f64) -> f64 {
    1.0 - (-1.0 / (seconds * sample_rate)).exp()
}

/// Réglage lissé, pour éviter les clics. La première valeur reçue s'applique tout de suite.
#[derive(Clone, Copy)]
struct Smooth {
    value: f64,
    target: f64,
    rate: f64,
    started: bool,
}

impl Smooth {
    fn new(seconds: f64, sample_rate: f64) -> Self {
        Self {
            value: 0.0,
            target: 0.0,
            rate: one_pole(seconds, sample_rate),
            started: false,
        }
    }

    fn set(&mut self, target: f64) {
        self.target = target;
        if !self.started {
            self.value = target;
            self.started = true;
        }
    }

    fn next(&mut self) -> f64 {
        self.value += (self.target - self.value) * self.rate;
        if (self.target - self.value).abs() < 1e-6 {
            self.value = self.target;
        }
        self.value
    }
}

struct DelayLine {
    buf: Vec<f32>,
    pos: usize,
    /// Échantillons écrits depuis `clear`. Au-delà on lit zéro : vider la ligne ne parcourt pas le tampon.
    filled: usize,
}

impl DelayLine {
    fn new(max_seconds: f64, sample_rate: f64) -> Self {
        Self {
            buf: vec![0.0; (max_seconds * sample_rate) as usize + 3],
            pos: 0,
            filled: 0,
        }
    }

    fn clear(&mut self) {
        self.filled = 0;
    }

    /// Échantillon écrit il y a `n` appels à `write`, 1 pour le dernier.
    fn at(&self, n: usize) -> f32 {
        if n > self.filled {
            return 0.0;
        }
        let i = self.pos + self.buf.len() - n;
        self.buf[if i >= self.buf.len() {
            i - self.buf.len()
        } else {
            i
        }]
    }

    fn read(&self, samples: f64) -> f32 {
        let d = samples.clamp(1.0, (self.buf.len() - 1) as f64);
        let n = d as usize;
        let a = self.at(n);
        a + (self.at(n + 1) - a) * d.fract() as f32
    }

    fn write(&mut self, x: f32) {
        self.buf[self.pos] = flush(x);
        self.pos = (self.pos + 1) % self.buf.len();
        self.filled = (self.filled + 1).min(self.buf.len());
    }
}

trait Effect {
    /// Oublie le son passé.
    fn clear(&mut self);
    /// Rend le signal traité seul, sans le son direct.
    fn tick(&mut self, x: Stereo) -> Stereo;
}

/// Un effet et son dosage.
struct Slot<E> {
    mix: Smooth,
    fx: E,
    clean: bool,
}

impl<E: Effect> Slot<E> {
    fn new(fx: E, sample_rate: f64) -> Self {
        Self {
            mix: Smooth::new(0.005, sample_rate),
            fx,
            clean: true,
        }
    }

    fn clear(&mut self) {
        self.fx.clear();
        self.clean = true;
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        let mix = self.mix.next() as f32;
        if mix == 0.0 {
            if !self.clean {
                self.clear();
            }
            return x;
        }
        self.clean = false;
        let wet = self.fx.tick(x);
        [0, 1].map(|c| x[c] + (wet[c] - x[c]) * mix)
    }
}

/// Saturation tanh. Moyenner la primitive entre deux échantillons réduit nettement le repliement, au prix d'un
/// demi-échantillon de retard.
struct Distortion {
    drive: Smooth,
    last: [f64; 2],
}

impl Effect for Distortion {
    fn clear(&mut self) {
        self.last = [0.0; 2];
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        // ln(cosh(x)), primitive de tanh, sous une forme qui ne déborde pas.
        let primitive = |x: f64| x.abs() + (-2.0 * x.abs()).exp().ln_1p() - LN_2;
        let drive = self.drive.next();
        [0, 1].map(|c| {
            let new = f64::from(x[c]) * drive;
            let old = std::mem::replace(&mut self.last[c], new);
            let y = if (new - old).abs() < 1e-5 {
                (0.5 * (new + old)).tanh()
            } else {
                (primitive(new) - primitive(old)) / (new - old)
            };
            y as f32
        })
    }
}

/// Un retard court modulé par canal, les deux LFO étant décalés d'un quart de tour pour ouvrir la stéréo.
struct Chorus {
    lines: [DelayLine; 2],
    phase: f64,
    hz: f64,
    depth: Smooth,
    sample_rate: f64,
}

impl Chorus {
    const CENTER: f64 = 0.008;
    const SWING: f64 = 0.006;
}

impl Effect for Chorus {
    fn clear(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        let depth = self.depth.next();
        self.phase = (self.phase + self.hz / self.sample_rate).fract();
        [0, 1].map(|c| {
            let lfo = (TAU * (self.phase + 0.25 * c as f64)).sin();
            self.lines[c].write(x[c]);
            // +1 : la ligne vient d'être écrite.
            self.lines[c].read((Self::CENTER + Self::SWING * depth * lfo) * self.sample_rate + 1.0)
        })
    }
}

/// Changer la durée fait glisser la hauteur, comme sur un écho à bande.
struct Delay {
    lines: [DelayLine; 2],
    samples: Smooth,
    feedback: Smooth,
}

impl Effect for Delay {
    fn clear(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        let samples = self.samples.next();
        let feedback = self.feedback.next() as f32;
        [0, 1].map(|c| {
            let echo = self.lines[c].read(samples);
            self.lines[c].write(x[c] + echo * feedback);
            echo
        })
    }
}

/// Diffuseurs passe-tout, puis huit retards bouclés entre eux.
struct Reverb {
    diffusers: [[DelayLine; DIFFUSERS.len()]; 2],
    lines: [DelayLine; ROOM.len()],
    lowpass: [f32; ROOM.len()],
    gains: [Smooth; ROOM.len()],
    /// Compense le gain de la boucle : une longue réverbération n'est pas plus forte qu'une courte.
    input: Smooth,
    tone: Smooth,
    sample_rate: f64,
}

/// Durées en secondes, choisies sans rapport simple entre elles.
const DIFFUSERS: [f64; 3] = [0.00359, 0.00477, 0.01273];
const ROOM: [f64; 8] = [
    0.0297, 0.0371, 0.0411, 0.0437, 0.0539, 0.0613, 0.0679, 0.0731,
];

impl Reverb {
    fn set(&mut self, decay: f64, damping: f64) {
        let gain = |seconds: f64| 10f64.powf(-3.0 * seconds / decay);
        for (g, seconds) in self.gains.iter_mut().zip(ROOM) {
            g.set(gain(seconds));
        }
        let mean = gain(ROOM.iter().sum::<f64>() / ROOM.len() as f64);
        self.input.set((1.0 - mean * mean).sqrt());
        let cutoff = 18_000.0 * (1.0f64 / 18.0).powf(damping);
        self.tone
            .set(1.0 - (-TAU * cutoff / self.sample_rate).exp());
    }
}

impl Effect for Reverb {
    fn clear(&mut self) {
        self.diffusers
            .iter_mut()
            .flatten()
            .chain(&mut self.lines)
            .for_each(DelayLine::clear);
        self.lowpass = [0.0; ROOM.len()];
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        const DIFFUSION: f32 = 0.6;
        let input = self.input.next() as f32;
        let tone = self.tone.next() as f32;
        let sample_rate = self.sample_rate;

        let mut diffuse = x.map(|s| s * input);
        for (s, chain) in diffuse.iter_mut().zip(&mut self.diffusers) {
            for (line, seconds) in chain.iter_mut().zip(DIFFUSERS) {
                let old = line.read(seconds * sample_rate);
                let new = *s + old * DIFFUSION;
                line.write(new);
                *s = old - new * DIFFUSION;
            }
        }

        let mut out = [0.0; 2];
        let mut room = [0.0; ROOM.len()];
        for (i, r) in room.iter_mut().enumerate() {
            let echo = self.lines[i].read(ROOM[i] * sample_rate);
            self.lowpass[i] = flush(self.lowpass[i] + (echo - self.lowpass[i]) * tone);
            *r = self.lowpass[i] * self.gains[i].next() as f32;
            out[i % 2] += self.lowpass[i] * 0.5;
        }
        // Matrice de Householder : elle mélange les lignes sans changer l'énergie, donc la boucle reste stable.
        let spread = room.iter().sum::<f32>() * 2.0 / ROOM.len() as f32;
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.write(diffuse[i % 2] + room[i] - spread);
        }
        out
    }
}

/// Filtre du second ordre. Lisser les coefficients est sûr : tout mélange de deux filtres stables l'est aussi.
struct Biquad {
    /// b0, b1, b2, a1, a2.
    coefs: [Smooth; 5],
    state: [[f64; 2]; 2],
}

impl Biquad {
    fn new(sample_rate: f64) -> Self {
        Self {
            coefs: [Smooth::new(0.01, sample_rate); 5],
            state: [[0.0; 2]; 2],
        }
    }

    fn set(&mut self, b: [f64; 3], a: [f64; 3]) {
        let coefs = [b[0], b[1], b[2], a[1], a[2]].map(|c| c / a[0]);
        for (smooth, c) in self.coefs.iter_mut().zip(coefs) {
            smooth.set(c);
        }
    }

    fn peak(&mut self, w: f64, db: f64) {
        let gain = 10f64.powf(db / 40.0);
        let (alpha, cos) = (w.sin() * std::f64::consts::FRAC_1_SQRT_2, w.cos());
        self.set(
            [1.0 + alpha * gain, -2.0 * cos, 1.0 - alpha * gain],
            [1.0 + alpha / gain, -2.0 * cos, 1.0 - alpha / gain],
        );
    }

    /// `side` vaut 1 pour le grave, -1 pour l'aigu.
    fn shelf(&mut self, w: f64, db: f64, side: f64) {
        let g = 10f64.powf(db / 40.0);
        let cos = w.cos() * side;
        let slope = 2.0 * g.sqrt() * w.sin() * std::f64::consts::FRAC_1_SQRT_2;
        let (sum, diff) = (g + 1.0, g - 1.0);
        self.set(
            [
                g * (sum - diff * cos + slope),
                side * 2.0 * g * (diff - sum * cos),
                g * (sum - diff * cos - slope),
            ],
            [
                sum + diff * cos + slope,
                side * -2.0 * (diff + sum * cos),
                sum + diff * cos - slope,
            ],
        );
    }

    fn tick(&mut self, x: [f64; 2]) -> [f64; 2] {
        let [b0, b1, b2, a1, a2] = self.coefs.each_mut().map(Smooth::next);
        [0, 1].map(|c| {
            let s = &mut self.state[c];
            let y = b0 * x[c] + s[0];
            s[0] = b1 * x[c] - a1 * y + s[1];
            s[1] = b2 * x[c] - a2 * y;
            for v in s {
                if v.abs() < 1e-15 {
                    *v = 0.0;
                }
            }
            y
        })
    }
}

/// Plateau grave, cloche, plateau aigu.
struct Equalizer {
    bands: [Biquad; 3],
    sample_rate: f64,
}

impl Equalizer {
    fn set(&mut self, low_db: f64, mid_hz: f64, mid_db: f64, high_db: f64) {
        let w = |hz: f64| TAU * (hz / self.sample_rate).min(0.45);
        let (low, mid, high) = (w(LOW_SHELF_HZ), w(mid_hz), w(HIGH_SHELF_HZ));
        self.bands[0].shelf(low, low_db, 1.0);
        self.bands[1].peak(mid, mid_db);
        self.bands[2].shelf(high, high_db, -1.0);
    }
}

impl Effect for Equalizer {
    fn clear(&mut self) {
        for band in &mut self.bands {
            band.state = [[0.0; 2]; 2];
        }
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        self.bands
            .iter_mut()
            .fold(x.map(f64::from), |x, band| band.tick(x))
            .map(|s| s as f32)
    }
}

/// Le canal le plus fort commande les deux, pour que l'image stéréo ne bouge pas.
struct Compressor {
    threshold_db: Smooth,
    /// Part du dépassement retirée : 0 sans compression, presque 1 pour un limiteur.
    slope: Smooth,
    makeup_db: Smooth,
    attack: f32,
    release: f32,
    /// Atténuation courante en dB, positive.
    reduction: f32,
}

impl Effect for Compressor {
    fn clear(&mut self) {
        self.reduction = 0.0;
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        let peak = x[0].abs().max(x[1].abs()).max(1e-6);
        let over = 20.0 * peak.log10() - self.threshold_db.next() as f32;
        let wanted = over.max(0.0) * self.slope.next() as f32;
        let rate = if wanted > self.reduction {
            self.attack
        } else {
            self.release
        };
        self.reduction = flush(self.reduction + (wanted - self.reduction) * rate);
        let gain = 10f32.powf((self.makeup_db.next() as f32 - self.reduction) / 20.0);
        x.map(|s| s * gain)
    }
}

pub struct Effects {
    distortion: Slot<Distortion>,
    chorus: Slot<Chorus>,
    delay: Slot<Delay>,
    reverb: Slot<Reverb>,
    eq: Slot<Equalizer>,
    comp: Slot<Compressor>,
    sample_rate: f64,
    /// Échantillons silencieux de suite en sortie.
    quiet: usize,
    /// Volume restant pendant une coupure.
    cut: Option<f32>,
}

impl Effects {
    /// Alloue les lignes à retard : à appeler hors du thread audio.
    pub fn new(sample_rate: f32) -> Self {
        let sr = f64::from(sample_rate);
        let fast = Smooth::new(0.01, sr);
        let line = |seconds: f64| DelayLine::new(seconds, sr);
        Self {
            distortion: Slot::new(
                Distortion {
                    drive: fast,
                    last: [0.0; 2],
                },
                sr,
            ),
            chorus: Slot::new(
                Chorus {
                    lines: [0, 1].map(|_| line(Chorus::CENTER + Chorus::SWING)),
                    phase: 0.0,
                    hz: 0.0,
                    depth: fast,
                    sample_rate: sr,
                },
                sr,
            ),
            delay: Slot::new(
                Delay {
                    lines: [0, 1].map(|_| line(f64::from(MAX_DELAY))),
                    samples: Smooth::new(0.1, sr),
                    feedback: fast,
                },
                sr,
            ),
            reverb: Slot::new(
                Reverb {
                    diffusers: [0, 1].map(|_| DIFFUSERS.map(line)),
                    lines: ROOM.map(line),
                    lowpass: [0.0; ROOM.len()],
                    gains: [fast; ROOM.len()],
                    input: fast,
                    tone: fast,
                    sample_rate: sr,
                },
                sr,
            ),
            eq: Slot::new(
                Equalizer {
                    bands: [0; 3].map(|_| Biquad::new(sr)),
                    sample_rate: sr,
                },
                sr,
            ),
            comp: Slot::new(
                Compressor {
                    threshold_db: fast,
                    slope: fast,
                    makeup_db: fast,
                    attack: 0.0,
                    release: 0.0,
                    reduction: 0.0,
                },
                sr,
            ),
            sample_rate: sr,
            quiet: usize::MAX,
            cut: None,
        }
    }

    /// Oublie tout le son passé, sans fondu.
    pub fn reset(&mut self) {
        self.distortion.clear();
        self.chorus.clear();
        self.delay.clear();
        self.reverb.clear();
        self.eq.clear();
        self.comp.clear();
        self.quiet = usize::MAX;
        self.cut = None;
    }

    /// Coupe les échos et les queues sans clic. Le fondu dure plus que celui des voix, sinon leur fin reviendrait en
    /// écho.
    pub fn cut(&mut self) {
        self.cut = Some(1.0);
    }

    /// À appeler au début de chaque bloc.
    pub fn prepare(&mut self, s: &Settings) {
        let sr = self.sample_rate;

        self.distortion.mix.set(s.distortion_mix.into());
        let drive = 10f64.powf(f64::from(s.drive_db) / 20.0);
        self.distortion.fx.drive.set(drive);

        self.chorus.mix.set(s.chorus_mix.into());
        self.chorus.fx.hz = s.chorus_hz.into();
        self.chorus.fx.depth.set(s.chorus_depth.into());

        self.delay.mix.set(s.delay_mix.into());
        self.delay.fx.samples.set(f64::from(s.delay_seconds) * sr);
        self.delay.fx.feedback.set(s.delay_feedback.into());

        self.reverb.mix.set(s.reverb_mix.into());
        self.reverb
            .fx
            .set(s.reverb_decay.into(), s.reverb_damping.into());

        self.eq.mix.set(s.eq_mix.into());
        self.eq.fx.set(
            s.eq_low_db.into(),
            s.eq_mid_hz.into(),
            s.eq_mid_db.into(),
            s.eq_high_db.into(),
        );

        self.comp.mix.set(s.comp_mix.into());
        let comp = &mut self.comp.fx;
        comp.threshold_db.set(s.comp_threshold_db.into());
        comp.slope.set(1.0 - 1.0 / f64::from(s.comp_ratio));
        comp.makeup_db.set(s.comp_makeup_db.into());
        comp.attack = one_pole(s.comp_attack.into(), sr) as f32;
        comp.release = one_pole(s.comp_release.into(), sr) as f32;
    }

    pub fn tick(&mut self, x: Stereo) -> Stereo {
        let x = self.distortion.tick(x);
        let x = self.chorus.tick(x);
        let x = self.delay.tick(x);
        let x = self.reverb.tick(x);
        let x = self.eq.tick(x);
        let mut x = self.comp.tick(x);
        if let Some(gain) = self.cut {
            let gain = gain - 1.0 / (CUT_SECONDS * self.sample_rate as f32);
            if gain <= 0.0 {
                self.reset();
                return [0.0; 2];
            }
            self.cut = Some(gain);
            x = x.map(|s| s * gain);
        }
        self.quiet = if x[0].abs().max(x[1].abs()) > SILENCE {
            0
        } else {
            self.quiet.saturating_add(1)
        };
        x
    }

    /// Vrai tant qu'un écho peut encore sortir : le silence doit durer plus longtemps que le plus long delay.
    pub fn is_ringing(&self) -> bool {
        (self.quiet as f64) < (f64::from(MAX_DELAY) + 0.1) * self.sample_rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    /// Tout est coupé, chaque test allume son effet.
    const OFF: Settings = Settings {
        distortion_mix: 0.0,
        drive_db: 24.0,
        chorus_mix: 0.0,
        chorus_hz: 0.5,
        chorus_depth: 0.5,
        delay_mix: 0.0,
        delay_seconds: 0.1,
        delay_feedback: 0.5,
        reverb_mix: 0.0,
        reverb_decay: 1.0,
        reverb_damping: 0.0,
        eq_mix: 0.0,
        eq_low_db: 6.0,
        eq_mid_hz: 1000.0,
        eq_mid_db: -9.0,
        eq_high_db: 12.0,
        comp_mix: 0.0,
        comp_threshold_db: -20.0,
        comp_ratio: 4.0,
        comp_attack: 0.001,
        comp_release: 0.2,
        comp_makeup_db: 0.0,
    };

    fn effects(s: &Settings) -> Effects {
        let mut fx = Effects::new(SR);
        fx.prepare(s);
        fx
    }

    fn sine(hz: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| (TAU * f64::from(hz) * i as f64 / f64::from(SR)).sin() as f32)
            .collect()
    }

    fn run(fx: &mut Effects, x: &[f32]) -> Vec<Stereo> {
        x.iter().map(|&s| fx.tick([s; 2])).collect()
    }

    /// Canal gauche, sans la première moitié (régime établi).
    fn settled(y: &[Stereo]) -> Vec<f32> {
        y[y.len() / 2..].iter().map(|s| s[0]).collect()
    }

    /// Amplitude de la composante à `hz`.
    fn magnitude(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, s) in x.iter().enumerate() {
            let a = TAU * f64::from(hz) * i as f64 / f64::from(SR);
            re += f64::from(*s) * a.cos();
            im += f64::from(*s) * a.sin();
        }
        (2.0 * re.hypot(im) / x.len() as f64) as f32
    }

    fn db(x: f32) -> f32 {
        20.0 * x.log10()
    }

    fn energy(y: &[Stereo]) -> f32 {
        y.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum()
    }

    #[test]
    fn tout_coupe_le_son_ne_change_pas() {
        let x = sine(440.0, 4800);
        let y = run(&mut effects(&OFF), &x);
        assert!(x.iter().zip(&y).all(|(x, y)| y == &[*x; 2]));
    }

    #[test]
    fn la_distorsion_sature_avec_peu_de_repliement() {
        let on = Settings {
            distortion_mix: 1.0,
            ..OFF
        };
        let x = sine(5000.0, SR as usize);
        let y = settled(&run(&mut effects(&on), &x));
        assert!(y.iter().all(|s| s.abs() <= 1.0));
        assert!(magnitude(&y, 15_000.0) > 0.1, "harmonique 3");
        // L'harmonique 7 (35 kHz) se replie à 13 kHz.
        let drive = 10f32.powf(OFF.drive_db / 20.0);
        let naive: Vec<f32> = x[x.len() / 2..]
            .iter()
            .map(|s| (s * drive).tanh())
            .collect();
        assert!(magnitude(&y, 13_000.0) < 0.5 * magnitude(&naive, 13_000.0));
    }

    #[test]
    fn le_chorus_elargit_un_son_mono() {
        let on = Settings {
            chorus_mix: 0.5,
            ..OFF
        };
        let y = run(&mut effects(&on), &sine(440.0, SR as usize));
        let side: f32 = y.iter().map(|s| (s[0] - s[1]).powi(2)).sum();
        assert!(side > 0.05 * energy(&y));
        assert!(y.iter().flatten().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn le_delay_repete_au_bon_moment() {
        let on = Settings {
            delay_mix: 1.0,
            ..OFF
        };
        let mut x = vec![0.0; 15_000];
        x[0] = 1.0;
        let y = run(&mut effects(&on), &x);
        for (i, s) in y.iter().enumerate() {
            let expected = match i {
                4800 => 1.0,
                9600 => 0.5,
                14_400 => 0.25,
                _ => 0.0,
            };
            assert!((s[0] - expected).abs() < 1e-3, "{i} : {}", s[0]);
        }
    }

    #[test]
    fn rallumer_le_delay_ne_rejoue_pas_l_ancien_son() {
        let on = Settings {
            delay_mix: 1.0,
            ..OFF
        };
        let mut fx = effects(&on);
        run(&mut fx, &sine(440.0, 4800));
        fx.prepare(&OFF);
        run(&mut fx, &[0.0; 9600]);
        fx.prepare(&on);
        assert_eq!(energy(&run(&mut fx, &[0.0; 9600])), 0.0);
    }

    #[test]
    fn la_reverberation_dure_le_temps_affiche() {
        for decay in [0.5, 2.0] {
            let on = Settings {
                reverb_mix: 1.0,
                reverb_decay: decay,
                ..OFF
            };
            let mut x = vec![0.0; (decay * SR) as usize];
            x[0] = 1.0;
            let y = run(&mut effects(&on), &x);
            // Chute entre deux fenêtres distantes de la moitié du temps annoncé : 30 dB.
            let w = y.len() / 4;
            let drop = 10.0 * (energy(&y[w..2 * w]) / energy(&y[3 * w..])).log10();
            assert!((drop - 30.0).abs() < 4.0, "{decay} s : {drop} dB");
            assert!(y.iter().any(|s| (s[0] - s[1]).abs() > 1e-3), "stéréo");
        }
    }

    #[test]
    fn l_egaliseur_applique_les_gains_affiches() {
        let on = Settings { eq_mix: 1.0, ..OFF };
        for (hz, expected) in [(20.0, 6.0), (1000.0, -9.0), (20_000.0, 12.0)] {
            let y = settled(&run(&mut effects(&on), &sine(hz, SR as usize)));
            let got = db(magnitude(&y, hz));
            assert!((got - expected).abs() < 1.0, "{hz} Hz : {got} dB");
        }
    }

    #[test]
    fn le_compresseur_suit_le_rapport() {
        let on = Settings {
            comp_mix: 1.0,
            ..OFF
        };
        // 0 dB constant, 20 dB au-dessus du seuil, rapport 4 : reste 5 dB au-dessus.
        let y = settled(&run(&mut effects(&on), &[1.0; 9600]));
        assert!((db(y[0]) + 15.0).abs() < 0.1, "{}", db(y[0]));
        // Sous le seuil, rien ne change.
        let y = settled(&run(&mut effects(&on), &[0.05; 9600]));
        assert!((y[0] - 0.05).abs() < 1e-5);
    }

    #[test]
    fn la_queue_est_signalee_puis_se_termine() {
        let on = Settings {
            delay_mix: 0.5,
            delay_seconds: MAX_DELAY,
            ..OFF
        };
        let mut fx = effects(&on);
        assert!(!fx.is_ringing());
        fx.tick([1.0; 2]);
        run(&mut fx, &vec![0.0; (1.9 * SR) as usize]);
        assert!(fx.is_ringing(), "le premier écho n'est pas encore sorti");
        run(&mut fx, &vec![0.0; (60.0 * SR) as usize]);
        assert!(!fx.is_ringing());
        fx.tick([1.0; 2]);
        fx.reset();
        assert!(!fx.is_ringing());
        assert_eq!(energy(&run(&mut fx, &vec![0.0; 3 * SR as usize])), 0.0);
    }

    #[test]
    fn la_coupure_est_douce_et_ne_laisse_pas_d_echo() {
        let on = Settings {
            delay_mix: 0.5,
            reverb_mix: 0.5,
            ..OFF
        };
        let mut fx = effects(&on);
        // Entre deux échos, pour ne mesurer que la coupure.
        let before = *run(&mut fx, &[0.5; 12_000]).last().unwrap();
        fx.cut();
        let first = fx.tick([0.5; 2]);
        assert!((first[0] - before[0]).abs() < 0.05, "clic");
        // Les voix finissent leur propre fondu pendant ce temps.
        run(&mut fx, &[0.5; 240]);
        run(&mut fx, &[0.0; 480]);
        assert_eq!(energy(&run(&mut fx, &[0.0; 48_000])), 0.0);
        assert!(!fx.is_ringing());
    }

    #[test]
    fn reglages_extremes_sans_emballement() {
        let max = Settings {
            distortion_mix: 1.0,
            drive_db: 36.0,
            chorus_mix: 1.0,
            chorus_hz: 5.0,
            chorus_depth: 1.0,
            delay_mix: 1.0,
            delay_seconds: MAX_DELAY,
            delay_feedback: 0.95,
            reverb_mix: 1.0,
            reverb_decay: 20.0,
            reverb_damping: 1.0,
            eq_mix: 1.0,
            eq_low_db: 18.0,
            eq_mid_hz: 18_000.0,
            eq_mid_db: 18.0,
            eq_high_db: 18.0,
            comp_mix: 1.0,
            comp_threshold_db: -60.0,
            comp_ratio: 20.0,
            comp_attack: 0.0001,
            comp_release: 0.01,
            comp_makeup_db: 24.0,
        };
        let min = Settings {
            delay_seconds: 0.001,
            eq_mid_hz: 20.0,
            eq_mid_db: -18.0,
            ..max
        };
        for sample_rate in [8000.0, 44_100.0, 192_000.0] {
            let mut fx = Effects::new(sample_rate);
            // Bruit fort, réglages qui sautent d'un extrême à l'autre.
            let mut seed = 1u32;
            for block in 0..400 {
                fx.prepare(if block % 40 < 20 { &max } else { &min });
                for _ in 0..512 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let x = seed as f32 / u32::MAX as f32 * 32.0 - 16.0;
                    let y = fx.tick([x, -x]);
                    assert!(y.iter().all(|s| s.abs() < 1000.0), "{sample_rate} : {y:?}");
                }
            }
        }
    }
}
