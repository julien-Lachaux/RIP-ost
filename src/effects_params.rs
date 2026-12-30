//! Paramètres des effets. Les `id` et les préfixes sont enregistrés dans les projets : ne jamais les renommer.

use std::array::from_fn;
use std::sync::Arc;

use nice_plug::prelude::*;

use crate::effects::{
    CHAINS, COPIES, ChorusSettings, CompSettings, DelaySettings, DistortionSettings, EqSettings,
    FilterSettings, Kind, MAX_DELAY, ReverbSettings, SLOTS, Settings,
};
use crate::filter::FilterType;
use crate::params;
use crate::params::{percent, seconds, volume};

/// `COPIES` exemplaires de chaque effet, tous absents au départ.
///
/// Les chaînes se partagent ces exemplaires : `chain` donne celle de l'effet, `position` sa place dedans : 0 pour un effet absent, sinon l'ordre croissant, trous permis. Ajouter un
/// effet revient à donner à un exemplaire libre une place après les autres, le retirer à la remettre à 0. Comme ses
/// réglages ne changent pas de paramètre, son automation le suit quand on le déplace.
#[derive(Params)]
pub struct EffectsParams {
    #[nested(array, group = "Chaîne")]
    pub chains: [ChainParams; CHAINS],
    #[nested(array, group = "Distorsion")]
    pub distortion: [DistortionParams; COPIES],
    #[nested(array, group = "Chorus")]
    pub chorus: [ChorusParams; COPIES],
    #[nested(array, group = "Delay")]
    pub delay: [DelayParams; COPIES],
    #[nested(array, group = "Réverbération")]
    pub reverb: [ReverbParams; COPIES],
    #[nested(array, group = "Égaliseur")]
    pub eq: [EqParams; COPIES],
    #[nested(array, group = "Compresseur")]
    pub comp: [CompParams; COPIES],
    #[nested(array, group = "Filtre effet")]
    pub filter: [FilterParams; COPIES],
}

/// Nommé « Filtre effet » pour l'hôte, qui montre aussi les filtres des voix.
#[derive(Params)]
pub struct FilterParams {
    #[id = "fxfilter_position"]
    pub position: IntParam,
    #[id = "fxfilter_chain"]
    pub chain: IntParam,
    #[id = "fxfilter_on"]
    pub on: BoolParam,
    #[id = "fxfilter_type"]
    pub kind: EnumParam<FilterType>,
    #[id = "fxfilter_cutoff"]
    pub cutoff: FloatParam,
    #[id = "fxfilter_resonance"]
    pub resonance: FloatParam,
    #[id = "fxfilter_mix"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct ChainParams {
    /// Vrai pour une chaîne ajoutée, même vide.
    #[id = "chain_present"]
    pub present: BoolParam,
    #[id = "chain_volume"]
    pub volume: FloatParam,
}

#[derive(Params)]
pub struct DistortionParams {
    #[id = "dist_position"]
    pub position: IntParam,
    #[id = "dist_chain"]
    pub chain: IntParam,
    #[id = "dist_on"]
    pub on: BoolParam,
    #[id = "dist_drive"]
    pub drive: FloatParam,
    #[id = "dist_mix"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct ChorusParams {
    #[id = "chorus_position"]
    pub position: IntParam,
    #[id = "chorus_chain"]
    pub chain: IntParam,
    #[id = "chorus_on"]
    pub on: BoolParam,
    #[id = "chorus_rate"]
    pub rate: FloatParam,
    #[id = "chorus_depth"]
    pub depth: FloatParam,
    #[id = "chorus_mix"]
    pub mix: FloatParam,
}

/// Durée du delay : libre, ou une fraction de ronde au tempo de l'hôte. 1/4 vaut une noire.
#[derive(Enum, Clone, Copy, Debug, PartialEq)]
pub enum Division {
    #[id = "free"]
    #[name = "Libre"]
    Free,
    #[id = "1_1"]
    #[name = "1/1"]
    Whole,
    #[id = "1_2"]
    #[name = "1/2"]
    Half,
    #[id = "1_4d"]
    #[name = "1/4 pointé"]
    QuarterDotted,
    #[id = "1_4"]
    #[name = "1/4"]
    Quarter,
    #[id = "1_4t"]
    #[name = "1/4 triolet"]
    QuarterTriplet,
    #[id = "1_8d"]
    #[name = "1/8 pointé"]
    EighthDotted,
    #[id = "1_8"]
    #[name = "1/8"]
    Eighth,
    #[id = "1_8t"]
    #[name = "1/8 triolet"]
    EighthTriplet,
    #[id = "1_16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "1_32"]
    #[name = "1/32"]
    ThirtySecond,
}

