//! Moteur audio : wavetable, voix, jeu des notes. Aucune allocation après `Engine::new`.

use std::f32::consts::TAU;

use nice_plug::prelude::Enum;

use crate::effects::{CHAINS, COPIES};
use crate::envelope::{Adsr, Envelope, Rates};
use crate::filter::{Coeffs, Filter, FilterType};
use crate::modulation::live::Offsets;
use crate::modulation::{Dest, Modulator, VoiceMod};
use crate::noise::{Generator, NoiseKind, NoisePatch, NoiseVoice, Sample};
use crate::warp::Warp;

pub const MAX_VOICES: usize = 16;
pub const OSCS: usize = 3;
pub const NOISES: usize = 2;
/// Sources d'une voix, dans l'ordre : les oscillateurs, le sub, les bruits.
pub const SOURCES: usize = OSCS + 1 + NOISES;
/// Nombre maximal de filtres.
pub const FILTERS: usize = 6;
const SUB: usize = OSCS;
const NOISE: usize = SUB + 1;
/// Enveloppes de volume : une pour les oscillateurs, puis une pour le sub et une par bruit.
pub const VOLUMES: usize = 2 + NOISES;
pub const MAX_UNISON: usize = 8;

pub const TABLE_LEN: usize = 2048;
/// Le niveau `l` contient 2^l harmoniques, jusqu'à 1024.
pub const MIP_LEVELS: usize = 11;
const FRAMES: usize = 4;
/// Durée du fondu d'une voix volée ou coupée, et d'une source activée ou désactivée.
const FADE_SECONDS: f32 = 0.005;
/// Notes gardées en mémoire en mode mono.
const MAX_HELD: usize = 32;
/// Toutes les notes gardées et toutes les voix peuvent finir ensemble.
const MAX_ENDED: usize = MAX_HELD + 2 * MAX_VOICES;
/// Écart de phase entre les voix d'un unisson : le nombre d'or les répartit sans qu'elles s'alignent.
const UNISON_PHASE: f32 = 0.618_034;

/// Table d'ondes, avec au moins une trame. Chaque trame existe en versions limitées en bande pour éviter le repliement
/// dans l'aigu.
pub struct Wavetable {
    /// `[trame][niveau]`, avec un échantillon de garde pour l'interpolation.
    pub frames: Vec<Vec<[f32; TABLE_LEN + 1]>>,
}

impl Wavetable {
    /// Table intégrée : sinus, triangle, dent de scie, carré.
    pub fn new() -> Self {
        use std::f32::consts::PI;
        let harmonics: [fn(usize) -> f32; FRAMES] = [
            |h| if h == 1 { 1.0 } else { 0.0 },
            |h| match h % 4 {
                1 => 8.0 / (PI * h as f32).powi(2),
                3 => -8.0 / (PI * h as f32).powi(2),
                _ => 0.0,
            },
            |h| 2.0 / (PI * h as f32),
            |h| {
                if h % 2 == 1 {
                    4.0 / (PI * h as f32)
                } else {
                    0.0
                }
            },
        ];
        let sine: Vec<f32> = (0..TABLE_LEN)
            .map(|i| (TAU * i as f32 / TABLE_LEN as f32).sin())
            .collect();
        let frames = harmonics
            .iter()
            .map(|amplitude| {
                let mut wave = [0.0; TABLE_LEN + 1];
                let mut levels = Vec::with_capacity(MIP_LEVELS);
                for h in 1..=1 << (MIP_LEVELS - 1) {
                    let a = amplitude(h);
                    for (i, s) in wave.iter_mut().enumerate() {
                        *s += a * sine[(h * i) % TABLE_LEN];
                    }
                    if h.is_power_of_two() {
                        levels.push(wave);
                    }
                }
                levels
            })
            .collect();
        Self { frames }
    }

    /// Niveau le plus riche dont aucune harmonique ne dépasse Nyquist, `inc` en cycles par échantillon.
    pub fn mip_level(inc: f32) -> usize {
        let max_harmonics = (0.5 / inc.max(f32::MIN_POSITIVE)).clamp(1.0, 1024.0);
        max_harmonics.log2() as usize
    }

    /// `position` de 0 à 1 parcourt les trames, `phase` est dans [0, 1[.
    pub fn sample(&self, position: f32, level: usize, phase: f32) -> f32 {
        let x = phase * TABLE_LEN as f32;
        let i = (x as usize).min(TABLE_LEN - 1);
        let read = |frame: usize| {
            let t = &self.frames[frame][level];
            t[i] + (t[i + 1] - t[i]) * (x - i as f32)
        };
        let last = self.frames.len() - 1;
        let p = position.clamp(0.0, 1.0) * last as f32;
        let frame = p as usize;
        let (a, b) = (read(frame), read((frame + 1).min(last)));
        a + (b - a) * (p - frame as f32)
    }
}

impl Default for Wavetable {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Enum, Clone, Copy, PartialEq, Debug)]
pub enum SubWave {
    // Identifiants enregistrés dans les projets : ne jamais les changer. L'ordre des quatre premières formes est celui
    // des trames de la table intégrée.
    #[id = "sine"]
    #[name = "Sinus"]
    Sine,
    #[id = "triangle"]
    #[name = "Triangle"]
    Triangle,
    #[id = "saw"]
    #[name = "Dent de scie"]
    Saw,
    #[id = "square"]
    #[name = "Carré"]
    Square,
    #[id = "pulse"]
    #[name = "Impulsion 25 %"]
    Pulse,
}

impl SubWave {
    pub fn sample(self, table: &Wavetable, level: usize, phase: f32) -> f32 {
        let frame = |i: usize, phase| table.sample(i as f32 / (FRAMES - 1) as f32, level, phase);
        match self {
            // L'écart de deux dents de scie est une impulsion, limitée en bande comme elles, ramenée à une crête de 1.
            Self::Pulse => {
                let saw = Self::Saw as usize;
                (frame(saw, phase) - frame(saw, (phase + 0.75).fract())) / 1.5
            }
            _ => frame(self as usize, phase),
        }
    }
}

/// Filtre où passe une source, et son type.
pub type Route = Option<(usize, FilterType)>;

/// Réglages constants entre deux événements.
#[derive(Clone, Copy)]
pub struct Patch {
    pub on: [bool; SOURCES],
    pub osc: [OscPatch; OSCS],
    pub sub: SubPatch,
    pub noise: [NoisePatch; NOISES],
    /// Pitch bend en demi-tons, déjà compris dans `OscPatch::semis` et `SubPatch::semis`.
    pub bend: f32,
    pub volume: [Volume; VOLUMES],
    /// Filtre de chaque source et son type ; `None` pour aucun.
    pub filter: [Route; SOURCES],
    /// Chaîne d'effets de chaque source, à partir de zéro.
    pub chain: [usize; SOURCES],
    /// Enveloppe commune à tous les filtres.
    pub filter_env: Adsr,
    pub mono: bool,
    /// Durée du glissando en secondes, 0 pour aucun.
    pub glide: f32,
}

impl Patch {
    fn route(&self) -> [(Route, usize); SOURCES] {
        std::array::from_fn(|s| (self.filter[s], self.chain[s]))
    }
}

#[derive(Clone, Copy)]
pub struct Volume {
    /// Attente après la note, en secondes. La source ne démarre qu'à la fin.
    pub delay: f32,
    pub env: Adsr,
}

#[derive(Clone, Copy)]
pub struct SubPatch {
    pub wave: SubWave,
    /// Décalage en demi-tons, octave et pitch bend compris.
    pub semis: f32,
    /// Phase de départ, de 0 à 1.
    pub phase: f32,
}

#[derive(Clone, Copy)]
pub struct OscPatch {
    /// Décalage en demi-tons, pitch bend compris.
    pub semis: f32,
    /// Phase de départ, de 0 à 1.
    pub phase: f32,
    /// Nombre de voix d'unisson, de 1 à `MAX_UNISON`.
    pub unison: usize,
    /// Désaccord des voix extrêmes, en centièmes de demi-ton.
    pub detune: f32,
}

/// Réglages lissés, lus à chaque échantillon.
#[derive(Clone, Copy)]
pub struct Mix {
    pub osc: [OscMix; OSCS],
    pub source: [SourceMix; SOURCES],
    pub filter: [FilterMix; FILTERS],
}

#[derive(Clone, Copy)]
pub struct OscMix {
    pub position: f32,
    /// Largeur stéréo de l'unisson, de 0 à 1.
    pub width: f32,
    pub warp: Warp,
}

#[derive(Clone, Copy)]
pub struct SourceMix {
    pub level: f32,
    /// De -1 (gauche) à 1 (droite).
    pub pan: f32,
}

#[derive(Clone, Copy)]
pub struct FilterMix {
    /// Fréquence de coupure en hertz.
    pub cutoff: f32,
    pub resonance: f32,
    /// Effet de l'enveloppe des filtres sur la coupure, en demi-tons.
    pub amount: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub key: u8,
    pub channel: u8,
    pub host_id: Option<i32>,
}

