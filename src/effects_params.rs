//! Paramètres des effets. Les `id` et les préfixes sont enregistrés dans les projets : ne jamais les renommer.

use nice_plug::prelude::*;

use crate::effects::{MAX_DELAY, Settings};
use crate::params::{percent, seconds};

/// Tous les effets sont coupés par défaut.
#[derive(Params)]
pub struct EffectsParams {
    #[nested(id_prefix = "dist", group = "Distorsion")]
    pub distortion: DistortionParams,
    #[nested(id_prefix = "chorus", group = "Chorus")]
    pub chorus: ChorusParams,
    #[nested(id_prefix = "delay", group = "Delay")]
    pub delay: DelayParams,
    #[nested(id_prefix = "reverb", group = "Réverbération")]
    pub reverb: ReverbParams,
    #[nested(id_prefix = "eq", group = "Égaliseur")]
    pub eq: EqParams,
    #[nested(id_prefix = "comp", group = "Compresseur")]
    pub comp: CompParams,
}

#[derive(Params)]
pub struct DistortionParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "drive"]
    pub drive: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct ChorusParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct DelayParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "time"]
    pub time: FloatParam,
    #[id = "feedback"]
    pub feedback: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct ReverbParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "damping"]
    pub damping: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct EqParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "low"]
    pub low: FloatParam,
    #[id = "freq"]
    pub freq: FloatParam,
    #[id = "mid"]
    pub mid: FloatParam,
    #[id = "high"]
    pub high: FloatParam,
}

#[derive(Params)]
pub struct CompParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "threshold"]
    pub threshold: FloatParam,
    #[id = "ratio"]
    pub ratio: FloatParam,
    #[id = "attack"]
    pub attack: FloatParam,
    #[id = "release"]
    pub release: FloatParam,
    #[id = "makeup"]
    pub makeup: FloatParam,
}

impl Default for EffectsParams {
    fn default() -> Self {
        let on = |name: &str| BoolParam::new(name, false);
        Self {
            distortion: DistortionParams {
                on: on("Distorsion"),
                drive: decibels("Distorsion Gain", 12.0, 0.0, 36.0),
                mix: percent("Distorsion Dosage", 1.0),
            },
            chorus: ChorusParams {
                on: on("Chorus"),
                rate: hertz("Chorus Vitesse", 0.5, 0.05, 5.0),
                depth: percent("Chorus Profondeur", 0.5),
                mix: percent("Chorus Dosage", 0.5),
            },
            delay: DelayParams {
                on: on("Delay"),
                time: seconds("Delay Durée", 0.375, 0.001, MAX_DELAY),
                feedback: FloatParam::new(
                    "Delay Réinjection",
                    0.4,
                    FloatRange::Linear {
                        min: 0.0,
                        max: 0.95,
                    },
                )
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
                mix: percent("Delay Dosage", 0.3),
            },
            reverb: ReverbParams {
                on: on("Réverbération"),
                decay: seconds("Réverbération Durée", 2.0, 0.2, 20.0),
                damping: percent("Réverbération Amortissement", 0.5),
                mix: percent("Réverbération Dosage", 0.25),
            },
            eq: EqParams {
                on: on("Égaliseur"),
                low: decibels("Égaliseur Grave (200 Hz)", 0.0, -18.0, 18.0),
                freq: hertz("Égaliseur Fréquence médium", 1000.0, 20.0, 18_000.0),
                mid: decibels("Égaliseur Médium", 0.0, -18.0, 18.0),
                high: decibels("Égaliseur Aigu (5 kHz)", 0.0, -18.0, 18.0),
            },
            comp: CompParams {
                on: on("Compresseur"),
                threshold: decibels("Compresseur Seuil", -18.0, -60.0, 0.0),
                ratio: FloatParam::new(
                    "Compresseur Rapport",
                    4.0,
                    FloatRange::Skewed {
                        min: 1.0,
                        max: 20.0,
                        factor: 0.4,
                    },
                )
                .with_value_to_string(formatters::v2s_compression_ratio(1))
                .with_string_to_value(formatters::s2v_compression_ratio()),
                attack: seconds("Compresseur Attaque", 0.01, 0.001, 0.2),
                release: seconds("Compresseur Relâchement", 0.15, 0.01, 2.0),
                makeup: decibels("Compresseur Gain de sortie", 0.0, 0.0, 24.0),
            },
        }
    }
}

impl EffectsParams {
    /// Le lissage est fait par les effets.
    pub fn settings(&self) -> Settings {
        let Self {
            distortion,
            chorus,
            delay,
            reverb,
            eq,
            comp,
        } = self;
        let amount = |on: &BoolParam, mix: f32| if on.value() { mix } else { 0.0 };
        Settings {
            distortion_mix: amount(&distortion.on, distortion.mix.value()),
            drive_db: distortion.drive.value(),
            chorus_mix: amount(&chorus.on, chorus.mix.value()),
            chorus_hz: chorus.rate.value(),
            chorus_depth: chorus.depth.value(),
            delay_mix: amount(&delay.on, delay.mix.value()),
            delay_seconds: delay.time.value(),
            delay_feedback: delay.feedback.value(),
            reverb_mix: amount(&reverb.on, reverb.mix.value()),
            reverb_decay: reverb.decay.value(),
            reverb_damping: reverb.damping.value(),
            eq_mix: amount(&eq.on, 1.0),
            eq_low_db: eq.low.value(),
            eq_mid_hz: eq.freq.value(),
            eq_mid_db: eq.mid.value(),
            eq_high_db: eq.high.value(),
            comp_mix: amount(&comp.on, 1.0),
            comp_threshold_db: comp.threshold.value(),
            comp_ratio: comp.ratio.value(),
            comp_attack: comp.attack.value(),
            comp_release: comp.release.value(),
            comp_makeup_db: comp.makeup.value(),
        }
    }
}

fn decibels(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit(" dB")
        .with_step_size(0.1)
}

fn hertz(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    let factor = FloatRange::skew_factor(-2.0);
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor })
        .with_unit(" Hz")
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use nice_plug::prelude::Params;

    use crate::params::SynthParams;

    #[test]
    fn les_identifiants_sont_uniques() {
        let map = SynthParams::default().param_map();
        let ids: HashSet<_> = map.iter().map(|(id, ..)| id).collect();
        assert_eq!(ids.len(), map.len());
        // Ceux d'avant les effets n'ont pas bougé.
        for id in ["attack", "release", "gain", "position_1", "comp_attack"] {
            assert!(ids.contains(&id.to_string()), "{id} absent de {ids:?}");
        }
    }

    #[test]
    fn les_effets_sont_coupes_par_defaut() {
        let s = SynthParams::default().effects.settings();
        let mixes = [
            s.distortion_mix,
            s.chorus_mix,
            s.delay_mix,
            s.reverb_mix,
            s.eq_mix,
            s.comp_mix,
        ];
        assert_eq!(mixes, [0.0; 6]);
    }
}
