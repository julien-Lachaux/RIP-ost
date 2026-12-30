//! Chaînes d'effets après le mélange des voix : distorsion, chorus, delay, réverbération, égaliseur, compresseur,
//! filtre, dans un ordre libre et en plusieurs exemplaires. Les chaînes marchent en parallèle et leurs sorties s'ajoutent. Aucune dépendance au framework de plugin, aucune allocation après
//! `Effects::new`.
//!
//! Écrit d'après des méthodes publiées : anticrénelage par primitive (Parker, Zavalishin, Le Bivic, 2016), réseau de
//! retards bouclés à matrice de Householder (Jot), filtres du « Audio EQ Cookbook » (Bristow-Johnson).

use std::f64::consts::{LN_2, TAU};

use crate::filter::{Coeffs, Filter, FilterType};

type Stereo = [f32; 2];

/// Durée maximale du delay, en secondes.
pub const MAX_DELAY: f32 = 2.0;
/// En dessous (-100 dB), la sortie compte comme silencieuse.
const SILENCE: f32 = 1e-5;
const FADE_SECONDS: f32 = 0.01;
const LOW_SHELF_HZ: f64 = 200.0;
const HIGH_SHELF_HZ: f64 = 5000.0;

/// Exemplaires de chaque type d'effet. Ce nombre fixe la liste des paramètres vus par l'hôte.
pub const COPIES: usize = 8;
/// Chaînes en parallèle.
pub const CHAINS: usize = 8;
/// Tous les exemplaires de tous les types, partagés entre les chaînes.
pub const SLOTS: usize = 7 * COPIES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Distortion,
    Chorus,
    Delay,
    Reverb,
    Equalizer,
    Compressor,
    Filter,
}

impl Kind {
    pub const ALL: [Self; SLOTS / COPIES] = [
        Self::Distortion,
        Self::Chorus,
        Self::Delay,
        Self::Reverb,
        Self::Equalizer,
        Self::Compressor,
        Self::Filter,
    ];

    /// Rang de l'exemplaire `n` dans les tableaux de `SLOTS` cases.
    pub fn slot(self, n: usize) -> usize {
        self as usize * COPIES + n
    }

    pub fn of(slot: usize) -> (Self, usize) {
        (Self::ALL[slot / COPIES], slot % COPIES)
    }
}

/// Réglages des chaînes.
#[derive(Clone, Copy)]
pub struct Settings {
    /// Chaîne de chaque effet, à partir de 0.
    pub chain: [u8; SLOTS],
    /// Volume de chaque chaîne, après ses effets.
    pub volume: [f32; CHAINS],
    /// Place dans sa chaîne, de la plus petite à la plus grande ; 0 pour un effet absent. Les trous sont permis.
    pub position: [u8; SLOTS],
    /// Dosage. Un effet absent ou de dosage nul ne coûte rien.
    pub mix: [f32; SLOTS],
    pub distortion: [DistortionSettings; COPIES],
    pub chorus: [ChorusSettings; COPIES],
    pub delay: [DelaySettings; COPIES],
    pub reverb: [ReverbSettings; COPIES],
    pub eq: [EqSettings; COPIES],
    pub comp: [CompSettings; COPIES],
    pub filter: [FilterSettings; COPIES],
}

#[derive(Clone, Copy)]
pub struct FilterSettings {
    pub kind: FilterType,
    pub cutoff: f32,
    /// De 0 à 1.
    pub resonance: f32,
}

#[derive(Clone, Copy)]
pub struct DistortionSettings {
    pub drive_db: f32,
}

#[derive(Clone, Copy)]
pub struct ChorusSettings {
    pub hz: f32,
    /// De 0 à 1.
    pub depth: f32,
}

#[derive(Clone, Copy)]
pub struct DelaySettings {
    pub seconds: f32,
    /// Strictement inférieur à 1.
    pub feedback: f32,
}

#[derive(Clone, Copy)]
pub struct ReverbSettings {
    /// Temps de chute de 60 dB, en secondes.
    pub decay: f32,
    /// De 0 (brillant) à 1 (sombre).
    pub damping: f32,
}

#[derive(Clone, Copy)]
pub struct EqSettings {
    pub low_db: f32,
    pub mid_hz: f32,
    pub mid_db: f32,
    pub high_db: f32,
}