impl Note {
    /// `None` vaut pour toutes les notes ou tous les canaux.
    fn matches(&self, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) -> bool {
        match (host_id, self.host_id) {
            (Some(a), Some(b)) => a == b,
            _ => key.is_none_or(|k| k == self.key) && channel.is_none_or(|c| c == self.channel),
        }
    }
}

/// Volume d'une source ou d'un groupe de sources dans une voix.
#[derive(Clone, Copy)]
struct VoiceVolume {
    /// Échantillons à attendre avant de démarrer.
    wait: f32,
    env: Envelope,
    done: bool,
}

impl VoiceVolume {
    fn new(p: &Volume, sample_rate: f32) -> Self {
        Self {
            wait: (p.delay * sample_rate).round(),
            env: Envelope::new(),
            done: false,
        }
    }

    fn release(&mut self) {
        // Touche relâchée pendant l'attente : la source ne sonnera pas. Sans cette ligne, elle sonnerait brièvement.
        self.done |= self.wait > 0.0;
        self.env.release();
    }

    /// Avance d'un échantillon ; vrai si la source produit du son.
    fn advance(&mut self, rates: &Rates) -> bool {
        if self.done {
            return false;
        }
        if self.wait > 0.0 {
            self.wait -= 1.0;
            return false;
        }
        self.done = !self.env.advance(rates);
        true
    }
}

/// Enveloppe de volume de la source `s`.
fn volume_of(s: usize) -> usize {
    (s + 1).saturating_sub(OSCS)
}

#[derive(Clone, Copy)]
struct Voice {
    note: Note,
    velocity: f32,
    /// Hauteur jouée en demi-tons MIDI ; rejoint `note.key` pendant un glissando.
    /// En `f64` : en `f32`, le pas d'un glissando lent s'arrondit à zéro et la note reste fausse.
    pitch: f64,
    /// Pas du glissando par échantillon, 0 à l'arrivée.
    slide: f64,
    phase: [[f32; MAX_UNISON]; OSCS],
    inc: [f32; OSCS],
    mip: [usize; OSCS],
    /// Deux dernières valeurs de chaque oscillateur, avant son niveau, la plus récente d'abord. Sert à la FM.
    last: [[f32; 2]; OSCS],
    sub_phase: f32,
    sub_inc: f32,
    sub_mip: usize,
    noise: [NoiseVoice; NOISES],
    /// Le premier volume est celui des oscillateurs ; il sert aussi de source de modulation.
    volume: [VoiceVolume; VOLUMES],
    filter_env: Envelope,
    /// Un par source : filtrer séparément puis additionner revient à filtrer la somme.
    filter: [Filter; SOURCES],
    modulation: VoiceMod,
    /// Touche relâchée, note tenue par la pédale.
    sustained: bool,
    /// Voix volée ou coupée : elle finit son fondu et ne répond plus aux notes.
    dying: bool,
    fade: f32,
    /// Ordre d'arrivée, pour voler la plus ancienne.
    age: u64,
}

impl Voice {
    fn go_to(&mut self, note: Note, glide_samples: f32) {
        self.note = note;
        let target = f64::from(note.key);
        if glide_samples >= 1.0 {
            self.slide = (target - self.pitch) / f64::from(glide_samples);
        } else {
            self.slide = 0.0;
            self.pitch = target;
        }
    }

    fn release(&mut self) {
        for volume in &mut self.volume {
            volume.release();
        }
        self.filter_env.release();
        self.modulation.release();
    }

    fn advance_glide(&mut self) {
        let target = f64::from(self.note.key);
        self.pitch += self.slide;
        if (target - self.pitch) * self.slide <= 0.0 {
            self.pitch = target;
            self.slide = 0.0;
        }
    }

    // shortcut: le niveau de table change d'un coup à chaque octave (vers 375, 750, 1500 Hz à 48 kHz), ce qui retire ou
    // rend les harmoniques au-dessus de 12 kHz environ. À fondre si un glissando ou un pitch bend le laisse entendre.
    fn tune(
        &mut self,
        p: &Patch,
        unison: &[Unison; OSCS],
        samples: &[Box<Sample>; NOISES],
        sample_rate: f32,
    ) {
        let pitch = self.pitch as f32;
        let inc = |semis: f32| 440.0 * ((pitch - 69.0 + semis) / 12.0).exp2() / sample_rate;
        for (o, unison) in unison.iter().enumerate() {
            self.inc[o] = inc(p.osc[o].semis + self.modulation.semis(o));
            // La voix la plus aiguë de l'unisson fixe la limite de bande.
            self.mip[o] = Wavetable::mip_level(self.inc[o] * unison.ratio[unison.voices - 1]);
        }
        self.sub_inc = inc(p.sub.semis + self.modulation.semis(SUB));
        self.sub_mip = Wavetable::mip_level(self.sub_inc);
        for (n, noise) in self.noise.iter_mut().enumerate() {
            let modulation = self.modulation.semis(NOISE + n);
            noise.tune(
                &p.noise[n],
                &samples[n],
                self.pitch,
                p.bend,
                modulation,
                sample_rate,
            );
        }
    }
}

/// Unisson d'un oscillateur, commun à toutes les voix.
#[derive(Clone, Copy)]
struct Unison {
    voices: usize,
    /// Rapports de fréquence, du plus grave au plus aigu.
    ratio: [f32; MAX_UNISON],
}

impl Unison {
    fn new(p: &OscPatch) -> Self {
        let voices = p.unison.clamp(1, MAX_UNISON);
        let mut ratio = [1.0; MAX_UNISON];
        for (u, r) in ratio[..voices].iter_mut().enumerate() {
            *r = (Self::spread(u, voices) * p.detune / 1200.0).exp2();
        }
        Self { voices, ratio }
    }

    /// Place de la voix `u` dans l'unisson, de -1 à 1.
    fn spread(u: usize, voices: usize) -> f32 {
        if voices == 1 {
            0.0
        } else {
            2.0 * u as f32 / (voices - 1) as f32 - 1.0
        }
    }

    /// Gains gauche et droite de chaque voix, à puissance constante. Au centre et sans unisson, le gain est 1 :
    /// le niveau dépend de la voix.
    fn gains(&self, pan: f32, width: f32) -> [[f32; 2]; MAX_UNISON] {
        let level = 1.0 / (self.voices as f32).sqrt();
        let mut gains = [[0.0; 2]; MAX_UNISON];
        for (u, g) in gains[..self.voices].iter_mut().enumerate() {
            let pan = pan + width * Self::spread(u, self.voices);
            *g = pan_gains(pan).map(|g| g * level);
        }
        gains
    }
}

/// Gains gauche et droite à puissance constante, 1 au centre.
fn pan_gains(pan: f32) -> [f32; 2] {
    let pan = pan.clamp(-1.0, 1.0);
    [(1.0 - pan).sqrt(), (1.0 + pan).sqrt()]
}

pub struct Engine {
    tables: [Box<Wavetable>; OSCS],
    /// Formes du sub : les tables des oscillateurs peuvent être remplacées.
    sub_table: Wavetable,
    samples: [Box<Sample>; NOISES],
    /// Les voix jouées (`MAX_VOICES` au plus) et celles qui finissent leur fondu.
    voices: [Option<Voice>; 2 * MAX_VOICES],
    sample_rate: f32,
    patch: Patch,
    unison: [Unison; OSCS],
    /// Fondu d'activation de chaque source, de 0 à 1.
    gate: [f32; SOURCES],
    /// Filtre et chaîne d'effets où passe chaque source. Ils ne changent que lorsque `gate` est à zéro.
    route: [(Route, usize); SOURCES],
    volume_rates: [Rates; VOLUMES],
    filter_rates: Rates,
    next_age: u64,
    /// Touches enfoncées en mode mono, la plus récente à la fin. Capacité réservée une fois pour toutes.
    held: Vec<Note>,
    /// Pédale de maintien, par canal.
    pedal: [bool; 16],
    /// Hauteur finale de la dernière note, départ du prochain glissando quand plus rien ne sonne.
    last_pitch: Option<f64>,
    noise: Generator,
    /// Notes terminées, à signaler à l'hôte. Vidée après chaque événement et chaque échantillon.
    ended: Vec<Note>,
    pub modulation: Modulator,
    /// Modulation des filtres des chaînes d'effets, en demi-tons : celle de la dernière note, gardée après sa fin. Ces
    /// filtres traitent le mélange des voix et ne peuvent en suivre qu'une.
    pub effect_cutoffs: [f32; COPIES],
}

