//! Moteur audio : wavetable et voix. Aucune allocation après `Engine::new`.

use std::f32::consts::TAU;

use crate::envelope::{Adsr, Envelope, Rates};
use crate::modulation::{Modulator, VoiceMod};

pub const MAX_VOICES: usize = 16;

const TABLE_LEN: usize = 2048;
/// Le niveau `l` contient 2^l harmoniques, jusqu'à 1024.
const MIP_LEVELS: usize = 11;
const FRAMES: usize = 4;

/// Table d'ondes intégrée : sinus, triangle, dent de scie, carré. Chaque trame existe en versions limitées en bande
/// pour éviter le repliement dans l'aigu.
pub struct Wavetable {
    /// `[trame][niveau]`, avec un échantillon de garde pour l'interpolation.
    frames: Vec<Vec<[f32; TABLE_LEN + 1]>>,
}

impl Wavetable {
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
    fn mip_level(inc: f32) -> usize {
        let max_harmonics = (0.5 / inc.max(f32::MIN_POSITIVE)).clamp(1.0, 1024.0);
        max_harmonics.log2() as usize
    }

    /// `position` de 0 à 1 parcourt les trames, `phase` est dans [0, 1[.
    fn sample(&self, position: f32, level: usize, phase: f32) -> f32 {
        let x = phase * TABLE_LEN as f32;
        let i = (x as usize).min(TABLE_LEN - 1);
        let read = |frame: usize| {
            let t = &self.frames[frame][level];
            t[i] + (t[i + 1] - t[i]) * (x - i as f32)
        };
        let p = position.clamp(0.0, 1.0) * (FRAMES - 1) as f32;
        let frame = (p as usize).min(FRAMES - 2);
        let (a, b) = (read(frame), read(frame + 1));
        a + (b - a) * (p - frame as f32)
    }
}

/// Réglages constants entre deux événements.
#[derive(Clone, Copy)]
pub struct Patch {
    /// Décalage de chaque oscillateur en demi-tons, pitch bend compris.
    pub semis: [f32; 2],
    /// Durées en secondes, maintien de 0 à 1.
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

/// Réglages lissés, lus à chaque échantillon.
#[derive(Clone, Copy)]
pub struct OscMix {
    pub position: f32,
    pub level: f32,
}

/// Note d'une voix terminée, à signaler à l'hôte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndedNote {
    pub key: u8,
    pub channel: u8,
    pub host_id: Option<i32>,
}

#[derive(Clone, Copy)]
struct Voice {
    key: u8,
    channel: u8,
    host_id: Option<i32>,
    velocity: f32,
    phase: [f32; 2],
    inc: [f32; 2],
    mip: [usize; 2],
    env: Envelope,
    modulation: VoiceMod,
    /// Ordre d'arrivée, pour voler la plus ancienne.
    age: u64,
}

impl Voice {
    fn tune(&mut self, semis: [f32; 2], sample_rate: f32) {
        for (o, semis) in semis.into_iter().enumerate() {
            let hz = 440.0
                * ((f32::from(self.key) - 69.0 + semis + self.modulation.semis(o)) / 12.0).exp2();
            self.inc[o] = hz / sample_rate;
            self.mip[o] = Wavetable::mip_level(self.inc[o]);
        }
    }

    fn ended(&self) -> EndedNote {
        EndedNote {
            key: self.key,
            channel: self.channel,
            host_id: self.host_id,
        }
    }
}

