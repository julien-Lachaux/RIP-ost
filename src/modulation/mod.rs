//! Modulation : sources, matrice et destinations. Les valeurs sont calculées tous les `BLOCK` échantillons puis
//! interpolées. Aucune allocation ni verrou après `Modulator::default`.

pub mod lfo;
pub mod params;

use nice_plug::prelude::Enum;

use crate::dsp::OSCS;
use crate::envelope::{Adsr, Envelope, Rates};
use lfo::{Drawings, Lfo};

pub const LFOS: usize = 4;
pub const MACROS: usize = 4;
pub const ROUTES: usize = 16;
const ENVS: usize = 2;
const BLOCK: usize = 16;
/// Hauteur à 100 %, en demi-tons.
const PITCH_RANGE: f32 = 24.0;
/// Coupure à 100 %, en demi-tons, comme « Filtre Enveloppe ».
const CUTOFF_RANGE: f32 = 96.0;
/// Lissage des contrôleurs MIDI et des macros, en secondes.
const CONTROL_SMOOTHING: f32 = 0.005;

/// Les LFO vont de -1 à 1, les autres sources de 0 à 1.
#[derive(Enum, Clone, Copy, Debug, PartialEq)]
pub enum Source {
    #[id = "none"]
    #[name = "Aucune"]
    None,
    #[id = "env1"]
    #[name = "Enveloppe 1"]
    Env1,
    #[id = "env2"]
    #[name = "Enveloppe 2"]
    Env2,
    #[id = "env3"]
    #[name = "Enveloppe 3"]
    Env3,
    #[id = "lfo1"]
    #[name = "LFO 1"]
    Lfo1,
    #[id = "lfo2"]
    #[name = "LFO 2"]
    Lfo2,
    #[id = "lfo3"]
    #[name = "LFO 3"]
    Lfo3,
    #[id = "lfo4"]
    #[name = "LFO 4"]
    Lfo4,
    #[id = "velocity"]
    #[name = "Vélocité"]
    Velocity,
    #[id = "pressure"]
    #[name = "Aftertouch"]
    Pressure,
    #[id = "wheel"]
    #[name = "Molette"]
    Wheel,
    #[id = "macro1"]
    #[name = "Macro 1"]
    Macro1,
    #[id = "macro2"]
    #[name = "Macro 2"]
    Macro2,
    #[id = "macro3"]
    #[name = "Macro 3"]
    Macro3,
    #[id = "macro4"]
    #[name = "Macro 4"]
    Macro4,
}