impl Engine {
    pub fn new() -> Self {
        const OSC: OscPatch = OscPatch {
            semis: 0.0,
            phase: 0.0,
            unison: 1,
            detune: 0.0,
        };
        const NOISE: NoisePatch = NoisePatch {
            kind: NoiseKind::White,
            semis: 0.0,
            track: false,
            start: 0.0,
            repeat: true,
        };
        const ENV: Adsr = Adsr {
            attack: 0.001,
            decay: 0.1,
            sustain: 1.0,
            release: 0.05,
        };
        let mut engine = Self {
            tables: std::array::from_fn(|_| Box::default()),
            sub_table: Wavetable::new(),
            samples: std::array::from_fn(|_| Box::default()),
            voices: [None; 2 * MAX_VOICES],
            sample_rate: 44_100.0,
            patch: Patch {
                on: [true; SOURCES],
                osc: [OSC; OSCS],
                sub: SubPatch {
                    wave: SubWave::Sine,
                    semis: -12.0,
                    phase: 0.0,
                },
                noise: [NOISE; NOISES],
                bend: 0.0,
                volume: [Volume {
                    delay: 0.0,
                    env: ENV,
                }; VOLUMES],
                filter: [None; SOURCES],
                chain: [0; SOURCES],
                filter_env: ENV,
                mono: false,
                glide: 0.0,
            },
            unison: [Unison::new(&OSC); OSCS],
            gate: [0.0; SOURCES],
            route: [(None, 0); SOURCES],
            volume_rates: [Rates::default(); VOLUMES],
            filter_rates: Rates::default(),
            next_age: 0,
            held: Vec::with_capacity(MAX_HELD),
            pedal: [false; 16],
            last_pitch: None,
            noise: Generator::new(44_100.0),
            ended: Vec::with_capacity(MAX_ENDED),
            modulation: Modulator::default(),
            effect_cutoffs: [0.0; COPIES],
        };
        engine.prepare(&engine.patch.clone());
        engine
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.noise = Generator::new(sample_rate);
        self.modulation.set_sample_rate(sample_rate);
    }

    /// Remplace la table d'un oscillateur et rend l'ancienne, à libérer hors du thread audio.
    pub fn swap_table(&mut self, osc: usize, table: Box<Wavetable>) -> Box<Wavetable> {
        std::mem::replace(&mut self.tables[osc], table)
    }

    /// Remplace le sample d'un bruit et rend l'ancien, à libérer hors du thread audio.
    pub fn swap_sample(&mut self, noise: usize, sample: Box<Sample>) -> Box<Sample> {
        std::mem::replace(&mut self.samples[noise], sample)
    }

    /// Coupe tout sans fondu, quand l'hôte arrête le son.
    pub fn reset(&mut self) {
        self.voices = [None; 2 * MAX_VOICES];
        self.held.clear();
        self.pedal = [false; 16];
        self.last_pitch = None;
        self.ended.clear();
    }

    /// Une note terminée depuis le dernier appel, `None` quand toutes ont été lues.
    pub fn take_ended(&mut self) -> Option<Note> {
        self.ended.pop()
    }

    fn end(&mut self, note: Note) {
        // Jamais d'allocation sur le thread audio.
        if self.ended.len() < self.ended.capacity() {
            self.ended.push(note);
        }
    }

    /// Oublie les touches choisies du mode mono. Celles qui ne sonnent plus sont terminées ; pour les autres, la fin de
    /// leur voix le signalera.
    fn forget_held(&mut self, forget: impl Fn(&Note) -> bool) {
        let mut i = 0;
        while let Some(&note) = self.held.get(i) {
            if !forget(&note) {
                i += 1;
                continue;
            }
            self.held.remove(i);
            if !self.voices.iter().flatten().any(|v| v.note == note) {
                self.end(note);
            }
        }
    }

    /// Voix qui produisent du son, fondus compris.
    pub fn active_voices(&self) -> usize {
        self.voices.iter().flatten().count()
    }

    /// Voix qui répondent encore aux notes.
    fn playing(&mut self) -> impl Iterator<Item = &mut Voice> {
        self.voices.iter_mut().flatten().filter(|v| !v.dying)
    }

    fn glide_samples(&self) -> f32 {
        self.patch.glide * self.sample_rate
    }

    pub fn note_on(&mut self, key: u8, channel: u8, host_id: Option<i32>, velocity: f32) {
        let note = Note {
            key,
            channel,
            host_id,
        };
        if self.patch.mono {
            self.forget_held(|n| (n.key, n.channel) == (key, channel));
            let legato = !self.held.is_empty();
            if self.held.len() == MAX_HELD {
                let oldest = self.held[0];
                self.forget_held(|n| *n == oldest);
            }
            self.held.push(note);
            // Jeu lié : la voix change de hauteur sans relancer ses enveloppes.
            let glide = self.glide_samples();
            let voice = self
                .playing()
                .find(|v| legato && !v.filter_env.is_released())
                .map(|v| {
                    let old = v.note;
                    v.go_to(note, glide);
                    v.modulation.clear_host_offsets();
                    old
                });
            if let Some(old) = voice {
                if !self.held.contains(&old) {
                    self.end(old);
                }
                return;
            }
        }
        self.start_voice(note, velocity);
    }

    fn start_voice(&mut self, note: Note, velocity: f32) {
        let limit = if self.patch.mono { 1 } else { MAX_VOICES };
        while self.playing().count() >= limit {
            // Une note relâchée part d'abord, puis une note tenue par la pédale, puis la plus ancienne.
            let victim = self.playing().min_by_key(|v| {
                let rank = if v.filter_env.is_released() {
                    0
                } else if v.sustained {
                    1
                } else {
                    2
                };
                (rank, v.age)
            });
            if let Some(v) = victim {
                v.dying = true;
            }
        }
        let newest = self.voices.iter().flatten().max_by_key(|v| v.age);
        let from = newest.map(|v| v.pitch).or(self.last_pitch);

        let mut phase = [[0.0; MAX_UNISON]; OSCS];
        for (phases, osc) in phase.iter_mut().zip(&self.patch.osc) {
            for (u, phase) in phases.iter_mut().enumerate() {
                *phase = (osc.phase + u as f32 * UNISON_PHASE).fract();
            }
        }
        let mut voice = Voice {
            note,
            velocity,
            pitch: from.unwrap_or(f64::from(note.key)),
            slide: 0.0,
            phase,
            inc: [0.0; OSCS],
            mip: [0; OSCS],
            last: [[0.0; 2]; OSCS],
            sub_phase: self.patch.sub.phase.fract(),
            sub_inc: 0.0,
            sub_mip: 0,
            noise: std::array::from_fn(|n| NoiseVoice::new(&self.patch.noise[n], &self.samples[n])),
            volume: self
                .patch
                .volume
                .map(|p| VoiceVolume::new(&p, self.sample_rate)),
            filter_env: Envelope::new(),
            filter: [Filter::default(); SOURCES],
            modulation: VoiceMod::new(),
            sustained: false,
            dying: false,
            fade: 1.0,
            age: self.next_age,
        };
        voice.go_to(note, self.glide_samples());
        self.next_age += 1;
        // Une place libre, sinon le fondu le plus avancé.
        let slot = self.voices.iter_mut().min_by(|a, b| {
            let left = |v: &Option<Voice>| match v {
                None => 0.0,
                Some(v) if v.dying => v.fade,
                Some(_) => 2.0,
            };
            left(a).total_cmp(&left(b))
        });
        if let Some(old) = slot.and_then(|slot| slot.replace(voice)) {
            self.end(old.note);
        }
    }

    /// `None` vaut pour toutes les notes ou tous les canaux.
    pub fn note_off(&mut self, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) {
        self.forget_held(|n| n.matches(key, channel, host_id));
        // En mono, la touche encore enfoncée la plus récente reprend.
        let back = self.held.last().copied();
        let glide = self.glide_samples();
        let pedal = self.pedal;
        let mut replaced = None;
        for v in self.playing() {
            if !v.note.matches(key, channel, host_id) {
                continue;
            }
            if let Some(note) = back {
                // Une seule voix joue en mono.
                replaced = Some(v.note);
                v.go_to(note, glide);
                v.modulation.clear_host_offsets();
            } else if pedal.get(usize::from(v.note.channel)) == Some(&true) {
                v.sustained = true;
            } else {
                v.release();
            }
        }
        if let Some(note) = replaced {
            self.end(note);
        }
    }

    /// Relâche tout, pédale comprise.
    pub fn all_notes_off(&mut self) {
        self.pedal = [false; 16];
        self.note_off(None, None, None);
    }

    pub fn set_pedal(&mut self, channel: u8, down: bool) {
        let Some(pedal) = self.pedal.get_mut(usize::from(channel)) else {
            return;
        };
        *pedal = down;
        if !down {
            for v in self.playing() {
                if v.sustained && v.note.channel == channel {
                    v.sustained = false;
                    v.release();
                }
            }
        }
    }

    /// Coupe avec un fondu très court.
    pub fn choke(&mut self, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) {
        self.forget_held(|n| n.matches(key, channel, host_id));
        for v in self.playing() {
            if v.note.matches(key, channel, host_id) {
                v.dying = true;
            }
        }
    }

    /// Aftertouch polyphonique, de 0 à 1.
    pub fn pressure(
        &mut self,
        key: Option<u8>,
        channel: Option<u8>,
        host_id: Option<i32>,
        pressure: f32,
    ) {
        for v in self.playing() {
            if v.note.matches(key, channel, host_id) {
                v.modulation.pressure = pressure;
            }
        }
    }