impl Division {
    /// Durée au tempo donné, `None` en durée libre. Trop longue pour le delay, elle est divisée par deux jusqu'à tenir :
    /// l'écho reste dans le rythme.
    fn seconds(self, tempo: f64) -> Option<f32> {
        let beats = match self {
            Self::Free => return None,
            Self::Whole => 4.0,
            Self::Half => 2.0,
            Self::QuarterDotted => 1.5,
            Self::Quarter => 1.0,
            Self::QuarterTriplet => 2.0 / 3.0,
            Self::EighthDotted => 0.75,
            Self::Eighth => 0.5,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::Sixteenth => 0.25,
            Self::ThirtySecond => 0.125,
        };
        let mut seconds = beats * 60.0 / tempo.max(1.0);
        while seconds > f64::from(MAX_DELAY) {
            seconds /= 2.0;
        }
        Some(seconds as f32)
    }
}

#[derive(Params)]
pub struct DelayParams {
    #[id = "delay_position"]
    pub position: IntParam,
    #[id = "delay_chain"]
    pub chain: IntParam,
    #[id = "delay_on"]
    pub on: BoolParam,
    #[id = "delay_time"]
    pub time: FloatParam,
    #[id = "delay_sync"]
    pub sync: EnumParam<Division>,
    #[id = "delay_feedback"]
    pub feedback: FloatParam,
    #[id = "delay_mix"]
    pub mix: FloatParam,
}

impl DelayParams {
    pub fn seconds(&self, tempo: f64) -> f32 {
        let synced = self.sync.value().seconds(tempo);
        synced.unwrap_or_else(|| self.time.value())
    }
}

#[derive(Params)]
pub struct ReverbParams {
    #[id = "reverb_position"]
    pub position: IntParam,
    #[id = "reverb_chain"]
    pub chain: IntParam,
    #[id = "reverb_on"]
    pub on: BoolParam,
    #[id = "reverb_decay"]
    pub decay: FloatParam,
    #[id = "reverb_damping"]
    pub damping: FloatParam,
    #[id = "reverb_mix"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct EqParams {
    #[id = "eq_position"]
    pub position: IntParam,
    #[id = "eq_chain"]
    pub chain: IntParam,
    #[id = "eq_on"]
    pub on: BoolParam,
    #[id = "eq_low"]
    pub low: FloatParam,
    #[id = "eq_freq"]
    pub freq: FloatParam,
    #[id = "eq_mid"]
    pub mid: FloatParam,
    #[id = "eq_high"]
    pub high: FloatParam,
}

#[derive(Params)]
pub struct CompParams {
    #[id = "comp_position"]
    pub position: IntParam,
    #[id = "comp_chain"]
    pub chain: IntParam,
    #[id = "comp_on"]
    pub on: BoolParam,
    #[id = "comp_threshold"]
    pub threshold: FloatParam,
    #[id = "comp_ratio"]
    pub ratio: FloatParam,
    #[id = "comp_attack"]
    pub attack: FloatParam,
    #[id = "comp_release"]
    pub release: FloatParam,
    #[id = "comp_makeup"]
    pub makeup: FloatParam,
}