/// À 100 %, une source parcourt toute la plage du réglage, ou celle que donne `Dest::range`.
#[derive(Enum, Clone, Copy, Debug, PartialEq)]
pub enum Dest {
    // Les variantes d'un même réglage se suivent, dans l'ordre des sources de `dsp`.
    #[id = "osc1_position"]
    #[name = "Osc 1 Position"]
    Osc1Position,
    #[id = "osc2_position"]
    #[name = "Osc 2 Position"]
    Osc2Position,
    #[id = "osc3_position"]
    #[name = "Osc 3 Position"]
    Osc3Position,
    #[id = "osc1_level"]
    #[name = "Osc 1 Niveau"]
    Osc1Level,
    #[id = "osc2_level"]
    #[name = "Osc 2 Niveau"]
    Osc2Level,
    #[id = "osc3_level"]
    #[name = "Osc 3 Niveau"]
    Osc3Level,
    #[id = "sub_level"]
    #[name = "Sub Niveau"]
    SubLevel,
    #[id = "noise1_level"]
    #[name = "Bruit 1 Niveau"]
    Noise1Level,
    #[id = "noise2_level"]
    #[name = "Bruit 2 Niveau"]
    Noise2Level,
    #[id = "osc1_pitch"]
    #[name = "Osc 1 Hauteur"]
    Osc1Pitch,
    #[id = "osc2_pitch"]
    #[name = "Osc 2 Hauteur"]
    Osc2Pitch,
    #[id = "osc3_pitch"]
    #[name = "Osc 3 Hauteur"]
    Osc3Pitch,
    #[id = "sub_pitch"]
    #[name = "Sub Hauteur"]
    SubPitch,
    #[id = "noise1_pitch"]
    #[name = "Bruit 1 Hauteur"]
    Noise1Pitch,
    #[id = "noise2_pitch"]
    #[name = "Bruit 2 Hauteur"]
    Noise2Pitch,
    #[id = "osc1_cutoff"]
    #[name = "Osc 1 Coupure"]
    Osc1Cutoff,
    #[id = "osc2_cutoff"]
    #[name = "Osc 2 Coupure"]
    Osc2Cutoff,
    #[id = "osc3_cutoff"]
    #[name = "Osc 3 Coupure"]
    Osc3Cutoff,
    #[id = "sub_cutoff"]
    #[name = "Sub Coupure"]
    SubCutoff,
    #[id = "noise1_cutoff"]
    #[name = "Bruit 1 Coupure"]
    Noise1Cutoff,
    #[id = "noise2_cutoff"]
    #[name = "Bruit 2 Coupure"]
    Noise2Cutoff,
    #[id = "osc1_resonance"]
    #[name = "Osc 1 Résonance"]
    Osc1Resonance,
    #[id = "osc2_resonance"]
    #[name = "Osc 2 Résonance"]
    Osc2Resonance,
    #[id = "osc3_resonance"]
    #[name = "Osc 3 Résonance"]
    Osc3Resonance,
    #[id = "sub_resonance"]
    #[name = "Sub Résonance"]
    SubResonance,
    #[id = "noise1_resonance"]
    #[name = "Bruit 1 Résonance"]
    Noise1Resonance,
    #[id = "noise2_resonance"]
    #[name = "Bruit 2 Résonance"]
    Noise2Resonance,
}

/// La dernière destination de la liste.
const DESTS: usize = Dest::Noise2Resonance as usize + 1;

impl Dest {
    fn range(self) -> f32 {
        let i = self as usize;
        if (Self::Osc1Pitch as usize..=Self::Noise2Pitch as usize).contains(&i) {
            PITCH_RANGE
        } else if (Self::Osc1Cutoff as usize..=Self::Noise2Cutoff as usize).contains(&i) {
            CUTOFF_RANGE
        } else {
            1.0
        }
    }
}

/// Réglages que l'hôte peut moduler note par note (CLAP), avec l'index de l'oscillateur ou de la macro.
#[derive(Clone, Copy)]
pub enum HostTarget {
    Position(usize),
    Level(usize),
    Semis(usize),
    Fine(usize),
    Macro(usize),
}

impl HostTarget {
    pub const COUNT: usize = 4 * OSCS + MACROS;

    pub const fn id(self) -> u32 {
        (match self {
            Self::Position(o) => o,
            Self::Level(o) => OSCS + o,
            Self::Semis(o) => 2 * OSCS + o,
            Self::Fine(o) => 3 * OSCS + o,
            Self::Macro(m) => 4 * OSCS + m,
        }) as u32
    }
}

#[derive(Clone, Copy)]
pub struct Route {
    pub source: Source,
    pub dest: Dest,
    pub amount: f32,
}

/// Réglages constants entre deux événements.
#[derive(Clone, Copy)]
pub struct ModPatch {
    pub envs: [Adsr; ENVS],
    pub lfos: [Lfo; LFOS],
    pub macros: [f32; MACROS],
    pub routes: [Route; ROUTES],
    /// Modulation globale de l'hôte, déjà comprise dans les réglages. La modulation par note la remplace.
    pub host_mono: [f32; HostTarget::COUNT],
}

/// État de modulation d'une voix.
#[derive(Clone, Copy)]
pub struct VoiceMod {
    envs: [Envelope; ENVS],
    lfo_phase: [f32; LFOS],
    pub pressure: f32,
    host: [Option<f32>; HostTarget::COUNT],
    value: [f32; DESTS],
    step: [f32; DESTS],
    started: bool,
}