#[derive(Clone, Copy)]
pub struct CompSettings {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub makeup_db: f32,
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

/// Coefficients d'un filtre du second ordre : b0, b1, b2, a1, a2.
type Coefs = [f64; 5];

fn normalize(b: [f64; 3], a: [f64; 3]) -> Coefs {
    [b[0], b[1], b[2], a[1], a[2]].map(|c| c / a[0])
}

fn peak(w: f64, db: f64) -> Coefs {
    let gain = 10f64.powf(db / 40.0);
    let (alpha, cos) = (w.sin() * std::f64::consts::FRAC_1_SQRT_2, w.cos());
    normalize(
        [1.0 + alpha * gain, -2.0 * cos, 1.0 - alpha * gain],
        [1.0 + alpha / gain, -2.0 * cos, 1.0 - alpha / gain],
    )
}

/// `side` vaut 1 pour le grave, -1 pour l'aigu.
fn shelf(w: f64, db: f64, side: f64) -> Coefs {
    let g = 10f64.powf(db / 40.0);
    let cos = w.cos() * side;
    let slope = 2.0 * g.sqrt() * w.sin() * std::f64::consts::FRAC_1_SQRT_2;
    let (sum, diff) = (g + 1.0, g - 1.0);
    normalize(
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
    )
}

impl EqSettings {
    /// Plateau grave, cloche, plateau aigu.
    fn bands(&self, sample_rate: f64) -> [Coefs; 3] {
        let w = |hz: f64| TAU * (hz / sample_rate).min(0.45);
        [
            shelf(w(LOW_SHELF_HZ), self.low_db.into(), 1.0),
            peak(w(self.mid_hz.into()), self.mid_db.into()),
            shelf(w(HIGH_SHELF_HZ), self.high_db.into(), -1.0),
        ]
    }

    /// Gain en dB à la fréquence `hz`, pour l'affichage.
    pub fn response_db(&self, hz: f32, sample_rate: f32) -> f32 {
        let w = TAU * f64::from(hz) / f64::from(sample_rate);
        // Module au carré de c0 + c1·z⁻¹ + c2·z⁻² sur le cercle unité.
        let power = |c: [f64; 3]| {
            let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
            let im = c[1] * w.sin() + c[2] * (2.0 * w).sin();
            re * re + im * im
        };
        let gain: f64 = self
            .bands(sample_rate.into())
            .iter()
            .map(|c| power([c[0], c[1], c[2]]) / power([1.0, c[3], c[4]]))
            .product();
        (10.0 * gain.log10()) as f32
    }
}

/// Filtre du second ordre. Lisser les coefficients est sûr : tout mélange de deux filtres stables l'est aussi.
struct Biquad {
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