pub struct Engine {
    table: Wavetable,
    voices: [Option<Voice>; MAX_VOICES],
    sample_rate: f32,
    rates: Rates,
    semis: [f32; 2],
    next_age: u64,
    /// Rangées par emplacement de voix : à vider après chaque événement et chaque échantillon.
    ended: [Option<EndedNote>; MAX_VOICES],
    pub modulation: Modulator,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            table: Wavetable::new(),
            voices: [None; MAX_VOICES],
            sample_rate: 44_100.0,
            rates: Rates::default(),
            semis: [0.0; 2],
            next_age: 0,
            ended: [None; MAX_VOICES],
            modulation: Modulator::default(),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.modulation.set_sample_rate(sample_rate);
    }

    pub fn reset(&mut self) {
        self.voices = [None; MAX_VOICES];
    }

    /// Une note terminée depuis le dernier appel, `None` quand toutes ont été lues.
    pub fn take_ended(&mut self) -> Option<EndedNote> {
        self.ended.iter_mut().find_map(Option::take)
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().flatten().count()
    }

    pub fn note_on(&mut self, key: u8, channel: u8, host_id: Option<i32>, velocity: f32) {
        // shortcut: une voix volée est coupée net (clic possible), à remplacer par un fondu court au jalon 1.
        let slot = (0..MAX_VOICES)
            .min_by_key(|&i| {
                self.voices[i].map_or((0, 0), |v| (if v.env.released() { 1 } else { 2 }, v.age))
            })
            .unwrap_or(0);
        self.ended[slot] = self.voices[slot].map(|v| v.ended());
        self.voices[slot] = Some(Voice {
            key,
            channel,
            host_id,
            velocity,
            phase: [0.0; 2],
            inc: [0.0; 2],
            mip: [0; 2],
            env: Envelope::default(),
            modulation: VoiceMod::default(),
            age: self.next_age,
        });
        self.next_age += 1;
    }

    /// `None` vaut pour toutes les notes ou tous les canaux.
    pub fn note_off(&mut self, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) {
        for v in self.voices.iter_mut().flatten() {
            if matches(v, key, channel, host_id) {
                v.env.release();
                v.modulation.release();
            }
        }
    }

    /// Coupe immédiatement.
    pub fn choke(&mut self, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) {
        for (slot, ended) in self.voices.iter_mut().zip(&mut self.ended) {
            if let Some(v) = slot.take_if(|v| matches(v, key, channel, host_id)) {
                *ended = Some(v.ended());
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
        for v in self.voices.iter_mut().flatten() {
            if matches(v, key, channel, host_id) {
                v.modulation.pressure = pressure;
            }
        }
    }

    /// Modulation d'un réglage par l'hôte pour une seule note, voir `HostTarget`.
    pub fn host_modulation(&mut self, host_id: i32, target: u32, offset: f32) {
        for v in self.voices.iter_mut().flatten() {
            if v.host_id == Some(host_id) {
                v.modulation.set_host_offset(target, offset);
            }
        }
    }

    /// À appeler avant de rendre un segment, donc après chaque événement.
    pub fn prepare(&mut self, p: &Patch) {
        let adsr = Adsr {
            attack: p.attack,
            decay: p.decay,
            sustain: p.sustain,
            release: p.release,
        };
        self.rates = Rates::new(adsr, self.sample_rate);
        self.semis = p.semis;
    }

    /// Rend un échantillon mono.
    pub fn tick(&mut self, mix: [OscMix; 2]) -> f32 {
        let mut out = 0.0;
        let update = self.modulation.tick();
        for (slot, ended) in self.voices.iter_mut().zip(&mut self.ended) {
            let Some(v) = slot else { continue };
            if update || !v.modulation.started() {
                self.modulation
                    .update(&mut v.modulation, v.env.value(), v.velocity);
                v.tune(self.semis, self.sample_rate);
            }
            v.modulation.advance();
            let mut sum = 0.0;
            for (o, m) in mix.iter().enumerate() {
                // Au-dessus de Nyquist même la fondamentale se replierait.
                if v.inc[o] < 0.5 {
                    let level = (m.level + v.modulation.level(o)).clamp(0.0, 1.0);
                    let position = m.position + v.modulation.position(o);
                    sum += level * self.table.sample(position, v.mip[o], v.phase[o]);
                    v.phase[o] = (v.phase[o] + v.inc[o]).fract();
                }
            }
            let alive = v.env.advance(&self.rates);
            out += sum * v.env.value() * v.velocity;
            if !alive {
                *ended = Some(v.ended());
                *slot = None;
            }
        }
        out
    }
}

fn matches(v: &Voice, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) -> bool {
    match (host_id, v.host_id) {
        (Some(a), Some(b)) => a == b,
        _ => key.is_none_or(|k| k == v.key) && channel.is_none_or(|c| c == v.channel),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::HostTarget;
    use crate::modulation::params::ModParams;

    const SR: f32 = 48_000.0;
    const PATCH: Patch = Patch {
        semis: [0.0; 2],
        attack: 0.001,
        decay: 0.1,
        sustain: 1.0,
        release: 0.05,
    };
    const SINE: [OscMix; 2] = [
        OscMix {
            position: 0.0,
            level: 1.0,
        },
        OscMix {
            position: 0.0,
            level: 0.0,
        },
    ];

    fn engine() -> Engine {
        let mut e = Engine::new();
        e.set_sample_rate(SR);
        e
    }

    fn render(e: &mut Engine, patch: &Patch, mix: [OscMix; 2], samples: usize) -> Vec<f32> {
        e.prepare(patch);
        (0..samples).map(|_| e.tick(mix)).collect()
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
    fn la4_sonne_a_440_hz() {
        let mut e = engine();
        e.note_on(69, 0, None, 1.0);
        let x = render(&mut e, &PATCH, SINE, SR as usize);
        assert!((magnitude(&x, 440.0) - 1.0).abs() < 0.01);
        assert!(magnitude(&x, 880.0) < 0.01);
    }

    #[test]
    fn les_deux_oscillateurs_s_accordent_separement() {
        let mut e = engine();
        e.note_on(69, 0, None, 1.0);
        let patch = Patch {
            semis: [0.0, 12.0],
            ..PATCH
        };
        let mix = [SINE[0]; 2];
        let x = render(&mut e, &patch, mix, SR as usize);
        assert!(magnitude(&x, 440.0) > 0.98);
        assert!(magnitude(&x, 880.0) > 0.98);
    }

    #[test]
    fn la_dent_de_scie_ne_se_replie_pas() {
        let mut e = engine();
        // Note 105 : 3520 Hz. La 7e harmonique (24640 Hz) se replierait à 23360 Hz.
        e.note_on(105, 0, None, 1.0);
        let mut mix = SINE;
        mix[0].position = 2.0 / 3.0;
        let x = render(&mut e, &PATCH, mix, SR as usize);
        assert!(magnitude(&x, 7040.0) > 0.2);
        assert!(magnitude(&x, 23_360.0) < 0.001);
    }

    #[test]
    fn polyphonie_et_vol_de_la_plus_ancienne() {
        let mut e = engine();
        for k in 0..=MAX_VOICES as u8 {
            e.note_on(40 + k, 0, None, 1.0);
        }
        assert_eq!(e.active_voices(), MAX_VOICES);
        assert!(!e.voices.iter().flatten().any(|v| v.key == 40));
        // Une voix relâchée part avant une voix tenue plus ancienne.
        e.note_off(Some(50), None, None);
        e.note_on(100, 0, None, 1.0);
        assert!(!e.voices.iter().flatten().any(|v| v.key == 50));
        assert!(e.voices.iter().flatten().any(|v| v.key == 41));
    }

    #[test]
    fn la_note_s_eteint_apres_le_relachement() {
        let mut e = engine();
        e.note_on(60, 0, Some(7), 1.0);
        render(&mut e, &PATCH, SINE, 4800);
        e.note_off(Some(60), Some(0), Some(8));
        render(&mut e, &PATCH, SINE, SR as usize);
        assert_eq!(e.active_voices(), 1, "l'identifiant d'une autre voix");
        e.note_off(Some(60), Some(0), Some(7));
        render(&mut e, &PATCH, SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
    }

    #[test]
    fn une_note_tenue_sans_maintien_se_termine() {
        let mut e = engine();
        e.note_on(60, 0, None, 1.0);
        let patch = Patch {
            sustain: 0.0,
            ..PATCH
        };
        render(&mut e, &patch, SINE, SR as usize);
        assert_eq!(e.active_voices(), 0);
    }

    #[test]
    fn reglages_extremes_sans_valeur_infinie() {
        let mut e = engine();
        for key in [0, 127] {
            for bend in [-50.0, 50.0] {
                e.note_on(key, 0, None, 1.0);
                let patch = Patch {
                    semis: [bend; 2],
                    sustain: 0.0,
                    ..PATCH
                };
                let mut mix = SINE;
                mix[0].position = 1.0;
                assert!(
                    render(&mut e, &patch, mix, 4800)
                        .iter()
                        .all(|s| s.is_finite())
                );
            }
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
        let x = render(&mut e, &PATCH, SINE, SR as usize);
        assert!(magnitude(&x, 880.0) > 0.98);
        assert!(magnitude(&x, 220.0) > 0.98);
        assert!(magnitude(&x, 440.0) < 0.01);
    }

    #[test]
    fn chaque_voix_terminee_est_signalee_une_fois() {
        let mut e = engine();
        let ended = |e: &mut Engine| std::iter::from_fn(|| e.take_ended()).count();
        for id in 0..=MAX_VOICES as i32 {
            e.note_on(60, 0, Some(id), 1.0);
        }
        assert_eq!(
            e.take_ended(),
            Some(EndedNote {
                key: 60,
                channel: 0,
                host_id: Some(0)
            }),
            "voix volée"
        );
        assert_eq!(ended(&mut e), 0);
        e.choke(None, None, Some(1));
        assert_eq!(ended(&mut e), 1, "voix coupée");
        e.note_off(None, None, Some(2));
        render(&mut e, &PATCH, SINE, SR as usize);
        assert_eq!(ended(&mut e), 1, "voix éteinte");
        e.choke(None, None, None);
        assert_eq!(ended(&mut e), MAX_VOICES - 2);
    }
}