impl VoiceMod {
    pub fn new() -> Self {
        Self {
            envs: [Envelope::new(); ENVS],
            lfo_phase: [0.0; LFOS],
            pressure: 0.0,
            host: [None; HostTarget::COUNT],
            value: [0.0; DESTS],
            step: [0.0; DESTS],
            started: false,
        }
    }

    pub fn release(&mut self) {
        for e in &mut self.envs {
            e.release();
        }
    }

    /// Modulation d'un réglage par l'hôte pour cette note, en valeur normalisée.
    pub fn set_host_offset(&mut self, id: u32, offset: f32) {
        if let Some(slot) = self.host.get_mut(id as usize)
            && offset.is_finite()
        {
            *slot = Some(offset);
        }
    }

    /// La voix change de note : les réglages de l'hôte visaient l'ancienne.
    pub fn clear_host_offsets(&mut self) {
        self.host = [None; HostTarget::COUNT];
    }

    pub fn started(&self) -> bool {
        self.started
    }

    /// Avance l'interpolation d'un échantillon.
    pub fn advance(&mut self) {
        for (v, s) in self.value.iter_mut().zip(self.step) {
            *v += s;
        }
    }

    /// À ajouter à la position de l'oscillateur.
    pub fn position(&self, osc: usize) -> f32 {
        self.value[Dest::Osc1Position as usize + osc]
    }

    /// À ajouter au niveau de la source.
    pub fn level(&self, source: usize) -> f32 {
        self.value[Dest::Osc1Level as usize + source]
    }

    /// À ajouter à la hauteur de la source, en demi-tons.
    pub fn semis(&self, source: usize) -> f32 {
        self.value[Dest::Osc1Pitch as usize + source]
    }

    /// À ajouter à la coupure du filtre de la source, en demi-tons.
    pub fn cutoff(&self, source: usize) -> f32 {
        self.value[Dest::Osc1Cutoff as usize + source]
    }

    /// À ajouter à la résonance du filtre de la source.
    pub fn resonance(&self, source: usize) -> f32 {
        self.value[Dest::Osc1Resonance as usize + source]
    }
}

pub struct Modulator {
    pub drawings: Drawings,
    sample_rate: f32,
    patch: Option<ModPatch>,
    rates: [Rates; ENVS],
    smoothing: f32,
    clock: usize,
    tempo: f64,
    /// Position dans le morceau en noires. Continue d'avancer à l'arrêt.
    beats: f64,
    free_phase: [f32; LFOS],
    /// Cibles des contrôleurs, puis valeurs lissées.
    pub wheel: f32,
    pub pressure: f32,
    wheel_now: f32,
    pressure_now: f32,
    macros_now: [f32; MACROS],
}

impl Default for Modulator {
    fn default() -> Self {
        let mut new = Self {
            drawings: Drawings::default(),
            sample_rate: 0.0,
            patch: None,
            rates: [Rates::default(); ENVS],
            smoothing: 1.0,
            clock: 0,
            tempo: 120.0,
            beats: 0.0,
            free_phase: [0.0; LFOS],
            wheel: 0.0,
            pressure: 0.0,
            wheel_now: 0.0,
            pressure_now: 0.0,
            macros_now: [0.0; MACROS],
        };
        new.set_sample_rate(44_100.0);
        new
    }
}

impl Modulator {
    fn control_rate(&self) -> f32 {
        self.sample_rate / BLOCK as f32
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.smoothing = 1.0 - (-1.0 / (CONTROL_SMOOTHING * self.control_rate())).exp();
    }

    /// `beats` : position en noires quand l'hôte joue. Les valeurs aberrantes sont ignorées.
    pub fn set_transport(&mut self, tempo: Option<f64>, beats: Option<f64>) {
        if let Some(t) = tempo.filter(|t| t.is_finite() && *t > 0.0) {
            self.tempo = t.min(1000.0);
        }
        if let Some(b) = beats.filter(|b| b.is_finite()) {
            self.beats = b;
        }
    }

    pub fn prepare(&mut self, patch: &ModPatch) {
        if self.patch.is_none() {
            self.macros_now = patch.macros;
        }
        self.rates = patch.envs.map(|e| Rates::new(&e, self.control_rate()));
        self.patch = Some(*patch);
    }