    /// Modulation de la dernière note, enveloppe des filtres comprise dans les coupures. `amounts` est la course de
    /// cette enveloppe pour chaque filtre, en demi-tons.
    pub fn shown_modulation(&self, amounts: [f32; FILTERS]) -> Option<Offsets> {
        let voices = self.voices.iter().flatten().filter(|v| !v.dying);
        let voice = voices.max_by_key(|v| v.age)?;
        let mut offsets = voice.modulation.offsets();
        for (f, amount) in amounts.into_iter().enumerate() {
            offsets[Dest::Filter1Cutoff as usize + f] += amount * voice.filter_env.level;
        }
        Some(offsets)
    }

    /// Modulation d'un réglage par l'hôte pour une seule note, voir `HostTarget`.
    pub fn host_modulation(&mut self, host_id: i32, target: u32, offset: f32) {
        for v in self.playing() {
            if v.note.host_id == Some(host_id) {
                v.modulation.set_host_offset(target, offset);
            }
        }
    }

    /// À appeler avant de rendre un segment, donc après chaque événement.
    pub fn prepare(&mut self, p: &Patch) {
        if p.mono != self.patch.mono {
            // Les touches enfoncées ne se suivent pas de la même façon dans les deux modes.
            self.all_notes_off();
        }
        self.patch = *p;
        self.unison = p.osc.each_ref().map(Unison::new);
        self.volume_rates = p.volume.map(|v| Rates::new(&v.env, self.sample_rate));
        self.filter_rates = Rates::new(&p.filter_env, self.sample_rate);
        for v in self.voices.iter_mut().flatten() {
            v.tune(p, &self.unison, &self.samples, self.sample_rate);
        }
        // Sans note en cours, rien à fondre : la première garde toute son attaque.
        if self.active_voices() == 0 {
            self.gate = p.on.map(|on| if on { 1.0 } else { 0.0 });
            self.route = p.route();
        }
    }

