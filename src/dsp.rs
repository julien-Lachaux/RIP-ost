//! Moteur audio : wavetable, enveloppe, voix. Aucune dépendance au framework de plugin, aucune allocation après
//! `Engine::new`.

use std::f32::consts::TAU;

pub const MAX_VOICES: usize = 16;

pub const TABLE_LEN: usize = 2048;
/// Le niveau `l` contient 2^l harmoniques, jusqu'à 1024.
pub const MIP_LEVELS: usize = 11;
const FRAMES: usize = 4;
/// En dessous (-80 dB), une voix qui s'éteint est terminée.
const SILENCE: f32 = 1e-4;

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
    fn mip_level(inc: f32) -> usize {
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

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Attack,
    Decay,
    Release,
}

/// Coefficients de l'enveloppe par échantillon.
#[derive(Clone, Copy, Default)]
struct Rates {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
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
    stage: Stage,
    env: f32,
    /// Ordre d'arrivée, pour voler la plus ancienne.
    age: u64,
}

impl Voice {
    fn tune(&mut self, semis: [f32; 2], sample_rate: f32) {
        for (o, semis) in semis.into_iter().enumerate() {
            let hz = 440.0 * ((f32::from(self.key) - 69.0 + semis) / 12.0).exp2();
            self.inc[o] = hz / sample_rate;
            self.mip[o] = Wavetable::mip_level(self.inc[o]);
        }
    }

    /// Avance l'enveloppe ; `false` quand la voix est terminée.
    fn advance_env(&mut self, r: &Rates) -> bool {
        match self.stage {
            Stage::Attack => {
                self.env += r.attack;
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.env += (r.sustain - self.env) * r.decay;
                // Maintien nul : sans cette fin, l'enveloppe descend jusqu'aux nombres dénormaux.
                return self.env.max(r.sustain) > SILENCE;
            }
            Stage::Release => {
                self.env -= self.env * r.release;
                return self.env > SILENCE;
            }
        }
        true
    }
}

pub struct Engine {
    tables: [Box<Wavetable>; 2],
    voices: [Option<Voice>; MAX_VOICES],
    sample_rate: f32,
    rates: Rates,
    next_age: u64,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            tables: [0, 1].map(|_| Box::new(Wavetable::new())),
            voices: [None; MAX_VOICES],
            sample_rate: 44_100.0,
            rates: Rates::default(),
            next_age: 0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
    }

    /// Remplace la table d'un oscillateur et rend l'ancienne, à libérer hors du thread audio.
    pub fn swap_table(&mut self, osc: usize, table: Box<Wavetable>) -> Box<Wavetable> {
        std::mem::replace(&mut self.tables[osc], table)
    }

    pub fn reset(&mut self) {
        self.voices = [None; MAX_VOICES];
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().flatten().count()
    }

    pub fn note_on(&mut self, key: u8, channel: u8, host_id: Option<i32>, velocity: f32) {
        // shortcut: une voix volée est coupée net (clic possible), à remplacer par un fondu court au jalon 1.
        let slot = (0..MAX_VOICES)
            .min_by_key(|&i| {
                self.voices[i].map_or((0, 0), |v| {
                    (if v.stage == Stage::Release { 1 } else { 2 }, v.age)
                })
            })
            .unwrap_or(0);
        self.voices[slot] = Some(Voice {
            key,
            channel,
            host_id,
            velocity,
            phase: [0.0; 2],
            inc: [0.0; 2],
            mip: [0; 2],
            stage: Stage::Attack,
            env: 0.0,
            age: self.next_age,
        });
        self.next_age += 1;
    }

    /// `None` vaut pour toutes les notes ou tous les canaux.
    pub fn note_off(&mut self, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) {
        for v in self.voices.iter_mut().flatten() {
            if matches(v, key, channel, host_id) {
                v.stage = Stage::Release;
            }
        }
    }

    /// Coupe immédiatement.
    pub fn choke(&mut self, key: Option<u8>, channel: Option<u8>, host_id: Option<i32>) {
        for slot in &mut self.voices {
            if slot
                .as_ref()
                .is_some_and(|v| matches(v, key, channel, host_id))
            {
                *slot = None;
            }
        }
    }

    /// À appeler avant de rendre un segment, donc après chaque événement.
    pub fn prepare(&mut self, p: &Patch) {
        // En décroissance exponentielle, la durée affichée correspond à environ -43 dB.
        let decay_rate = |seconds: f32| 1.0 - (-5.0 / (seconds * self.sample_rate)).exp();
        self.rates = Rates {
            attack: 1.0 / (p.attack * self.sample_rate),
            decay: decay_rate(p.decay),
            sustain: p.sustain,
            release: decay_rate(p.release),
        };
        for v in self.voices.iter_mut().flatten() {
            v.tune(p.semis, self.sample_rate);
        }
    }

    /// Rend un échantillon mono.
    pub fn tick(&mut self, mix: [OscMix; 2]) -> f32 {
        let mut out = 0.0;
        for slot in &mut self.voices {
            let Some(v) = slot else { continue };
            let mut sum = 0.0;
            for (o, m) in mix.iter().enumerate() {
                // Au-dessus de Nyquist même la fondamentale se replierait.
                if v.inc[o] < 0.5 {
                    sum += m.level * self.tables[o].sample(m.position, v.mip[o], v.phase[o]);
                    v.phase[o] = (v.phase[o] + v.inc[o]).fract();
                }
            }
            let alive = v.advance_env(&self.rates);
            out += sum * v.env * v.velocity;
            if !alive {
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
    fn chaque_oscillateur_joue_sa_table_meme_d_une_seule_trame() {
        let mut e = engine();
        let mut saw = Wavetable::new();
        saw.frames = vec![saw.frames.swap_remove(2)];
        e.swap_table(1, Box::new(saw));
        e.note_on(69, 0, None, 1.0);
        for position in [0.0, 0.5, 1.0] {
            let mut mix = [SINE[1], SINE[0]];
            mix[1].position = position;
            let x = render(&mut e, &PATCH, mix, SR as usize);
            assert!(magnitude(&x, 880.0) > 0.3);
        }
        let x = render(&mut e, &PATCH, SINE, SR as usize);
        assert!(magnitude(&x, 880.0) < 0.01);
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
}