impl Default for EffectsParams {
    fn default() -> Self {
        Self {
            chains: from_fn(|n| ChainParams {
                present: BoolParam::new(format!("Chaîne {} Présente", n + 1), n == 0)
                    .non_automatable(),
                volume: volume(format!("Chaîne {} Volume", n + 1), 1.0),
            }),
            distortion: copies("Distorsion", |name, position, chain, on| DistortionParams {
                position,
                chain,
                on,
                drive: decibels(format!("{name} Gain"), 12.0, 0.0, 36.0),
                mix: percent(format!("{name} Dosage"), 1.0),
            }),
            chorus: copies("Chorus", |name, position, chain, on| ChorusParams {
                position,
                chain,
                on,
                rate: hertz(format!("{name} Vitesse"), 0.5, 0.05, 5.0),
                depth: percent(format!("{name} Profondeur"), 0.5),
                mix: percent(format!("{name} Dosage"), 0.5),
            }),
            delay: copies("Delay", |name, position, chain, on| DelayParams {
                position,
                chain,
                on,
                time: seconds(&format!("{name} Durée"), 0.375, 0.001, MAX_DELAY),
                sync: EnumParam::new(format!("{name} Synchro"), Division::Free),
                feedback: FloatParam::new(
                    format!("{name} Réinjection"),
                    0.4,
                    FloatRange::Linear {
                        min: 0.0,
                        max: 0.95,
                    },
                )
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
                mix: percent(format!("{name} Dosage"), 0.3),
            }),
            reverb: copies("Réverbération", |name, position, chain, on| {
                ReverbParams {
                    position,
                    chain,
                    on,
                    decay: seconds(&format!("{name} Durée"), 2.0, 0.2, 20.0),
                    damping: percent(format!("{name} Amortissement"), 0.5),
                    mix: percent(format!("{name} Dosage"), 0.25),
                }
            }),
            eq: copies("Égaliseur", |name, position, chain, on| EqParams {
                position,
                chain,
                on,
                low: decibels(format!("{name} Grave (200 Hz)"), 0.0, -18.0, 18.0),
                freq: hertz(format!("{name} Fréquence médium"), 1000.0, 20.0, 18_000.0),
                mid: decibels(format!("{name} Médium"), 0.0, -18.0, 18.0),
                high: decibels(format!("{name} Aigu (5 kHz)"), 0.0, -18.0, 18.0),
            }),
            comp: copies("Compresseur", |name, position, chain, on| CompParams {
                position,
                chain,
                on,
                threshold: decibels(format!("{name} Seuil"), -18.0, -60.0, 0.0),
                ratio: FloatParam::new(
                    format!("{name} Rapport"),
                    4.0,
                    FloatRange::Skewed {
                        min: 1.0,
                        max: 20.0,
                        factor: 0.4,
                    },
                )
                .with_value_to_string(formatters::v2s_compression_ratio(1))
                .with_string_to_value(formatters::s2v_compression_ratio()),
                attack: seconds(&format!("{name} Attaque"), 0.01, 0.001, 0.2),
                release: seconds(&format!("{name} Relâchement"), 0.15, 0.01, 2.0),
                makeup: decibels(format!("{name} Gain de sortie"), 0.0, 0.0, 24.0),
            }),
            filter: copies("Filtre effet", |name, position, chain, on| FilterParams {
                position,
                chain,
                on,
                kind: EnumParam::new(format!("{name} Type"), FilterType::Low).non_automatable(),
                cutoff: hertz(format!("{name} Coupure"), 2_000.0, 20.0, 20_000.0),
                resonance: percent(format!("{name} Résonance"), 0.0),
                mix: percent(format!("{name} Dosage"), 1.0),
            }),
        }
    }
}

/// Chaîne d'un effet ou d'une source, à partir de 1.
pub fn chain(name: &str) -> IntParam {
    let range = IntRange::Linear {
        min: 1,
        max: CHAINS as i32,
    };
    IntParam::new(format!("{name} Chaîne"), 1, range)
}

/// Construit les exemplaires d'un type, nommés « Delay 1 », « Delay 2 »…
fn copies<T>(kind: &str, build: impl Fn(&str, IntParam, IntParam, BoolParam) -> T) -> [T; COPIES] {
    from_fn(|n| {
        let name = format!("{kind} {}", n + 1);
        let position = IntParam::new(
            format!("{name} Position"),
            0,
            IntRange::Linear {
                min: 0,
                max: SLOTS as i32,
            },
        )
        .with_value_to_string(Arc::new(|p| match p {
            0 => "Absent".into(),
            p => p.to_string(),
        }))
        .with_string_to_value(Arc::new(|text| match text.trim() {
            text if text.eq_ignore_ascii_case("absent") => Some(0),
            text => text.parse().ok(),
        }))
        .non_automatable();
        let chain = chain(&name).non_automatable();
        let on = BoolParam::new(format!("{name} Actif"), true);
        build(&name, position, chain, on)
    })
}