    fn set(&mut self, coefs: Coefs) {
        for (smooth, c) in self.coefs.iter_mut().zip(coefs) {
            smooth.set(c);
        }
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

struct Equalizer {
    bands: [Biquad; 3],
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

/// Le filtre des voix, appliqué à leur mélange.
struct FilterEffect {
    filter: Filter,
    kind: FilterType,
    /// Coupure en octaves, par rapport à la fréquence d'échantillonnage.
    cutoff: Smooth,
    /// Modulation de la coupure, en octaves. Lissée car elle saute d'une note à l'autre.
    offset: Smooth,
    resonance: Smooth,
}

impl Effect for FilterEffect {
    fn clear(&mut self) {
        self.filter = Filter::default();
    }

    fn tick(&mut self, x: Stereo) -> Stereo {
        let cutoff = (self.cutoff.next() + self.offset.next()).exp2() as f32;
        let coeffs = Coeffs::new(cutoff, self.resonance.next() as f32);
        self.filter.process(self.kind, &coeffs, x)
    }
}

/// Un effet et la chaîne où il se trouve.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    slot: usize,
    chain: usize,
}

/// Effets à parcourir, chaîne par chaîne et dans l'ordre.
#[derive(Clone, Copy)]
struct Order {
    places: [Place; SLOTS],
    len: usize,
}

impl Order {
    const EMPTY: Self = Self {
        places: [Place { slot: 0, chain: 0 }; SLOTS],
        len: 0,
    };

    fn push(&mut self, place: Place) {
        self.places[self.len] = place;
        self.len += 1;
    }

    fn places(&self) -> &[Place] {
        &self.places[..self.len]
    }
}

pub struct Effects {
    distortion: [Distortion; COPIES],
    chorus: [Chorus; COPIES],
    delay: [Delay; COPIES],
    reverb: [Reverb; COPIES],
    eq: [Equalizer; COPIES],
    comp: [Compressor; COPIES],
    filter: [FilterEffect; COPIES],
    mix: [Smooth; SLOTS],
    clean: [bool; SLOTS],
    volume: [Smooth; CHAINS],
    /// Dernières chaîne et position connues, gardées pendant le fondu d'un effet qu'on retire.
    rank: [(u8, u8); SLOTS],
    order: Order,
    /// Ordre à prendre quand la sortie sera descendue à zéro.
    pending: Option<Order>,
    /// Coupure demandée : le son passé est oublié quand la sortie arrive à zéro.
    cutting: bool,
    /// Volume de sortie, à 1 hors réordonnancement et coupure.
    gain: f32,
    sample_rate: f64,
    /// Échantillons silencieux de suite, en entrée comme en sortie.
    quiet: usize,
    /// Silence après lequel plus aucun écho ne peut sortir.
    hold: usize,
}

impl Effects {
    /// Alloue tous les exemplaires d'avance : à appeler hors du thread audio.
    pub fn new(sample_rate: f32) -> Self {
        use std::array::from_fn;
        let sr = f64::from(sample_rate);
        let fast = Smooth::new(0.01, sr);
        let line = |seconds: f64| DelayLine::new(seconds, sr);
        Self {
            distortion: from_fn(|_| Distortion {
                drive: fast,
                last: [0.0; 2],
            }),
            chorus: from_fn(|_| Chorus {
                lines: from_fn(|_| line(Chorus::CENTER + Chorus::SWING)),
                phase: 0.0,
                hz: 0.0,
                depth: fast,
                sample_rate: sr,
            }),
            delay: from_fn(|_| Delay {
                lines: from_fn(|_| line(f64::from(MAX_DELAY))),
                samples: Smooth::new(0.1, sr),
                feedback: fast,
            }),
            reverb: from_fn(|_| Reverb {
                diffusers: from_fn(|_| DIFFUSERS.map(line)),
                lines: ROOM.map(line),
                lowpass: [0.0; ROOM.len()],
                gains: [fast; ROOM.len()],
                input: fast,
                tone: fast,
                sample_rate: sr,
            }),
            eq: from_fn(|_| Equalizer {
                bands: from_fn(|_| Biquad::new(sr)),
            }),
            comp: from_fn(|_| Compressor {
                threshold_db: fast,
                slope: fast,
                makeup_db: fast,
                attack: 0.0,
                release: 0.0,
                reduction: 0.0,
            }),
            filter: from_fn(|_| FilterEffect {
                filter: Filter::default(),
                kind: FilterType::Low,
                cutoff: fast,
                offset: Smooth::new(0.002, sr),
                resonance: fast,
            }),
            mix: [Smooth::new(0.005, sr); SLOTS],
            clean: [true; SLOTS],
            volume: [fast; CHAINS],
            rank: [(0, 0); SLOTS],
            order: Order::EMPTY,
            pending: None,
            cutting: false,
            gain: 1.0,
            sample_rate: sr,
            quiet: usize::MAX,
            hold: 0,
        }
    }

    fn effect(&mut self, slot: usize) -> &mut dyn Effect {
        let (kind, n) = Kind::of(slot);
        match kind {
            Kind::Distortion => &mut self.distortion[n],
            Kind::Chorus => &mut self.chorus[n],
            Kind::Delay => &mut self.delay[n],
            Kind::Reverb => &mut self.reverb[n],
            Kind::Equalizer => &mut self.eq[n],
            Kind::Compressor => &mut self.comp[n],
            Kind::Filter => &mut self.filter[n],
        }
    }

    /// Oublie tout le son passé, sans fondu.
    pub fn reset(&mut self) {
        for slot in 0..SLOTS {
            self.effect(slot).clear();
        }
        self.clean = [true; SLOTS];
        if let Some(order) = self.pending.take() {
            self.order = order;
        }
        self.cutting = false;
        self.gain = 1.0;
        self.quiet = usize::MAX;
    }

    /// Coupe les échos et les queues sans clic. Le fondu dure plus que celui des voix, sinon leur fin reviendrait en
    /// écho.
    pub fn cut(&mut self) {
        self.cutting = true;
    }

    /// Modulation de la coupure de chaque filtre, en demi-tons. À appeler avant chaque `tick`.
    pub fn modulate(&mut self, cutoffs: &[f32; COPIES]) {
        for (filter, semis) in self.filter.iter_mut().zip(cutoffs) {
            filter.offset.set(f64::from(*semis) / 12.0);
        }
    }

    /// À appeler au début de chaque bloc.
    pub fn prepare(&mut self, s: &Settings) {
        for (smooth, volume) in self.volume.iter_mut().zip(s.volume) {
            smooth.set(volume.into());
        }
        let mut wanted = Order::EMPTY;
        let mut delays = 0;
        for slot in 0..SLOTS {
            let present = s.position[slot] > 0;
            if present {
                self.rank[slot] = (s.chain[slot], s.position[slot]);
            }
            let mix = &mut self.mix[slot];
            mix.set(if present { s.mix[slot].into() } else { 0.0 });
            if mix.target != 0.0 || mix.value != 0.0 {
                let chain = usize::from(self.rank[slot].0).min(CHAINS - 1);
                wanted.push(Place { slot, chain });
                self.set(slot, s);
                delays += usize::from(Kind::of(slot).0 == Kind::Delay);
            }
        }
        let rank = &self.rank;
        wanted.places[..wanted.len].sort_unstable_by_key(|p| (rank[p.slot], p.slot));
        // Les delays en série ajoutent leurs durées.
        self.hold = ((f64::from(MAX_DELAY) * delays as f64 + 0.1) * self.sample_rate) as usize;

        // Un ajout ou un retrait passe par le fondu du dosage. Seul un effet audible qui change de place ou de chaîne
        // demande de baisser la sortie.
        let (now, next) = (self.order, wanted);
        let common = |a: &Order, b: &Order| {
            let mut kept = Order::EMPTY;
            for &place in a.places() {
                let slot = place.slot;
                if self.mix[slot].value != 0.0 && b.places().iter().any(|p| p.slot == slot) {
                    kept.push(place);
                }
            }
            kept
        };
        if common(&now, &next).places() == common(&next, &now).places() {
            self.order = wanted;
            self.pending = None;
        } else {
            self.pending = Some(wanted);
        }
    }

    fn set(&mut self, slot: usize, s: &Settings) {
        let sr = self.sample_rate;
        let (kind, n) = Kind::of(slot);
        let silent = !self.is_ringing();
        match kind {
            Kind::Distortion => {
                let drive = 10f64.powf(f64::from(s.distortion[n].drive_db) / 20.0);
                self.distortion[n].drive.set(drive);
            }
            Kind::Chorus => {
                self.chorus[n].hz = s.chorus[n].hz.into();
                self.chorus[n].depth.set(s.chorus[n].depth.into());
            }
            Kind::Delay => {
                let samples = f64::from(s.delay[n].seconds) * sr;
                self.delay[n].samples.set(samples);
                // L'hôte peut cesser d'appeler le plugin en silence : la durée glisserait sinon pendant les échos suivants.
                if silent {
                    self.delay[n].samples.value = samples;
                }
                self.delay[n].feedback.set(s.delay[n].feedback.into());
            }
            Kind::Reverb => {
                let r = s.reverb[n];
                self.reverb[n].set(r.decay.into(), r.damping.into());
            }
            Kind::Equalizer => {
                let bands = &mut self.eq[n].bands;
                for (band, coefs) in bands.iter_mut().zip(s.eq[n].bands(sr)) {
                    band.set(coefs);
                }
            }
            Kind::Compressor => {
                let (comp, c) = (&mut self.comp[n], s.comp[n]);
                comp.threshold_db.set(c.threshold_db.into());
                comp.slope.set(1.0 - 1.0 / f64::from(c.ratio));
                comp.makeup_db.set(c.makeup_db.into());
                comp.attack = one_pole(c.attack.into(), sr) as f32;
                comp.release = one_pole(c.release.into(), sr) as f32;
            }
            Kind::Filter => {
                let (filter, f) = (&mut self.filter[n], s.filter[n]);
                filter.kind = f.kind;
                filter.cutoff.set((f64::from(f.cutoff) / sr).log2());
                filter.resonance.set(f.resonance.into());
            }
        }
    }

    /// Reçoit le son envoyé à chaque chaîne, rend leur somme. Une chaîne vide n'applique que son volume.
    pub fn tick(&mut self, mut chains: [Stereo; CHAINS]) -> Stereo {
        // L'entrée compte aussi : un delay sans son direct la garde avant de sortir quoi que ce soit.
        let entered = chains
            .iter()
            .flatten()
            .fold(0.0, |m: f32, s| m.max(s.abs()));
        for i in 0..self.order.len {
            let Place { slot, chain } = self.order.places[i];
            let mix = self.mix[slot].next() as f32;
            if mix != 0.0 {
                self.clean[slot] = false;
                let x = &mut chains[chain];
                let wet = self.effect(slot).tick(*x);
                // Borné : huit égaliseurs à fond en série dépasseraient sinon la capacité d'un f32.
                *x = [0, 1].map(|c| (x[c] + (wet[c] - x[c]) * mix).clamp(-1e6, 1e6));
            } else if !self.clean[slot] {
                self.effect(slot).clear();
                self.clean[slot] = true;
            }
        }

        for (x, volume) in chains.iter_mut().zip(&mut self.volume) {
            let volume = volume.next() as f32;
            *x = x.map(|s| s * volume);
        }
        let x = [0, 1].map(|c| chains.iter().map(|x| x[c]).sum::<f32>());

        let step = 1.0 / (FADE_SECONDS * self.sample_rate as f32);
        if self.cutting || self.pending.is_some() {
            self.gain -= step;
            if self.gain <= 0.0 {
                self.gain = 0.0;
                if self.cutting {
                    self.reset();
                    return [0.0; 2];
                }
                if let Some(order) = self.pending.take() {
                    self.order = order;
                }
            }
        } else {
            self.gain = (self.gain + step).min(1.0);
        }
        let x = x.map(|s| flush(s * self.gain));

        self.quiet = if entered.max(x[0].abs()).max(x[1].abs()) > SILENCE {
            0
        } else {
            self.quiet.saturating_add(1)
        };
        x
    }

    /// Vrai tant qu'un écho peut encore sortir.
    pub fn is_ringing(&self) -> bool {
        self.quiet < self.hold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Chaîne dans l'ordre donné, dosages à fond.
    fn chain(effects: &[(Kind, usize)]) -> Settings {
        let mut s = Settings {
            chain: [0; SLOTS],
            volume: [1.0; CHAINS],
            position: [0; SLOTS],
            mix: [1.0; SLOTS],
            distortion: [DistortionSettings { drive_db: 24.0 }; COPIES],
            chorus: [ChorusSettings {
                hz: 0.5,
                depth: 0.5,
            }; COPIES],
            delay: [DelaySettings {
                seconds: 0.1,
                feedback: 0.5,
            }; COPIES],
            reverb: [ReverbSettings {
                decay: 1.0,
                damping: 0.0,
            }; COPIES],
            eq: [EqSettings {
                low_db: 6.0,
                mid_hz: 1000.0,
                mid_db: -9.0,
                high_db: 12.0,
            }; COPIES],
            comp: [CompSettings {
                threshold_db: -20.0,
                ratio: 4.0,
                attack: 0.001,
                release: 0.2,
                makeup_db: 0.0,
            }; COPIES],
            filter: [FilterSettings {
                kind: FilterType::Low,
                cutoff: 1000.0,
                resonance: 0.0,
            }; COPIES],
        };
        for (i, (kind, n)) in effects.iter().enumerate() {
            s.position[kind.slot(*n)] = i as u8 + 1;
        }
        s
    }

    fn one(kind: Kind, mix: f32) -> Settings {
        let mut s = chain(&[(kind, 0)]);
        s.mix = [mix; SLOTS];
        s
    }

    fn effects(s: &Settings) -> Effects {
        let mut fx = Effects::new(SR);
        fx.prepare(s);
        fx
    }

    /// Envoie le même son à gauche et à droite de la première chaîne.
    fn first(s: f32) -> [Stereo; CHAINS] {
        let mut chains = [[0.0; 2]; CHAINS];
        chains[0] = [s; 2];
        chains
    }

    fn sine(hz: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| (TAU * f64::from(hz) * i as f64 / f64::from(SR)).sin() as f32)
            .collect()
    }

    fn run(fx: &mut Effects, x: &[f32]) -> Vec<Stereo> {
        x.iter().map(|&s| fx.tick(first(s))).collect()
    }

    /// Comme l'hôte : les réglages sont relus à chaque bloc.
    fn play(fx: &mut Effects, s: &Settings, x: &[f32]) -> Vec<Stereo> {
        x.chunks(64)
            .flat_map(|block| {
                fx.prepare(s);
                run(fx, block)
            })
            .collect()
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

    /// Plus grand écart entre deux échantillons voisins.
    fn largest_step(y: &[Stereo]) -> f32 {
        y.windows(2)
            .map(|w| (w[1][0] - w[0][0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn sans_effet_le_son_ne_change_pas() {
        let x = sine(440.0, 4800);
        let mut bypassed = chain(&[(Kind::Delay, 0), (Kind::Distortion, 3)]);
        bypassed.mix = [0.0; SLOTS];
        for s in [chain(&[]), bypassed] {
            let y = play(&mut effects(&s), &s, &x);
            assert!(x.iter().zip(&y).all(|(x, y)| y == &[*x; 2]));
        }
    }

    #[test]
    fn la_distorsion_sature_avec_peu_de_repliement() {
        let on = one(Kind::Distortion, 1.0);
        let x = sine(5000.0, SR as usize);
        let y = settled(&run(&mut effects(&on), &x));
        assert!(y.iter().all(|s| s.abs() <= 1.0));
        assert!(magnitude(&y, 15_000.0) > 0.1, "harmonique 3");
        // L'harmonique 7 (35 kHz) se replie à 13 kHz.
        let drive = 10f32.powf(on.distortion[0].drive_db / 20.0);
        let naive: Vec<f32> = x[x.len() / 2..]
            .iter()
            .map(|s| (s * drive).tanh())
            .collect();
        assert!(magnitude(&y, 13_000.0) < 0.5 * magnitude(&naive, 13_000.0));
    }

    #[test]
    fn le_chorus_elargit_un_son_mono() {
        let y = run(
            &mut effects(&one(Kind::Chorus, 0.5)),
            &sine(440.0, SR as usize),
        );
        let side: f32 = y.iter().map(|s| (s[0] - s[1]).powi(2)).sum();
        assert!(side > 0.05 * energy(&y));
        assert!(y.iter().flatten().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn le_delay_repete_au_bon_moment() {
        let mut x = vec![0.0; 15_000];
        x[0] = 1.0;
        let y = run(&mut effects(&one(Kind::Delay, 1.0)), &x);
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
    fn la_duree_du_delay_change_d_un_coup_en_silence_et_glisse_sinon() {
        let (mut short, mut long) = (one(Kind::Delay, 1.0), one(Kind::Delay, 1.0));
        short.delay[0].seconds = 0.05;
        long.delay[0].seconds = 0.4;
        let mut click = vec![0.0; 9600];
        click[0] = 1.0;

        let mut fx = effects(&long);
        fx.prepare(&short);
        let out = run(&mut fx, &click);
        assert!(out[2400][0] > 0.99 && out[4800][0] > 0.49);

        // Un écho attend encore : le saut claquerait.
        fx.prepare(&long);
        let duration = fx.delay[0].samples;
        assert!(duration.value < 2401.0 && duration.target > 19_199.0);
    }

    #[test]
    fn huit_delays_empiles_ajoutent_leurs_durees() {
        let all: Vec<_> = (0..COPIES).map(|n| (Kind::Delay, n)).collect();
        let s = chain(&all);
        let mut x = vec![0.0; 48_000];
        x[0] = 1.0;
        let y = run(&mut effects(&s), &x);
        let heard = y.iter().position(|s| s[0].abs() > 1e-3);
        assert_eq!(heard, Some(COPIES * 4800));
        assert!((y[COPIES * 4800][0] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn la_chaine_suit_l_ordre_des_positions() {
        // Le compresseur ramène 0 dB à -15 dB. Avant la distorsion, il change ce qu'elle reçoit.
        let level = |effects_in_order: &[(Kind, usize)]| {
            let mut s = chain(effects_in_order);
            s.distortion[2].drive_db = 0.0;
            settled(&run(&mut effects(&s), &[1.0; 9600]))[0]
        };
        let (dist, comp) = ((Kind::Distortion, 2), (Kind::Compressor, 5));
        let squeezed = 10f32.powf(-15.0 / 20.0);
        assert!((level(&[comp, dist]) - squeezed.tanh()).abs() < 1e-3);
        let tanh_db = db(1f32.tanh());
        let expected = 10f32.powf((-20.0 + (tanh_db + 20.0) / 4.0) / 20.0);
        assert!((level(&[dist, comp]) - expected).abs() < 1e-3);
    }

    #[test]
    fn les_chaines_sont_separees_puis_additionnees() {
        // Chaîne 1 : distorsion. Chaîne 3 : delay. Chaîne 8 : vide.
        let mut s = chain(&[(Kind::Distortion, 0), (Kind::Delay, 0)]);
        s.distortion[0].drive_db = 0.0;
        s.chain[Kind::Delay.slot(0)] = 2;
        let mut fx = effects(&s);
        let mut input = [[0.0; 2]; CHAINS];
        (input[0], input[2], input[7]) = ([1.0; 2], [0.01; 2], [0.1, 0.2]);
        let y = (0..4800).map(|_| fx.tick(input)).last().unwrap();
        let dry = 1f32.tanh();
        assert!((y[0] - dry - 0.1).abs() < 1e-5 && (y[1] - dry - 0.2).abs() < 1e-5);
        let y = fx.tick(input);
        assert!((y[0] - dry - 0.11).abs() < 1e-5, "le delay de la chaîne 3");
    }

    #[test]
    fn le_volume_agit_apres_les_effets_et_sans_clic() {
        let mut s = chain(&[(Kind::Distortion, 0)]);
        let mut fx = effects(&s);
        let mut input = first(1.0);
        input[1] = [0.1; 2];
        fx.tick(input);
        let full = fx.tick(input)[0];
        s.volume[0] = 0.5;
        fx.prepare(&s);
        let y: Vec<_> = (0..9600).map(|_| fx.tick(input)).collect();
        // Avant la distorsion, le volume serait presque sans effet : l'entrée sature.
        assert!((y[9599][0] - (0.5 * (full - 0.1) + 0.1)).abs() < 1e-4);
        assert!((y[0][0] - full).abs() < 0.01 && largest_step(&y) < 0.01);
    }

    #[test]
    fn changer_un_effet_de_chaine_ne_claque_pas() {
        let mut s = chain(&[(Kind::Distortion, 0)]);
        let mut fx = effects(&s);
        let mut y = Vec::new();
        for (i, x) in sine(50.0, 28_800).chunks(64).enumerate() {
            s.chain[0] = u8::from((150..300).contains(&i));
            fx.prepare(&s);
            for x in x {
                let mut input = first(0.05 * x);
                input[1] = [0.05 * x; 2];
                y.push(fx.tick(input));
            }
        }
        let step = largest_step(&y);
        assert!(step < 0.02, "saut de {step}");
    }

    #[test]
    fn ajouter_retirer_et_reordonner_ne_claquent_pas() {
        let (a, b, c) = (
            (Kind::Distortion, 0),
            (Kind::Compressor, 0),
            (Kind::Reverb, 0),
        );
        let steps = [
            chain(&[a]),
            chain(&[a, b]),
            chain(&[b, a]),
            chain(&[c, b, a]),
            chain(&[a, c]),
            chain(&[c]),
            chain(&[]),
        ];
        let mut fx = effects(&steps[0]);
        // Son grave et doux : le moindre saut dépasse de loin la pente du signal.
        let mut x = sine(50.0, 9600 * steps.len());
        x.iter_mut().for_each(|s| *s *= 0.1);
        let mut y = Vec::new();
        for (s, x) in steps.iter().zip(x.chunks(9600)) {
            y.extend(play(&mut fx, s, x));
            let wanted = s.position.iter().filter(|p| **p > 0).count();
            assert_eq!(fx.order.len, wanted, "un effet retiré ne coûte plus rien");
            assert!(fx.pending.is_none() && fx.gain == 1.0);
        }
        let step = largest_step(&y);
        assert!(step < 0.02, "saut de {step}");
    }

    #[test]
    fn ajouter_ou_retirer_ne_baisse_pas_le_son() {
        let (dist, eq) = ((Kind::Distortion, 0), (Kind::Equalizer, 0));
        let mut fx = effects(&chain(&[dist]));
        for s in [chain(&[dist, eq]), chain(&[eq]), chain(&[eq, dist])] {
            for block in [[0.1; 64]; 150] {
                fx.prepare(&s);
                run(&mut fx, &block);
                assert_eq!(fx.gain, 1.0);
            }
        }
    }

    #[test]
    fn rallumer_le_delay_ne_rejoue_pas_l_ancien_son() {
        let on = one(Kind::Delay, 1.0);
        let mut fx = effects(&on);
        run(&mut fx, &sine(440.0, 4800));
        play(&mut fx, &chain(&[]), &[0.0; 9600]);
        assert_eq!(energy(&play(&mut fx, &on, &[0.0; 9600])), 0.0);
    }

    #[test]
    fn la_sortie_ne_contient_pas_de_denormaux() {
        let y = play(&mut effects(&chain(&[])), &chain(&[]), &[4e-39; 100]);
        assert!(y.iter().flatten().all(|&s| s == 0.0));
    }

    #[test]
    fn la_reverberation_dure_le_temps_affiche() {
        for decay in [0.5, 2.0] {
            let mut on = one(Kind::Reverb, 1.0);
            on.reverb[0].decay = decay;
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
        for (hz, expected) in [(20.0, 6.0), (1000.0, -9.0), (20_000.0, 12.0)] {
            let mut fx = effects(&one(Kind::Equalizer, 1.0));
            let y = settled(&run(&mut fx, &sine(hz, SR as usize)));
            let got = db(magnitude(&y, hz));
            let drawn = chain(&[]).eq[0].response_db(hz, SR);
            assert!((got - drawn).abs() < 0.1, "{hz} Hz : courbe à {drawn} dB");
            assert!((got - expected).abs() < 1.0, "{hz} Hz : {got} dB");
        }
    }

    #[test]
    fn le_compresseur_suit_le_rapport() {
        let on = one(Kind::Compressor, 1.0);
        // 0 dB constant, 20 dB au-dessus du seuil, rapport 4 : reste 5 dB au-dessus.
        let y = settled(&run(&mut effects(&on), &[1.0; 9600]));
        assert!((db(y[0]) + 15.0).abs() < 0.1, "{}", db(y[0]));
        // Sous le seuil, rien ne change.
        let y = settled(&run(&mut effects(&on), &[0.05; 9600]));
        assert!((y[0] - 0.05).abs() < 1e-5);
    }

    #[test]
    fn le_filtre_coupe_l_aigu_et_suit_sa_modulation() {
        // Amplitude d'un sinus à 4 kHz : deux octaves au-dessus de la coupure, soit 24 dB de moins.
        let sine: Vec<f32> = (0..9600)
            .map(|i| (TAU * 4000.0 * f64::from(i) / f64::from(SR)).sin() as f32)
            .collect();
        let level = |semis: f32| {
            let mut fx = effects(&one(Kind::Filter, 1.0));
            fx.modulate(&[semis; COPIES]);
            let y = run(&mut fx, &sine);
            y[4800..].iter().fold(0.0, |m: f32, s| m.max(s[0].abs()))
        };
        assert!((db(level(0.0)) + 24.0).abs() < 1.5, "{}", db(level(0.0)));
        // Deux octaves plus haut, la coupure est à 4 kHz : -3 dB.
        assert!((db(level(24.0)) + 3.0).abs() < 0.3, "{}", db(level(24.0)));
    }

    #[test]
    fn la_queue_est_signalee_puis_se_termine() {
        // Deux delays en série : le premier écho sort après quatre secondes.
        let mut on = chain(&[(Kind::Delay, 0), (Kind::Delay, 1)]);
        for delay in &mut on.delay {
            delay.seconds = MAX_DELAY;
        }
        let mut fx = effects(&on);
        assert!(!fx.is_ringing());
        fx.tick(first(1.0));
        run(&mut fx, &vec![0.0; (3.9 * SR) as usize]);
        assert!(fx.is_ringing(), "le premier écho n'est pas encore sorti");
        run(&mut fx, &vec![0.0; (90.0 * SR) as usize]);
        assert!(!fx.is_ringing());
        fx.tick(first(1.0));
        fx.reset();
        assert!(!fx.is_ringing());
        assert_eq!(energy(&run(&mut fx, &vec![0.0; 5 * SR as usize])), 0.0);
    }

    #[test]
    fn la_coupure_est_douce_et_ne_laisse_pas_d_echo() {
        let mut on = chain(&[(Kind::Delay, 0), (Kind::Reverb, 0)]);
        on.mix = [0.5; SLOTS];
        let mut fx = effects(&on);
        // Entre deux échos, pour ne mesurer que la coupure.
        let before = *run(&mut fx, &[0.5; 12_000]).last().unwrap();
        fx.cut();
        let after = fx.tick(first(0.5));
        assert!((after[0] - before[0]).abs() < 0.05, "clic");
        // Les voix finissent leur propre fondu pendant ce temps.
        run(&mut fx, &[0.5; 240]);
        run(&mut fx, &[0.0; 480]);
        assert_eq!(energy(&run(&mut fx, &[0.0; 48_000])), 0.0);
        assert!(!fx.is_ringing());
    }

    #[test]
    fn chaine_pleine_aux_extremes_sans_emballement() {
        let mut max = chain(&[]);
        max.position = std::array::from_fn(|slot| slot as u8 + 1);
        max.distortion = [DistortionSettings { drive_db: 36.0 }; COPIES];
        max.chorus = [ChorusSettings {
            hz: 5.0,
            depth: 1.0,
        }; COPIES];
        max.delay = [DelaySettings {
            seconds: MAX_DELAY,
            feedback: 0.95,
        }; COPIES];
        max.reverb = [ReverbSettings {
            decay: 20.0,
            damping: 1.0,
        }; COPIES];
        max.eq = [EqSettings {
            low_db: 18.0,
            mid_hz: 18_000.0,
            mid_db: 18.0,
            high_db: 18.0,
        }; COPIES];
        max.comp = [CompSettings {
            threshold_db: -60.0,
            ratio: 20.0,
            attack: 0.0001,
            release: 0.01,
            makeup_db: 24.0,
        }; COPIES];
        max.filter = [FilterSettings {
            kind: FilterType::Band,
            cutoff: 20_000.0,
            resonance: 1.0,
        }; COPIES];
        // L'autre extrême, dans l'ordre inverse.
        let mut min = max;
        min.position.reverse();
        min.chain = std::array::from_fn(|slot| (slot % CHAINS) as u8);
        for n in 0..COPIES {
            min.delay[n].seconds = 0.001;
            min.filter[n].cutoff = 20.0;
            min.eq[n].mid_hz = 20.0;
            min.eq[n].mid_db = -18.0;
        }
        for sample_rate in [8000.0, 192_000.0] {
            let mut fx = Effects::new(sample_rate);
            // Bruit fort, réglages qui sautent d'un extrême à l'autre.
            let mut seed = 1u32;
            for block in 0..200 {
                fx.prepare(if block % 40 < 20 { &max } else { &min });
                fx.modulate(&[if block % 2 == 0 { 1536.0 } else { -1536.0 }; COPIES]);
                for _ in 0..256 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let x = seed as f32 / u32::MAX as f32 * 32.0 - 16.0;
                    let y = fx.tick([[x, -x]; CHAINS]);
                    assert!(y.iter().all(|s| s.abs() <= 1e7), "{sample_rate} : {y:?}");
                }
            }
            // Le son redevient normal une fois la chaîne vidée.
            for _ in 0..200 {
                fx.prepare(&chain(&[]));
                run(&mut fx, &[0.25; 256]);
            }
            assert_eq!(fx.tick(first(0.25)), [0.25; 2]);
        }
    }
}