    /// Rend un échantillon par chaîne d'effets, gauche et droite.
    pub fn tick(&mut self, mix: &Mix) -> [[f32; 2]; CHAINS] {
        let osc_gains: [_; OSCS] =
            std::array::from_fn(|o| self.unison[o].gains(mix.source[o].pan, mix.osc[o].width));
        let pans = mix.source.map(|m| pan_gains(m.pan));
        let fade_step = 1.0 / (FADE_SECONDS * self.sample_rate);
        let wanted = self.patch.route();
        for s in 0..SOURCES {
            let on = self.patch.on[s];
            let moving = self.route[s] != wanted[s];
            let step = if on && !moving { fade_step } else { -fade_step };
            self.gate[s] = (self.gate[s] + step).clamp(0.0, 1.0);
            if moving && self.gate[s] == 0.0 {
                self.route[s] = wanted[s];
                for v in self.voices.iter_mut().flatten() {
                    v.filter[s] = Filter::default();
                }
                // À zéro, une voix dont c'est la seule source serait terminée.
                if on {
                    self.gate[s] = fade_step;
                }
            }
        }
        let mut out = [[0.0; 2]; CHAINS];
        let update = self.modulation.tick();
        let mut newest = None;
        for slot in &mut self.voices {
            let Some(v) = slot else { continue };
            let update = update || !v.modulation.started();
            if update {
                self.modulation
                    .update(&mut v.modulation, v.volume[0].env.level, v.velocity);
            }
            v.modulation.advance();
            if newest < Some(v.age) {
                newest = Some(v.age);
                self.effect_cutoffs = v.modulation.effect_cutoffs();
            }
            if v.slide != 0.0 {
                v.advance_glide();
            }
            if update || v.slide != 0.0 {
                v.tune(&self.patch, &self.unison, &self.samples, self.sample_rate);
            }

            // Une voix dure tant qu'une de ses sources actives n'a pas fini.
            let mut alive = false;
            let sounding: [bool; VOLUMES] =
                std::array::from_fn(|i| v.volume[i].advance(&self.volume_rates[i]));
            v.filter_env.advance(&self.filter_rates);

            let mut coeffs: [Option<Coeffs>; FILTERS] = [None; FILTERS];
            if v.dying {
                v.fade -= fade_step;
            }
            let voice_gain = v.velocity * v.fade.max(0.0);
            for (s, m) in mix.source.iter().enumerate() {
                let volume = &v.volume[volume_of(s)];
                // L'oscillateur suivant module celui-ci, le dernier est modulé par le premier : `s` module donc le précédent.
                let modulates = s < OSCS && mix.osc[(s + OSCS - 1) % OSCS].warp.is_fm();
                if self.gate[s] == 0.0 && !modulates {
                    continue;
                }
                alive |= self.gate[s] > 0.0 && !volume.done;
                if !sounding[volume_of(s)] {
                    continue;
                }
                let mut x = [0.0; 2];
                if s < OSCS {
                    let unison = &self.unison[s];
                    let osc = &mix.osc[s];
                    let position = osc.position + v.modulation.position(s);
                    let modulator = v.last[(s + 1) % OSCS];
                    let mut sum = 0.0;
                    for u in 0..unison.voices {
                        let inc = v.inc[s] * unison.ratio[u];
                        // Au-dessus de Nyquist même la fondamentale se replierait.
                        if inc < 0.5 {
                            let phase = v.phase[s][u];
                            let table = &self.tables[s];
                            let y = osc
                                .warp
                                .read(table, position, v.mip[s], inc, phase, modulator);
                            sum += y;
                            x[0] += y * osc_gains[s][u][0];
                            x[1] += y * osc_gains[s][u][1];
                            let next = phase + inc;
                            v.phase[s][u] = if next >= 1.0 { next - 1.0 } else { next };
                        }
                    }
                    // Même puissance quel que soit l'unisson, comme dans `Unison::gains`.
                    v.last[s] = [sum / (unison.voices as f32).sqrt(), v.last[s][0]];
                    if self.gate[s] == 0.0 {
                        continue;
                    }
                } else {
                    if s >= NOISE {
                        let n = s - NOISE;
                        x = v.noise[n].tick(
                            &self.patch.noise[n],
                            &self.samples[n],
                            &mut self.noise,
                        );
                    } else if v.sub_inc < 0.5 {
                        let wave = self.patch.sub.wave;
                        x = [wave.sample(&self.sub_table, v.sub_mip, v.sub_phase); 2];
                        v.sub_phase = (v.sub_phase + v.sub_inc).fract();
                    }
                    x = [x[0] * pans[s][0], x[1] * pans[s][1]];
                }
                let (filter, chain) = self.route[s];
                if let Some((f, kind)) = filter {
                    let coeffs = coeffs[f].get_or_insert_with(|| {
                        let m = &mix.filter[f];
                        let semis = m.amount * v.filter_env.level + v.modulation.cutoff(f);
                        let cutoff = m.cutoff * (semis / 12.0).exp2() / self.sample_rate;
                        Coeffs::new(cutoff, m.resonance + v.modulation.resonance(f))
                    });
                    x = v.filter[s].process(kind, coeffs, x);
                }
                let level = (m.level + v.modulation.level(s)).clamp(0.0, 1.0);
                let gain = level * volume.env.level * self.gate[s] * voice_gain;
                out[chain][0] += x[0] * gain;
                out[chain][1] += x[1] * gain;
            }
            if v.dying {
                alive &= v.fade > 0.0;
            }
            if !alive {
                if v.age + 1 == self.next_age {
                    self.last_pitch = Some(v.pitch);
                }
                // Au plus une note par voix et par échantillon, dans la capacité réservée.
                if self.ended.len() < self.ended.capacity() {
                    self.ended.push(v.note);
                }
                *slot = None;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::params::ModParams;
    use crate::modulation::{HostTarget, Route as ModRoute, Source};
    use crate::warp::WarpMode;

    const SR: f32 = 48_000.0;
    const FULL: SourceMix = SourceMix {
        level: 1.0,
        pan: 0.0,
    };
    const OPEN: FilterMix = FilterMix {
        cutoff: 1_000.0,
        resonance: 0.0,
        amount: 0.0,
    };
    const LOW: Route = Some((0, FilterType::Low));
    const MUTE: SourceMix = SourceMix { level: 0.0, ..FULL };
    /// Oscillateur 1 seul, en sinus.
    const SINE: Mix = Mix {
        osc: [OscMix {
            position: 0.0,
            width: 0.0,
            warp: Warp::OFF,
        }; OSCS],
        source: [FULL, MUTE, MUTE, MUTE, MUTE, MUTE],
        filter: [OPEN; FILTERS],
    };
    const SAW: Mix = Mix {
        osc: [OscMix {
            position: 2.0 / 3.0,
            width: 0.0,
            warp: Warp::OFF,
        }; OSCS],
        ..SINE
    };

    /// Joue seulement ces sources, à plein niveau.
    fn only(sources: &[usize]) -> Mix {
        let source = std::array::from_fn(|s| if sources.contains(&s) { FULL } else { MUTE });
        Mix { source, ..SINE }
    }

    fn engine() -> Engine {
        let mut e = Engine::new();
        e.set_sample_rate(SR);
        e
    }

    /// Réglages de départ du moteur : maintien à 100 %, ni filtre, ni unisson, ni glissando.
    fn patch() -> Patch {
        Engine::new().patch
    }

    fn render_stereo(e: &mut Engine, patch: &Patch, mix: &Mix, samples: usize) -> Vec<[f32; 2]> {
        e.prepare(patch);
        // Somme des chaînes, comme à la sortie d'effets vides.
        let sum = |x: [[f32; 2]; CHAINS]| [0, 1].map(|c| x.iter().map(|x| x[c]).sum());
        (0..samples).map(|_| sum(e.tick(mix))).collect()
    }

    /// Canal gauche.
    fn render(e: &mut Engine, patch: &Patch, mix: &Mix, samples: usize) -> Vec<f32> {
        let x = render_stereo(e, patch, mix, samples);
        x.iter().map(|x| x[0]).collect()
    }

    fn keys(e: &mut Engine) -> Vec<u8> {
        let mut keys: Vec<u8> = e.playing().map(|v| v.note.key).collect();
        keys.sort();
        keys
    }

    /// Plus grand saut entre deux échantillons.
    fn jump(x: &[f32]) -> f32 {
        x.windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// Amplitude de la composante à `hz`.
    fn magnitude(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, s) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(SR);
            re += f64::from(*s) * a.cos();
            im += f64::from(*s) * a.sin();
        }
        (2.0 * re.hypot(im) / x.len() as f64) as f32
    }

    #[test]
    fn la4_sonne_a_440_hz_au_centre() {
        let mut e = engine();
        e.note_on(69, 0, None, 1.0);
        let x = render_stereo(&mut e, &patch(), &SINE, SR as usize);
        assert!(x.iter().all(|x| x[0] == x[1]));
        let x: Vec<f32> = x.iter().map(|x| x[0]).collect();
        assert!((magnitude(&x, 440.0) - 1.0).abs() < 0.01);
        assert!(magnitude(&x, 880.0) < 0.01);
    }

    #[test]
    fn un_oscillateur_muet_ou_desactive_module_le_precedent() {
        for carrier in 0..OSCS {
            for on in [true, false] {
                let modulator = (carrier + 1) % OSCS;
                let mut p = patch();
                p.osc[modulator].semis = 12.0;
                p.on[modulator] = on;
                p.on[carrier] = true;
                let mut e = engine();
                e.prepare(&p);
                e.note_on(69, 0, None, 1.0);
                let mut mix = only(&[carrier]);
                mix.osc[carrier].warp = Warp::new(WarpMode::Fm, 0.2);
                let x = render(&mut e, &p, &mix, SR as usize);
                assert!(magnitude(&x, 1320.0) > 0.1, "porteuse {carrier}, {on}");
            }
        }
    }

    #[test]
    fn les_oscillateurs_et_le_sub_s_accordent_separement() {
        let mut e = engine();
        e.note_on(69, 0, None, 1.0);
        let mut p = patch();
        p.osc[1].semis = 12.0;
        p.osc[2].semis = 24.0;
        let x = render(&mut e, &p, &only(&[0, 1, 2, SUB]), SR as usize);
        for hz in [220.0, 440.0, 880.0, 1760.0] {
            assert!(magnitude(&x, hz) > 0.98);
        }
    }

    #[test]
    fn la_dent_de_scie_ne_se_replie_pas_meme_en_unisson() {
        // Note 105 : 3520 Hz. La 7e harmonique (24640 Hz) se replierait à 23360 Hz.
        let mut e = engine();
        e.note_on(105, 0, None, 1.0);
        let x = render(&mut e, &patch(), &SAW, SR as usize);
        assert!(magnitude(&x, 7040.0) > 0.2);
        assert!(magnitude(&x, 23_360.0) < 0.001);

        // 5920 Hz : la 4e harmonique passe à 23680 Hz, mais dépasse Nyquist une fois désaccordée d'un demi-ton.
        let mut e = engine();
        e.note_on(114, 0, None, 1.0);
        let mut p = patch();
        p.osc[0].unison = 2;
        p.osc[0].detune = 100.0;
        let x = render(&mut e, &p, &SAW, SR as usize);
        let high = 440.0 * (46.0f32 / 12.0).exp2();
        assert!(magnitude(&x, high) > 0.2);
        assert!(magnitude(&x, SR - 4.0 * high) < 0.001);
    }

    #[test]
    fn l_unisson_desaccorde_et_garde_la_puissance() {
        let mut p = patch();
        p.osc[0].unison = 7;
        p.osc[0].detune = 50.0;
        let mut e = engine();
        e.note_on(69, 0, None, 1.0);
        let x = render(&mut e, &p, &SINE, 2 * SR as usize);
        for cents in [-50.0f32, 0.0, 50.0] {
            let hz = 440.0 * (cents / 1200.0).exp2();
            assert!((magnitude(&x, hz) - 1.0 / 7f32.sqrt()).abs() < 0.03);
        }
        assert!((rms(&x) - 0.5f32.sqrt()).abs() < 0.05);
    }

    #[test]
    fn panoramique_et_largeur() {
        let render = |pan, width, unison| {
            let mut p = patch();
            p.osc[0].unison = unison;
            p.osc[0].detune = 50.0;
            let mut mix = SINE;
            mix.osc[0].width = width;
            mix.source[0].pan = pan;
            let mut e = engine();
            e.note_on(69, 0, None, 1.0);
            let x = render_stereo(&mut e, &p, &mix, SR as usize);
            [0, 1].map(|c| x.iter().map(|x| x[c]).collect::<Vec<_>>())
        };
        let [left, right] = render(-1.0, 0.0, 1);
        assert_eq!(rms(&right), 0.0);
        assert!((rms(&left) - 1.0).abs() < 0.01, "puissance constante");
        // Largeur totale : la voix grave à gauche, la voix aiguë à droite.
        let [left, right] = render(0.0, 1.0, 2);
        let low = 440.0 * (-50.0f32 / 1200.0).exp2();
        assert!(magnitude(&left, low) > 0.9 && magnitude(&right, low) < 0.05);
        let [left, right] = render(0.0, 0.0, 2);
        assert_eq!(left, right);
    }

    #[test]
    fn la_phase_de_depart_decale_l_onde() {
        let mut p = patch();
        p.volume[0].env.attack = 1e-6;
        p.osc[0].phase = 0.25;
        let mut e = engine();
        e.prepare(&p);
        e.note_on(69, 0, None, 1.0);
        assert!((render(&mut e, &p, &SINE, 1)[0] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn le_bruit_couvre_le_spectre_sans_composante_continue() {
        let mut e = engine();
        e.note_on(69, 0, None, 1.0);
        let x = render(&mut e, &patch(), &only(&[NOISE]), SR as usize);
        assert!((rms(&x) - 1.0 / 3f32.sqrt()).abs() < 0.02);
        assert!((x.iter().sum::<f32>() / SR).abs() < 0.02);
        assert!(x.iter().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn l_enveloppe_du_filtre_ouvre_puis_referme_sans_couper_la_note() {
        let mut p = patch();
        p.filter[0] = LOW;
        p.filter_env = Adsr {
            attack: 0.001,
            decay: 0.1,
            sustain: 0.0,
            release: 0.05,
        };
        let mut mix = SAW;
        mix.filter[0].cutoff = 200.0;
        mix.filter[0].amount = 72.0;
        let mut e = engine();
        e.note_on(57, 0, None, 1.0);
        let x = render(&mut e, &p, &mix, SR as usize);
        let bright = |x: &[f32]| magnitude(x, 2_200.0);
        assert!(bright(&x[240..1200]) > 10.0 * bright(&x[43_200..]));
        assert_eq!(e.active_voices(), 1);
        assert!(magnitude(&x[24_000..], 220.0) > 0.2);
    }

    #[test]
    fn chaque_oscillateur_joue_sa_table_meme_d_une_seule_trame() {
        let mut e = engine();
        let mut saw = Wavetable::new();
        saw.frames = vec![saw.frames.swap_remove(2)];
        e.swap_table(1, Box::new(saw));
        e.note_on(69, 0, None, 1.0);
        for position in [0.0, 0.5, 1.0] {
            let mut mix = only(&[1]);
            mix.osc[1].position = position;
            let x = render(&mut e, &patch(), &mix, SR as usize);
            assert!(magnitude(&x, 880.0) > 0.3);
        }
        let x = render(&mut e, &patch(), &SINE, SR as usize);
        assert!(magnitude(&x, 880.0) < 0.01);
    }

    #[test]
    fn le_sub_reste_un_sinus_quand_les_tables_changent() {
        let mut e = engine();
        for o in 0..OSCS {
            let mut flat = Wavetable::new();
            for wave in flat.frames.iter_mut().flatten() {
                wave.fill(0.0);
            }
            e.swap_table(o, Box::new(flat));
        }
        e.note_on(69, 0, None, 1.0);
        let x = render(&mut e, &patch(), &only(&[SUB]), SR as usize);
        assert!((magnitude(&x, 220.0) - 1.0).abs() < 0.01);
        assert!(magnitude(&x, 440.0) < 0.01);
    }

    #[test]
    fn chaque_forme_du_sub_a_ses_harmoniques_sans_repliement() {
        // Amplitudes des harmoniques 1 à 4.
        let pi = std::f32::consts::PI;
        let pulse = |h: f32| 4.0 / (pi * h) * (pi * h / 4.0).sin() / 1.5;
        for (wave, want) in [
            (SubWave::Sine, [1.0, 0.0, 0.0, 0.0]),
            (SubWave::Triangle, [0.811, 0.0, 0.09, 0.0]),
            // 2 / (π h).
            (SubWave::Saw, [1.0, 2.0, 3.0, 4.0].map(|h| 2.0 / (pi * h))),
            (SubWave::Square, [1.273, 0.0, 0.424, 0.0]),
            (SubWave::Pulse, [pulse(1.0), pulse(2.0), pulse(3.0), 0.0]),
        ] {
            let mut p = patch();
            p.sub.wave = wave;
            let mut e = engine();
            e.note_on(69, 0, None, 1.0);
            let x = render(&mut e, &p, &only(&[SUB]), SR as usize);
            for (h, want) in want.into_iter().enumerate() {
                let got = magnitude(&x, 220.0 * (h + 1) as f32);
                assert!((got - want).abs() < 0.02, "{wave:?} {} : {got}", h + 1);
            }
            // 3520 Hz : la 7e harmonique se replierait à 23360 Hz.
            let mut e = engine();
            e.note_on(117, 0, None, 1.0);
            let x = render(&mut e, &p, &only(&[SUB]), SR as usize);
            assert!(magnitude(&x, 23_360.0) < 0.001, "{wave:?}");
        }
    }

    #[test]
    fn chaque_source_a_son_niveau_son_panoramique_et_suit_le_filtre_choisi() {
        for s in 0..SOURCES {
            let energy = |route: Route, pan: f32| {
                let mut p = patch();
                p.filter[s] = route;
                let mut mix = only(&[s]);
                mix.source[s].pan = pan;
                // Seul le filtre 3 est presque fermé.
                mix.filter = [FilterMix {
                    cutoff: 20_000.0,
                    ..OPEN
                }; FILTERS];
                mix.filter[2].cutoff = 20.0;
                let mut e = engine();
                e.note_on(69, 0, None, 1.0);
                let x = render_stereo(&mut e, &p, &mix, SR as usize / 2);
                [0, 1].map(|c| rms(&x.iter().map(|x| x[c]).collect::<Vec<_>>()))
            };
            let open = energy(None, 0.0)[0];
            for f in 0..FILTERS {
                let filtered = energy(Some((f, FilterType::Low)), 0.0)[0];
                assert_eq!(filtered < 0.5 * open, f == 2, "source {s}, filtre {f}");
            }
            let [left, right] = energy(None, 1.0);
            assert!(left == 0.0 && right > open, "source {s}");
        }
    }

    #[test]
    fn activer_ou_couper_une_source_ne_claque_pas() {
        let mut p = patch();
        let mut e = engine();
        e.note_on(33, 0, None, 1.0);
        let mix = only(&[0, SUB]);
        // 55 Hz : l'instant choisi tombe sur une crête.
        let mut x = render(&mut e, &p, &mix, 12_436);
        for on in [false, true] {
            p.on[0] = on;
            x.extend(render(&mut e, &p, &mix, 12_000));
        }
        assert!(jump(&x) < 0.03, "{}", jump(&x));
        assert!(magnitude(&x[14_000..24_000], 55.0) < 0.1);
    }

    #[test]
    fn changer_de_filtre_pendant_une_note_ne_claque_pas() {
        let mut p = patch();
        let mut e = engine();
        e.note_on(33, 0, None, 1.0);
        let mut mix = SINE;
        mix.filter[1].cutoff = 20.0;
        let mut x = render(&mut e, &p, &mix, 12_436);
        for route in [Some((1, FilterType::Low)), LOW, None] {
            p.filter[0] = route;
            x.extend(render(&mut e, &p, &mix, 12_000));
        }
        assert!(jump(&x) < 0.03, "{}", jump(&x));
        // Seule source de la voix : le passage par zéro ne la termine pas.
        assert_eq!(e.active_voices(), 1);
        assert!(magnitude(&x[14_000..24_000], 55.0) < 0.3);
        assert!(magnitude(&x[26_000..36_000], 55.0) > 0.9);
        assert!(magnitude(&x[38_000..48_000], 55.0) > 0.9);
    }

    #[test]
    fn chaque_source_sort_dans_sa_chaine_et_en_change_sans_claquer() {
        let mut p = patch();
        p.on = [true; SOURCES];
        p.chain = std::array::from_fn(|s| s % CHAINS);
        for s in 0..SOURCES {
            let mut e = engine();
            e.prepare(&p);
            e.note_on(69, 0, None, 1.0);
            let mix = only(&[s]);
            let mut energy = [0.0; CHAINS];
            for _ in 0..4_800 {
                for (sum, x) in energy.iter_mut().zip(e.tick(&mix)) {
                    *sum += x[0] * x[0];
                }
            }
            for (c, energy) in energy.into_iter().enumerate() {
                assert_eq!(energy > 0.0, c == p.chain[s], "source {s}, chaîne {c}");
            }
        }

        // Deux chaînes, une seule source : aucune des deux ne saute et la voix continue.
        let mut p = patch();
        let mut e = engine();
        e.prepare(&p);
        e.note_on(33, 0, None, 1.0);
        let mut sound = [vec![], vec![]];
        for chain in [0, 1] {
            p.chain[0] = chain;
            e.prepare(&p);
            for _ in 0..12_436 {
                let x = e.tick(&SINE);
                sound[0].push(x[0][0]);
                sound[1].push(x[1][0]);
            }
        }
        assert!(jump(&sound[0]) < 0.03 && jump(&sound[1]) < 0.03);
        assert!(rms(&sound[0][13_000..]) == 0.0 && rms(&sound[1][13_000..]) > 0.5);
        assert_eq!(e.active_voices(), 1);
    }

    #[test]
    fn un_filtre_partage_equivaut_a_filtrer_la_somme() {
        let mut p = patch();
        p.filter = [LOW; SOURCES];
        let run = |sources: &[usize]| {
            let mut e = engine();
            e.note_on(57, 0, None, 1.0);
            render(&mut e, &p, &only(sources), 4_800)
        };
        let (a, b, both) = (run(&[0]), run(&[SUB]), run(&[0, SUB]));
        for ((a, b), both) in a.iter().zip(&b).zip(&both) {
            assert!((a + b - both).abs() < 1e-4);
        }
    }

    #[test]
    fn le_sub_et_les_bruits_ont_leur_delai_et_leur_enveloppe() {
        for (s, volume) in [(SUB, 1), (NOISE, 2), (NOISE + 1, 3)] {
            let mut p = patch();
            p.volume[volume].delay = 0.25;
            // Les oscillateurs s'éteignent bien avant la fin du délai, sans emporter la voix.
            p.volume[0].env.decay = 0.01;
            p.volume[0].env.sustain = 0.0;
            p.on = std::array::from_fn(|i| i == 0 || i == s);
            let mix = only(&[s]);
            let mut e = engine();
            e.prepare(&p);
            e.note_on(69, 0, None, 1.0);
            let x = render(&mut e, &p, &mix, 24_000);
            assert!(x[..12_000].iter().all(|x| *x == 0.0), "source {s}");
            assert!(rms(&x[12_100..]) > 0.3, "source {s}");
            e.note_off(Some(69), None, None);
            render(&mut e, &p, &mix, 24_000);
            assert_eq!(e.active_voices(), 0);

            // Relâchée avant la fin du délai : la source ne sonne pas et la voix se termine.
            e.note_on(69, 0, None, 1.0);
            render(&mut e, &p, &mix, 4_800);
            e.note_off(Some(69), None, None);
            let x = render(&mut e, &p, &mix, 24_000);
            assert!(x.iter().all(|x| *x == 0.0));
            assert_eq!(e.active_voices(), 0);
        }
    }

    #[test]
    fn le_sample_demarre_a_la_fin_du_delai() {
        let mut p = patch();
        p.noise[1].kind = NoiseKind::Sample;
        p.noise[1].repeat = false;
        p.volume[3].delay = 0.1;
        p.volume[3].env.attack = 1e-6;
        let mut e = engine();
        let ramp = (1..=1_000).map(|i| [i as f32 / 1_000.0; 2]).collect();
        e.swap_sample(
            1,
            Box::new(Sample {
                frames: ramp,
                rate: SR,
            }),
        );
        e.prepare(&p);
        e.note_on(69, 0, None, 1.0);
        let x = render(&mut e, &p, &only(&[NOISE + 1]), 6_000);
        let first = x.iter().position(|x| *x != 0.0).unwrap();
        assert_eq!(first, 4_800);
        assert!(x[first] < 0.01 && x[first + 998] > 0.99);
    }

    #[test]
    fn un_fichier_wav_se_joue_a_sa_hauteur() {
        let dir = std::env::temp_dir().join(format!("rip-ost-{}-sample", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Le fichier annonce 44 100 Hz, le moteur tourne à 48 000 Hz.
        let sine: Vec<f32> = (0..88_200)
            .map(|i| (TAU * (i * 441 % 44_100) as f32 / 44_100.0).sin())
            .collect();
        std::fs::write(dir.join("la.wav"), crate::wav::tests::float_wav(&sine)).unwrap();
        let sample = crate::wavetables::load_from::<Sample>(&dir, "la.wav");
        std::fs::remove_dir_all(&dir).unwrap();
        let sample = sample.unwrap();
        assert_eq!((sample.rate, sample.frames.len()), (44_100.0, 88_200));

        let mut p = patch();
        p.noise[0].kind = NoiseKind::Sample;
        let mut e = engine();
        e.swap_sample(0, Box::new(sample));
        e.prepare(&p);
        e.note_on(72, 0, None, 1.0);
        let x = render(&mut e, &p, &only(&[NOISE]), SR as usize);
        assert!(magnitude(&x, 441.0) > 0.9);
        assert!(magnitude(&x, 480.0) < 0.05);
    }

    #[test]
    fn polyphonie_et_vol_de_la_plus_ancienne() {
        let mut e = engine();
        for k in 0..=MAX_VOICES as u8 {
            e.note_on(40 + k, 0, None, 1.0);
        }
        assert_eq!(keys(&mut e), (41..=56).collect::<Vec<_>>());
        // Une voix relâchée part avant une voix tenue par la pédale, qui part avant les touches enfoncées.
        e.note_off(Some(50), None, None);
        e.set_pedal(0, true);
        e.note_off(Some(45), None, None);
        e.note_on(100, 0, None, 1.0);
        assert!(!keys(&mut e).contains(&50));
        e.note_on(101, 0, None, 1.0);
        assert!(!keys(&mut e).contains(&45));
        assert!(keys(&mut e).contains(&41));
        // Bien plus de vols que de places : jamais plus de `MAX_VOICES` voix jouées.
        for k in 0..100 {
            e.note_on(k, 0, None, 1.0);
        }
        assert_eq!(keys(&mut e), (84..100).collect::<Vec<_>>());
        render(&mut e, &patch(), &SINE, 480);
        assert_eq!(e.active_voices(), MAX_VOICES, "les fondus sont finis");
    }

    /// Joue `action` sur une note grave tenue et compare le plus grand saut à celui de la note seule.
    fn sans_clic(p: &Patch, action: fn(&mut Engine)) {
        let mut e = engine();
        e.prepare(p);
        e.note_on(33, 0, None, 1.0);
        // 55 Hz : l'instant choisi tombe loin d'un passage par zéro.
        let steady = render(&mut e, p, &SINE, 12_436);
        assert!(steady.last().unwrap().abs() > 0.5);
        action(&mut e);
        let mut x = vec![*steady.last().unwrap()];
        x.extend(render(&mut e, p, &SINE, 4_800));
        assert!(jump(&x) < 0.03, "saut de {}", jump(&x));
    }

    #[test]
    fn ni_vol_ni_coupure_ni_jeu_mono_ne_claquent() {
        let mono = Patch {
            mono: true,
            ..patch()
        };
        sans_clic(&patch(), |e| e.choke(None, None, None));
        sans_clic(&patch(), |e| e.all_notes_off());
        // Jeu lié, puis note détachée pendant que la précédente s'éteint.
        sans_clic(&mono, |e| e.note_on(35, 0, None, 1.0));
        sans_clic(&mono, |e| {
            e.note_off(Some(33), None, None);
            e.note_on(35, 0, None, 0.2);
        });
        sans_clic(&patch(), |e| {
            // Des notes muettes prennent toutes les places.
            for k in 0..MAX_VOICES as u8 {
                e.note_on(100 + k % 20, 0, None, 0.0);
            }
        });
    }

    #[test]
    fn la_note_s_eteint_apres_le_relachement() {
        let mut e = engine();
        e.note_on(60, 0, Some(7), 1.0);
        render(&mut e, &patch(), &SINE, 4800);
        e.note_off(Some(60), Some(0), Some(8));
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(e.active_voices(), 1, "l'identifiant d'une autre voix");
        e.note_off(Some(60), Some(0), Some(7));
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
    }

    #[test]
    fn la_pedale_tient_les_notes_de_son_canal() {
        let mut e = engine();
        e.set_pedal(0, true);
        for (key, channel) in [(60, 0), (61, 0), (62, 1)] {
            e.note_on(key, channel, None, 1.0);
        }
        e.note_off(Some(60), Some(0), None);
        e.note_off(Some(62), Some(1), None);
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(keys(&mut e), [60, 61]);
        e.set_pedal(0, false);
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(keys(&mut e), [61], "la touche encore enfoncée reste");
        e.set_pedal(0, true);
        e.all_notes_off();
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
        // Canal hors limites : ignoré.
        e.set_pedal(200, true);
    }

    #[test]
    fn le_mono_revient_a_la_touche_encore_enfoncee() {
        let p = Patch {
            mono: true,
            ..patch()
        };
        let mut e = engine();
        e.prepare(&p);
        for (key, id) in [(60, 1), (64, 2), (67, 3)] {
            e.note_on(key, 0, Some(id), 1.0);
        }
        assert_eq!(keys(&mut e), [67]);
        // Relâcher une touche qui ne sonne pas ne change rien, et elle ne revient plus.
        e.note_off(Some(64), Some(0), Some(2));
        assert_eq!(keys(&mut e), [67]);
        e.note_off(Some(67), Some(0), Some(3));
        assert_eq!(keys(&mut e), [60]);
        let x = render(&mut e, &p, &SINE, SR as usize);
        assert!(magnitude(&x, 261.63) > 0.95);
        e.note_off(Some(60), Some(0), Some(1));
        render(&mut e, &p, &SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
        // Repasser en poly touche enfoncée ne laisse pas de note bloquée.
        e.note_on(60, 0, None, 1.0);
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
        // Plus de touches que de mémoire.
        e.prepare(&p);
        for key in 0..100 {
            e.note_on(key, 0, None, 1.0);
        }
        assert_eq!((keys(&mut e), e.held.len()), (vec![99], MAX_HELD));
    }

    #[test]
    fn le_glissando_part_de_la_note_precedente_et_arrive_juste() {
        for mono in [false, true] {
            let p = Patch {
                mono,
                glide: 0.1,
                ..patch()
            };
            let mut e = engine();
            e.prepare(&p);
            e.note_on(57, 0, None, 1.0);
            let x = render(&mut e, &p, &SINE, SR as usize);
            assert!(magnitude(&x, 220.0) > 0.98, "pas de glissando au départ");
            // Jeu lié en mono : c'est la dernière hauteur entendue qui compte.
            e.note_on(56, 0, None, 1.0);
            render(&mut e, &p, &SINE, SR as usize);
            e.note_off(Some(56), None, None);
            render(&mut e, &p, &SINE, SR as usize);
            e.note_off(Some(57), None, None);
            // Assez long pour que la première note se taise.
            render(&mut e, &p, &SINE, SR as usize);
            e.note_on(69, 0, None, 1.0);
            render(&mut e, &p, &SINE, 2_400);
            let pitch = e.playing().next().unwrap().pitch;
            let from = if mono { 57.0 } else { 56.0 };
            let half = (from + 69.0) / 2.0;
            assert!((pitch - half).abs() < 0.1, "à mi-chemin : {pitch}");
            render(&mut e, &p, &SINE, 2_500);
            let x = render(&mut e, &p, &SINE, SR as usize);
            assert!(magnitude(&x, 440.0) > 0.99);
        }
    }

    #[test]
    fn un_glissando_lent_arrive_juste_et_a_l_heure() {
        let p = Patch {
            mono: true,
            glide: 2.0,
            ..patch()
        };
        let mut e = Engine::new();
        e.set_sample_rate(192_000.0);
        e.prepare(&p);
        e.note_on(69, 0, None, 1.0);
        e.note_on(70, 0, None, 1.0);
        render(&mut e, &p, &SINE, 192_000);
        let half = e.playing().next().unwrap().pitch;
        assert!((half - 69.5).abs() < 0.01, "à mi-chemin : {half}");
        render(&mut e, &p, &SINE, 192_100);
        assert_eq!(e.playing().next().unwrap().pitch, 70.0);
    }

    #[test]
    fn un_retour_de_glissando_tres_court_arrive_juste() {
        let p = Patch {
            mono: true,
            glide: 0.5,
            ..patch()
        };
        let mut e = engine();
        e.prepare(&p);
        e.note_on(71, 0, None, 1.0);
        e.note_on(72, 0, None, 1.0);
        render(&mut e, &p, &SINE, 960);
        e.note_off(Some(72), None, None);
        render(&mut e, &p, &SINE, 24_100);
        assert_eq!(e.playing().next().unwrap().pitch, 71.0);
    }

    #[test]
    fn une_note_tenue_sans_maintien_se_termine() {
        let mut e = engine();
        e.note_on(60, 0, None, 1.0);
        let mut p = patch();
        for v in &mut p.volume {
            v.env.sustain = 0.0;
        }
        render(&mut e, &p, &SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
    }

    #[test]
    fn reglages_extremes_sans_valeur_infinie() {
        for (key, bend, cutoff, amount) in [
            (0, -50.0, 20.0, -96.0),
            (0, 50.0, 20_000.0, 96.0),
            (127, -50.0, 20.0, 96.0),
            (127, 50.0, 20_000.0, 96.0),
        ] {
            let osc = OscPatch {
                semis: bend,
                phase: 1.0,
                unison: 99,
                detune: 100.0,
            };
            let p = Patch {
                osc: [osc; OSCS],
                sub: SubPatch {
                    wave: SubWave::Pulse,
                    semis: bend,
                    phase: 1.0,
                },
                bend,
                filter: std::array::from_fn(|s| Some((s, FilterType::Low))),
                glide: 0.01,
                ..patch()
            };
            let mix = Mix {
                osc: [OscMix {
                    position: 1.0,
                    width: 1.0,
                    warp: Warp::OFF,
                }; OSCS],
                source: [SourceMix {
                    level: 1.0,
                    pan: 1.0,
                }; SOURCES],
                filter: [FilterMix {
                    cutoff,
                    resonance: 1.0,
                    amount,
                }; FILTERS],
            };
            for sample_rate in [44_100.0, 192_000.0] {
                let mut e = Engine::new();
                e.set_sample_rate(sample_rate);
                e.prepare(&p);
                e.note_on(64, 0, None, 1.0);
                e.note_on(key, 0, None, 1.0);
                let x = render_stereo(&mut e, &p, &mix, 9_600);
                assert!(x.iter().flatten().all(|s| s.abs() < 1_000.0));
            }
        }
    }

    /// Mesure, pas un test : `cargo test --release cout -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cout_processeur() {
        let all: Vec<usize> = (0..SOURCES).collect();
        for (count, unison, filters, mode) in [
            (2, 1, 0, WarpMode::Off),
            (2, 1, 1, WarpMode::Off),
            (2, 1, 2, WarpMode::Off),
            (2, MAX_UNISON, 1, WarpMode::Off),
            (6, 1, 1, WarpMode::Off),
            (6, 1, 6, WarpMode::Off),
            (6, MAX_UNISON, 1, WarpMode::Off),
            (6, MAX_UNISON, 1, WarpMode::Sync),
            (6, MAX_UNISON, 1, WarpMode::BendPlus),
            (6, MAX_UNISON, 1, WarpMode::Fm),
        ] {
            let sources = &all[..count];
            let mut p = patch();
            p.on = std::array::from_fn(|s| sources.contains(&s));
            p.osc = [OscPatch {
                unison,
                detune: 20.0,
                ..p.osc[0]
            }; OSCS];
            p.filter = std::array::from_fn(|s| match filters {
                0 => None,
                n => Some((s % n, FilterType::Low)),
            });
            let mix = Mix {
                osc: [OscMix {
                    warp: Warp::new(mode, 0.4),
                    ..SAW.osc[0]
                }; OSCS],
                source: [FULL; SOURCES],
                filter: [OPEN; FILTERS],
            };
            let mut e = engine();
            e.modulation.prepare(&ModParams::default().patch());
            e.prepare(&p);
            for k in 0..MAX_VOICES as u8 {
                e.note_on(40 + k, 0, None, 0.1);
            }
            let start = std::time::Instant::now();
            let x = render(&mut e, &p, &mix, 5 * SR as usize);
            let load = start.elapsed().as_secs_f32() * 100.0 / 5.0;
            println!(
                "{count} sources, unisson {unison}, {filters} filtre(s), {mode:?} : {load:.1} % d'un coeur ({})",
                rms(&x)
            );
        }
    }

    #[test]
    fn la_hauteur_se_module_note_par_note() {
        let mut e = engine();
        e.note_on(69, 0, Some(1), 1.0);
        e.note_on(57, 0, Some(2), 1.0);
        // Un quart de la plage de 48 demi-tons : une octave, pour la première note seulement.
        e.host_modulation(1, HostTarget::Semis(0).id(), 0.25);
        e.modulation.prepare(&ModParams::default().patch());
        let x = render(&mut e, &patch(), &SINE, SR as usize);
        assert!(magnitude(&x, 880.0) > 0.98);
        assert!(magnitude(&x, 220.0) > 0.98);
        assert!(magnitude(&x, 440.0) < 0.01);
    }

    #[test]
    fn la_matrice_module_le_niveau_la_coupure_et_la_resonance() {
        // Amplitude à 440 Hz d'une note de vélocité 1, coupure à 440 Hz.
        let level = |dest, amount| {
            let mut e = engine();
            e.note_on(69, 0, None, 1.0);
            let mut routes = ModParams::default().patch();
            routes.routes[0] = ModRoute {
                source: Source::Velocity,
                dest,
                amount,
            };
            e.modulation.prepare(&routes);
            let mut p = patch();
            p.filter[0] = LOW;
            let mut mix = SINE;
            mix.filter[0].cutoff = 440.0;
            magnitude(&render(&mut e, &p, &mix, SR as usize), 440.0)
        };
        let close = |x: f32, want: f32| assert!((x / want - 1.0).abs() < 0.05, "{x} {want}");
        close(level(Dest::Osc1Level, 0.0), 0.707);
        close(level(Dest::Osc1Level, -0.5), 0.354);
        // Un quart de 96 demi-tons : la coupure descend de deux octaves, soit 24 dB de moins.
        close(level(Dest::Filter1Cutoff, -0.25), 0.0625);
        close(level(Dest::Filter1Resonance, 1.0), 16.0);
    }

    #[test]
    fn les_filtres_des_effets_suivent_la_derniere_note() {
        let mut e = engine();
        let mut routes = ModParams::default().patch();
        routes.routes[0] = ModRoute {
            source: Source::Velocity,
            dest: Dest::EffectFilter2Cutoff,
            amount: 1.0,
        };
        e.modulation.prepare(&routes);
        let mut after = |key, velocity| {
            e.note_on(key, 0, None, velocity);
            render(&mut e, &patch(), &SINE, 10);
            e.effect_cutoffs
        };
        assert_eq!(after(60, 1.0)[..3], [0.0, 96.0, 0.0]);
        assert_eq!(after(64, 0.5)[1], 48.0);
        e.choke(None, None, None);
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
        assert_eq!(e.effect_cutoffs[1], 48.0);
    }

    fn ended(e: &mut Engine) -> Vec<i32> {
        let mut ids: Vec<i32> = std::iter::from_fn(|| e.take_ended())
            .filter_map(|n| n.host_id)
            .collect();
        ids.sort();
        ids
    }

    #[test]
    fn chaque_note_finie_est_signalee_une_fois() {
        let mut e = engine();
        for id in 0..=MAX_VOICES as i32 {
            e.note_on(60, 0, Some(id), 1.0);
        }
        assert!(ended(&mut e).is_empty(), "le fondu dure encore");
        render(&mut e, &patch(), &SINE, 4800);
        assert_eq!(ended(&mut e), [0], "voix volée");
        e.choke(None, None, Some(1));
        e.note_off(None, None, Some(2));
        render(&mut e, &patch(), &SINE, SR as usize);
        assert_eq!(ended(&mut e), [1, 2], "voix coupée et voix éteinte");
        // Toutes les places sont prises par des fondus : le plus avancé cède la sienne.
        let mut ids = Vec::new();
        for id in 100..200 {
            e.note_on(60, 0, Some(id), 1.0);
            ids.extend(ended(&mut e));
        }
        e.choke(None, None, None);
        render(&mut e, &patch(), &SINE, SR as usize);
        ids.extend(ended(&mut e));
        ids.sort();
        assert_eq!(ids, (3..=16).chain(100..200).collect::<Vec<_>>());
    }

    #[test]
    fn en_mono_chaque_note_finie_est_signalee_une_fois() {
        let mut e = engine();
        let mut p = patch();
        p.mono = true;
        e.prepare(&p);
        for (key, id) in [(60, 1), (64, 2), (67, 3)] {
            e.note_on(key, 0, Some(id), 1.0);
        }
        assert!(ended(&mut e).is_empty(), "les touches restent enfoncées");
        e.note_off(Some(64), None, Some(2));
        assert_eq!(ended(&mut e), [2], "touche relâchée sans sonner");
        e.note_off(Some(67), None, Some(3));
        assert_eq!(ended(&mut e), [3], "la note 1 reprend la voix");
        e.note_off(Some(60), None, Some(1));
        assert!(ended(&mut e).is_empty(), "le relâchement dure encore");
        render(&mut e, &p, &SINE, SR as usize);
        assert_eq!(ended(&mut e), [1]);
        // Plus de touches que la mémoire n'en garde.
        for id in 0..50 {
            e.note_on(30 + id as u8, 0, Some(id), 1.0);
        }
        e.all_notes_off();
        render(&mut e, &p, &SINE, SR as usize);
        assert_eq!(ended(&mut e), (0..50).collect::<Vec<_>>());
    }
}