/// Réglages d'un exemplaire, quel que soit son type.
pub struct EffectParams<'a> {
    pub position: &'a IntParam,
    pub chain: &'a IntParam,
    pub on: &'a BoolParam,
    /// Nom court et paramètre de chaque réglage.
    pub knobs: Vec<(&'static str, &'a FloatParam)>,
}

impl EffectsParams {
    pub fn get(&self, kind: Kind, n: usize) -> EffectParams<'_> {
        macro_rules! effect {
            ($p:expr, $($name:literal $knob:ident),*) => {{
                let p = &$p[n];
                EffectParams {
                    position: &p.position,
                    chain: &p.chain,
                    on: &p.on,
                    knobs: vec![$(($name, &p.$knob)),*],
                }
            }};
        }
        match kind {
            Kind::Distortion => effect!(self.distortion, "Gain" drive, "Dosage" mix),
            Kind::Chorus => effect!(self.chorus, "Vitesse" rate, "Profondeur" depth, "Dosage" mix),
            Kind::Delay => effect!(self.delay, "Durée" time, "Réinjection" feedback, "Dosage" mix),
            Kind::Reverb => effect!(self.reverb, "Durée" decay, "Amortiss." damping, "Dosage" mix),
            Kind::Equalizer => {
                effect!(self.eq, "Grave" low, "Fréq. méd." freq, "Médium" mid, "Aigu" high)
            }
            Kind::Compressor => {
                effect!(self.comp, "Seuil" threshold, "Rapport" ratio, "Attaque" attack, "Relâche" release, "Gain sortie" makeup)
            }
            Kind::Filter => {
                effect!(self.filter, "Coupure" cutoff, "Résonance" resonance, "Dosage" mix)
            }
        }
    }

    /// Le lissage est fait par les effets. `tempo` en noires par minute.
    pub fn settings(&self, tempo: f64) -> Settings {
        let mut chains = [0; SLOTS];
        let mut position = [0; SLOTS];
        let mut mix = [0.0; SLOTS];
        let mut place =
            |kind: Kind, n: usize, p: &IntParam, chain: &IntParam, on: &BoolParam, amount: f32| {
                position[kind.slot(n)] = p.value() as u8;
                chains[kind.slot(n)] = chain.value() as u8 - 1;
                mix[kind.slot(n)] = if on.value() { amount } else { 0.0 };
            };
        for n in 0..COPIES {
            let p = &self.distortion[n];
            place(
                Kind::Distortion,
                n,
                &p.position,
                &p.chain,
                &p.on,
                p.mix.value(),
            );
            let p = &self.chorus[n];
            place(Kind::Chorus, n, &p.position, &p.chain, &p.on, p.mix.value());
            let p = &self.delay[n];
            place(Kind::Delay, n, &p.position, &p.chain, &p.on, p.mix.value());
            let p = &self.reverb[n];
            place(Kind::Reverb, n, &p.position, &p.chain, &p.on, p.mix.value());
            let p = &self.eq[n];
            place(Kind::Equalizer, n, &p.position, &p.chain, &p.on, 1.0);
            let p = &self.comp[n];
            place(Kind::Compressor, n, &p.position, &p.chain, &p.on, 1.0);
            let p = &self.filter[n];
            place(Kind::Filter, n, &p.position, &p.chain, &p.on, p.mix.value());
        }
        Settings {
            chain: chains,
            volume: from_fn(|n| self.chains[n].volume.value()),
            position,
            mix,
            distortion: from_fn(|n| DistortionSettings {
                drive_db: self.distortion[n].drive.value(),
            }),
            chorus: from_fn(|n| ChorusSettings {
                hz: self.chorus[n].rate.value(),
                depth: self.chorus[n].depth.value(),
            }),
            delay: from_fn(|n| DelaySettings {
                seconds: self.delay[n].seconds(tempo),
                feedback: self.delay[n].feedback.value(),
            }),
            reverb: from_fn(|n| ReverbSettings {
                decay: self.reverb[n].decay.value(),
                damping: self.reverb[n].damping.value(),
            }),
            eq: from_fn(|n| EqSettings {
                low_db: self.eq[n].low.value(),
                mid_hz: self.eq[n].freq.value(),
                mid_db: self.eq[n].mid.value(),
                high_db: self.eq[n].high.value(),
            }),
            comp: from_fn(|n| CompSettings {
                threshold_db: self.comp[n].threshold.value(),
                ratio: self.comp[n].ratio.value(),
                attack: self.comp[n].attack.value(),
                release: self.comp[n].release.value(),
                makeup_db: self.comp[n].makeup.value(),
            }),
            filter: from_fn(|n| FilterSettings {
                kind: self.filter[n].kind.value(),
                cutoff: self.filter[n].cutoff.value(),
                resonance: self.filter[n].resonance.value(),
            }),
        }
    }
}