    /// Avance d'un échantillon ; `true` quand il faut appeler `update` sur chaque voix.
    pub fn tick(&mut self) -> bool {
        let update = self.clock == 0;
        self.clock = (self.clock + 1) % BLOCK;
        if update {
            let k = self.smoothing;
            self.wheel_now += (self.wheel - self.wheel_now) * k;
            self.pressure_now += (self.pressure - self.pressure_now) * k;
            if let Some(p) = self.patch {
                for (now, target) in self.macros_now.iter_mut().zip(p.macros) {
                    *now += (target - *now) * k;
                }
                for (phase, lfo) in self.free_phase.iter_mut().zip(p.lfos) {
                    *phase = (*phase + lfo.hz / (self.sample_rate / BLOCK as f32)).fract();
                }
            }
            self.beats += self.tempo / 60.0 * f64::from(BLOCK as f32 / self.sample_rate);
        }
        update
    }

    /// Calcule les cibles d'une voix pour le bloc qui commence. `env1` : enveloppe d'amplitude.
    pub fn update(&self, v: &mut VoiceMod, env1: f32, velocity: f32) {
        let Some(patch) = &self.patch else { return };
        for (env, rates) in v.envs.iter_mut().zip(&self.rates) {
            if !env.advance(rates) {
                env.level = 0.0;
            }
        }
        let lfos: [f32; LFOS] = std::array::from_fn(|i| {
            let lfo = patch.lfos[i];
            let phase = match (lfo.retrigger, lfo.sync.beats()) {
                (true, beats) => {
                    let hz = beats.map_or(lfo.hz, |b| (self.tempo / 60.0 / b) as f32);
                    let phase = v.lfo_phase[i];
                    v.lfo_phase[i] = (phase + hz / self.control_rate()).fract();
                    phase
                }
                (false, Some(beats)) => (self.beats / beats).rem_euclid(1.0) as f32,
                (false, None) => self.free_phase[i],
            };
            self.drawings.value(i, lfo.shape, phase)
        });
        let host = |t: HostTarget| {
            let i = t.id() as usize;
            v.host[i].map_or(0.0, |offset| offset - patch.host_mono[i])
        };
        let macro_value =
            |m: usize| (self.macros_now[m] + host(HostTarget::Macro(m))).clamp(0.0, 1.0);

        let mut target = [0.0; DESTS];
        for r in patch.routes.iter().filter(|r| r.amount != 0.0) {
            let source = match r.source {
                Source::None => continue,
                Source::Env1 => env1,
                Source::Env2 => v.envs[0].level,
                Source::Env3 => v.envs[1].level,
                Source::Lfo1 => lfos[0],
                Source::Lfo2 => lfos[1],
                Source::Lfo3 => lfos[2],
                Source::Lfo4 => lfos[3],
                Source::Velocity => velocity,
                Source::Pressure => v.pressure.max(self.pressure_now),
                Source::Wheel => self.wheel_now,
                Source::Macro1 => macro_value(0),
                Source::Macro2 => macro_value(1),
                Source::Macro3 => macro_value(2),
                Source::Macro4 => macro_value(3),
            };
            target[r.dest as usize] += source * r.amount * r.dest.range();
        }
        for o in 0..OSCS {
            target[Dest::Osc1Position as usize + o] += host(HostTarget::Position(o));
            target[Dest::Osc1Level as usize + o] += host(HostTarget::Level(o));
            // Plages de `OscParams` : 48 demi-tons entiers et 200 centièmes.
            target[Dest::Osc1Pitch as usize + o] +=
                (host(HostTarget::Semis(o)) * 48.0).round() + host(HostTarget::Fine(o)) * 2.0;
        }

        if v.started {
            for ((step, value), target) in v.step.iter_mut().zip(v.value).zip(target) {
                *step = (target - value) / BLOCK as f32;
            }
        } else {
            v.value = target;
            v.started = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lfo::{Shape, Sync};

    const SR: f32 = 48_000.0;

    fn patch(routes: &[(Source, Dest, f32)]) -> ModPatch {
        let mut p = params::ModParams::default().patch();
        for (slot, &(source, dest, amount)) in p.routes.iter_mut().zip(routes) {
            *slot = Route {
                source,
                dest,
                amount,
            };
        }
        p
    }

    fn modulator(p: &ModPatch) -> Modulator {
        let mut m = Modulator::default();
        m.set_sample_rate(SR);
        m.prepare(p);
        m
    }

    /// Avance une voix, enveloppe 1 à 0,5 et vélocité à 0,25.
    fn run(m: &mut Modulator, v: &mut VoiceMod, samples: usize) {
        for _ in 0..samples {
            if m.tick() || !v.started() {
                m.update(v, 0.5, 0.25);
            }
            v.advance();
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn chaque_source_atteint_sa_destination() {
        let mut p = patch(&[]);
        p.envs[0].sustain = 0.6;
        p.envs[1].sustain = 0.7;
        p.macros = [0.1, 0.2, 0.3, 0.4];
        for l in &mut p.lfos {
            l.shape = Shape::Square;
            l.hz = 0.01;
        }
        for (source, want) in [
            (Source::None, 0.0),
            (Source::Env1, 0.5),
            (Source::Env2, 0.6),
            (Source::Env3, 0.7),
            (Source::Lfo1, 1.0),
            (Source::Lfo2, 1.0),
            (Source::Lfo3, 1.0),
            (Source::Lfo4, 1.0),
            (Source::Velocity, 0.25),
            (Source::Pressure, 0.8),
            (Source::Wheel, 0.9),
            (Source::Macro1, 0.1),
            (Source::Macro2, 0.2),
            (Source::Macro3, 0.3),
            (Source::Macro4, 0.4),
        ] {
            p.routes[3] = Route {
                source,
                dest: Dest::Osc2Level,
                amount: -0.5,
            };
            let mut m = modulator(&p);
            (m.wheel, m.pressure) = (0.9, 0.8);
            let mut v = VoiceMod::new();
            run(&mut m, &mut v, SR as usize);
            assert!(close(v.level(1), want * -0.5), "{source:?} {}", v.level(1));
            assert_eq!((v.level(0), v.position(1), v.semis(1)), (0.0, 0.0, 0.0));
        }
    }

    #[test]
    fn les_connexions_s_additionnent_et_la_hauteur_est_en_demi_tons() {
        let p = patch(&[
            (Source::Velocity, Dest::Osc1Pitch, 1.0),
            (Source::Env1, Dest::Osc1Pitch, 0.5),
        ]);
        let mut v = VoiceMod::new();
        run(&mut modulator(&p), &mut v, 1);
        assert!(close(v.semis(0), 12.0));
    }

    #[test]
    fn un_lfo_synchronise_suit_le_tempo_et_la_position() {
        let mut p = patch(&[(Source::Lfo1, Dest::Osc1Position, 1.0)]);
        p.lfos[0].shape = Shape::SawUp;
        p.lfos[0].sync = Sync::Quarter;

        // Relancé par la note : une noire à 60 dure une seconde.
        let mut m = modulator(&p);
        m.set_transport(Some(60.0), Some(0.5));
        let mut v = VoiceMod::new();
        run(&mut m, &mut v, SR as usize / 4);
        assert!(close(v.position(0), -0.5), "{}", v.position(0));

        // Calé sur le morceau : la note prend le cycle en route, même avant le début (position négative).
        p.lfos[0].retrigger = false;
        for beats in [8.75, -0.25] {
            let mut m = modulator(&p);
            m.set_transport(Some(60.0), Some(beats));
            let mut v = VoiceMod::new();
            run(&mut m, &mut v, 1);
            assert!(close(v.position(0), 0.5), "{}", v.position(0));
        }
    }

    #[test]
    fn un_transport_aberrant_est_ignore() {
        let mut p = patch(&[(Source::Lfo1, Dest::Osc1Position, 1.0)]);
        p.lfos[0].sync = Sync::ThirtySecond;
        for tempo in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e300] {
            for retrigger in [false, true] {
                p.lfos[0].retrigger = retrigger;
                let mut m = modulator(&p);
                m.set_transport(Some(tempo), Some(tempo));
                let mut v = VoiceMod::new();
                run(&mut m, &mut v, 1000);
                assert!(v.position(0).abs() <= 1.01, "{tempo}");
            }
        }
    }

    #[test]
    fn la_modulation_par_note_remplace_la_globale() {
        let mut p = patch(&[(Source::Macro1, Dest::Osc2Level, 1.0)]);
        p.macros[0] = 0.5;
        p.host_mono[HostTarget::Position(0).id() as usize] = 0.1;
        let mut m = modulator(&p);
        let (mut modulated, mut other) = (VoiceMod::new(), VoiceMod::new());
        modulated.set_host_offset(HostTarget::Position(0).id(), 0.3);
        modulated.set_host_offset(HostTarget::Macro(0).id(), 0.25);
        modulated.set_host_offset(HostTarget::Semis(1).id(), 0.25);
        modulated.set_host_offset(HostTarget::Fine(1).id(), 0.25);
        // Ignorés : réglage inconnu et valeur non finie.
        modulated.set_host_offset(99, 1.0);
        modulated.set_host_offset(HostTarget::Level(0).id(), f32::NAN);
        run(&mut m, &mut modulated, 1);
        run(&mut m, &mut other, 1);
        assert!(close(modulated.position(0), 0.2));
        assert!(close(modulated.level(1), 0.75));
        assert!(close(modulated.semis(1), 12.5));
        assert_eq!(modulated.level(0), 0.0);
        assert_eq!(other.position(0), 0.0);
        assert!(close(other.level(1), 0.5));
    }

    #[test]
    fn chaque_destination_vise_sa_source() {
        for i in 0..DESTS {
            let dest = Dest::from_index(i);
            let p = patch(&[(Source::Velocity, dest, 1.0)]);
            let mut v = VoiceMod::new();
            run(&mut modulator(&p), &mut v, 1);
            let name = Dest::variants()[i];
            for (s, source) in ["Osc 1", "Osc 2", "Osc 3", "Sub", "Bruit 1", "Bruit 2"]
                .into_iter()
                .enumerate()
            {
                for (setting, got, full) in [
                    ("Niveau", v.level(s), 0.25),
                    ("Hauteur", v.semis(s), 0.25 * PITCH_RANGE),
                    ("Coupure", v.cutoff(s), 0.25 * CUTOFF_RANGE),
                    ("Résonance", v.resonance(s), 0.25),
                ] {
                    let want = if name == format!("{source} {setting}") {
                        full
                    } else {
                        0.0
                    };
                    assert_eq!(got, want, "{name} sur {source} {setting}");
                }
            }
        }
        assert_eq!(Dest::variants().len(), DESTS);
    }

    #[test]
    fn les_reglages_modules_par_l_hote_ont_des_numeros_distincts() {
        let mut ids: Vec<u32> = (0..MACROS).map(|m| HostTarget::Macro(m).id()).collect();
        for o in 0..OSCS {
            ids.extend([HostTarget::Position(o), HostTarget::Level(o)].map(HostTarget::id));
            ids.extend([HostTarget::Semis(o), HostTarget::Fine(o)].map(HostTarget::id));
        }
        ids.sort();
        assert_eq!(ids, (0..HostTarget::COUNT as u32).collect::<Vec<_>>());
    }

    #[test]
    fn un_saut_est_interpole() {
        let p = patch(&[(Source::Pressure, Dest::Osc1Level, 1.0)]);
        let mut m = modulator(&p);
        let mut v = VoiceMod::new();
        run(&mut m, &mut v, BLOCK);
        v.pressure = 1.0;
        let mut last = v.level(0);
        for _ in 0..BLOCK {
            run(&mut m, &mut v, 1);
            assert!(v.level(0) - last < 1.5 / BLOCK as f32);
            last = v.level(0);
        }
        assert!(close(last, 1.0));
    }
}