fn decibels(name: String, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit(" dB")
        .with_step_size(0.1)
}

fn hertz(name: String, default: f32, min: f32, max: f32) -> FloatParam {
    let factor = FloatRange::skew_factor(-2.0);
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor })
        .with_value_to_string(params::hertz())
        .with_string_to_value(formatters::s2v_f32_hz_then_khz())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use nice_plug::prelude::{Param, ParamFlags, Params};

    use super::Division;
    use crate::effects::{CHAINS, COPIES, Kind, SLOTS};
    use crate::params::SynthParams;

    #[test]
    fn les_identifiants_sont_uniques() {
        let map = SynthParams::default().param_map();
        let ids: HashSet<_> = map.iter().map(|(id, ..)| id).collect();
        assert_eq!(ids.len(), map.len());
        let last = format!("comp_attack_{COPIES}");
        for id in [
            "attack",
            "release",
            "gain",
            "position_1",
            "dist_position_1",
            &last,
        ] {
            assert!(ids.contains(&id.to_string()), "{id} absent de {ids:?}");
        }
    }

    #[test]
    fn la_chaine_est_vide_par_defaut() {
        let params = SynthParams::default().effects;
        let s = params.settings(120.0);
        assert_eq!(s.position, [0; SLOTS]);
        assert_eq!(s.chain, [0; SLOTS]);
        assert_eq!(s.volume, [1.0; CHAINS]);
        let position = &params.delay[1].position;
        assert!(position.flags().contains(ParamFlags::NON_AUTOMATABLE));
        assert_eq!(position.to_string(), "Absent");
        assert_eq!(params.delay[1].time.name(), "Delay 2 Durée");
    }

    #[test]
    fn chaque_reglage_arrive_a_son_exemplaire() {
        let params = SynthParams::default().effects;
        let s = params.settings(120.0);
        // Les dosages par défaut diffèrent d'un type à l'autre.
        let mixes = [1.0, 0.5, 0.3, 0.25, 1.0, 1.0, 1.0];
        for (kind, expected) in Kind::ALL.into_iter().zip(mixes) {
            for n in 0..COPIES {
                assert_eq!(s.mix[kind.slot(n)], expected, "{kind:?} {n}");
            }
        }
    }

    #[test]
    fn la_duree_du_delay_suit_le_tempo_en_synchro() {
        // Libre par défaut : un preset ou un projet d'avant la synchro garde sa durée, quel que soit le tempo.
        let params = SynthParams::default().effects;
        for tempo in [60.0, 174.0] {
            assert_eq!(params.settings(tempo).delay[0].seconds, 0.375);
        }
        let close = |division: Division, tempo, expected: f32| {
            let seconds = division.seconds(tempo).unwrap();
            assert!((seconds - expected).abs() < 1e-6, "{division:?} {seconds}");
        };
        close(Division::Quarter, 120.0, 0.5);
        close(Division::EighthDotted, 120.0, 0.375);
        close(Division::EighthTriplet, 100.0, 0.2);
        close(Division::Whole, 120.0, 2.0);
        // 2,67 s ne tiennent pas : une blanche à la place d'une ronde.
        close(Division::Whole, 90.0, 4.0 / 3.0);
        // Un tempo absurde ne bloque pas le calcul.
        close(Division::Whole, 0.0, 1.875);
    }
}
