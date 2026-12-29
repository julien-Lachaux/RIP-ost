//! Paramètres exposés à l'hôte. Les `id` sont enregistrés dans les projets : ne jamais les renommer.

use std::sync::Arc;

use nice_plug::prelude::*;

use crate::dsp::MAX_UNISON;
use crate::effects_params::EffectsParams;
use crate::filter::FilterType;
use crate::modulation::HostTarget;
use crate::modulation::params::ModParams;
use crate::warp::WarpMode;
use crate::wavetables::WavetableSlot;

#[derive(Params)]
pub struct SynthParams {
    #[nested(array, group = "Oscillateurs")]
    pub osc: [OscParams; 2],
    #[id = "attack"]
    pub attack: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "sustain"]
    pub sustain: FloatParam,
    #[id = "release"]
    pub release: FloatParam,
    #[id = "gain"]
    pub gain: FloatParam,
    #[nested(group = "Effets")]
    pub effects: EffectsParams,
    #[nested(id_prefix = "filter", group = "Filtre")]
    pub filter: FilterParams,
    #[id = "sub"]
    pub sub: FloatParam,
    #[id = "noise"]
    pub noise: FloatParam,
    #[id = "mono"]
    pub mono: BoolParam,
    #[id = "glide"]
    pub glide: FloatParam,
    #[nested]
    pub modulation: ModParams,
}

#[derive(Params)]
pub struct FilterParams {
    #[id = "type"]
    pub kind: EnumParam<FilterType>,
    #[id = "cutoff"]
    pub cutoff: FloatParam,
    #[id = "resonance"]
    pub resonance: FloatParam,
    #[id = "amount"]
    pub amount: FloatParam,
    #[id = "attack"]
    pub attack: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "sustain"]
    pub sustain: FloatParam,
    #[id = "release"]
    pub release: FloatParam,
}

#[derive(Params)]
pub struct OscParams {
    #[persist = "wavetable"]
    pub wavetable: WavetableSlot,
    #[id = "position"]
    pub position: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "semis"]
    pub semis: IntParam,
    #[id = "fine"]
    pub fine: FloatParam,
    #[id = "unison"]
    pub unison: IntParam,
    #[id = "detune"]
    pub detune: FloatParam,
    #[id = "width"]
    pub width: FloatParam,
    #[id = "pan"]
    pub pan: FloatParam,
    #[id = "phase"]
    pub phase: FloatParam,
    #[id = "warp"]
    pub warp: EnumParam<WarpMode>,
    #[id = "warp_amount"]
    pub warp_amount: FloatParam,
}

impl OscParams {
    fn new(n: usize, position: f32, level: f32) -> Self {
        Self {
            wavetable: WavetableSlot::default(),
            position: percent(format!("Osc {n} Position"), position)
                .with_poly_modulation_id(HostTarget::Position(n - 1).id()),
            level: percent(format!("Osc {n} Niveau"), level)
                .with_poly_modulation_id(HostTarget::Level(n - 1).id()),
            semis: IntParam::new(
                format!("Osc {n} Demi-tons"),
                0,
                IntRange::Linear { min: -24, max: 24 },
            )
            .with_unit(" st")
            .with_poly_modulation_id(HostTarget::Semis(n - 1).id()),
            fine: FloatParam::new(
                format!("Osc {n} Fin"),
                0.0,
                FloatRange::Linear {
                    min: -100.0,
                    max: 100.0,
                },
            )
            .with_unit(" ct")
            .with_step_size(0.1)
            .with_poly_modulation_id(HostTarget::Fine(n - 1).id()),
            unison: IntParam::new(
                format!("Osc {n} Unisson"),
                1,
                IntRange::Linear {
                    min: 1,
                    max: MAX_UNISON as i32,
                },
            )
            .with_unit(" voix"),
            detune: FloatParam::new(
                format!("Osc {n} Désaccord"),
                15.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 100.0,
                    factor: 0.5,
                },
            )
            .with_unit(" ct")
            .with_step_size(0.1),
            width: percent(format!("Osc {n} Largeur"), 0.5),
            pan: percent_from(-1.0, format!("Osc {n} Panoramique"), 0.0),
            phase: percent(format!("Osc {n} Phase"), 0.0),
            warp: EnumParam::new(format!("Osc {n} Déformation"), WarpMode::Off),
            warp_amount: percent(format!("Osc {n} Quantité de déformation"), 0.0),
        }
    }
}

impl Default for SynthParams {
    fn default() -> Self {
        Self {
            // Position 2/3 : dent de scie (voir `Wavetable`).
            osc: [
                OscParams::new(1, 2.0 / 3.0, 1.0),
                OscParams::new(2, 0.0, 0.5),
            ],
            attack: seconds("Attaque", 0.005, 0.001, 10.0),
            decay: seconds("Déclin", 0.3, 0.001, 10.0),
            sustain: percent("Maintien", 0.7),
            release: seconds("Relâchement", 0.2, 0.001, 10.0),
            gain: volume("Gain", util::db_to_gain(-12.0)),
            effects: EffectsParams::default(),
            filter: FilterParams::default(),
            sub: percent("Sub", 0.0),
            noise: percent("Bruit", 0.0),
            mono: BoolParam::new("Mode", false)
                .with_value_to_string(Arc::new(|mono| if mono { "Mono" } else { "Poly" }.into()))
                .with_string_to_value(Arc::new(|text| match text.trim().to_lowercase().as_str() {
                    "mono" => Some(true),
                    "poly" => Some(false),
                    _ => None,
                })),
            glide: FloatParam::new(
                "Glissando",
                0.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 2.0,
                    factor: 0.4,
                },
            )
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),
            modulation: ModParams::default(),
        }
    }
}

impl Default for FilterParams {
    fn default() -> Self {
        Self {
            // Désactivé par défaut : les projets enregistrés avant le filtre gardent leur son.
            kind: EnumParam::new("Filtre Type", FilterType::Off),
            cutoff: FloatParam::new(
                "Filtre Coupure",
                2_000.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(10.0))
            .with_value_to_string(formatters::v2s_f32_hz_then_khz(0))
            .with_string_to_value(formatters::s2v_f32_hz_then_khz()),
            resonance: percent("Filtre Résonance", 0.0),
            amount: FloatParam::new(
                "Filtre Modulation",
                0.0,
                FloatRange::Linear {
                    min: -96.0,
                    max: 96.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" st")
            .with_step_size(0.1),
            attack: seconds("Filtre Attaque", 0.005, 0.001, 10.0),
            decay: seconds("Filtre Déclin", 0.3, 0.001, 10.0),
            sustain: percent("Filtre Maintien", 0.5),
            release: seconds("Filtre Relâchement", 0.2, 0.001, 10.0),
        }
    }
}

/// Volume de -∞ à 0 dB.
pub(crate) fn volume(name: impl Into<String>, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min: 0.0,
            max: 1.0,
            factor: 0.4,
        },
    )
    .with_smoother(SmoothingStyle::Linear(10.0))
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
    .with_string_to_value(formatters::s2v_f32_gain_to_db())
}

pub(crate) fn percent(name: impl Into<String>, default: f32) -> FloatParam {
    percent_from(0.0, name, default)
}

fn percent_from(min: f32, name: impl Into<String>, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(10.0))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

pub(crate) fn seconds(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min,
            max,
            factor: 0.25,
        },
    )
    .with_unit(" s")
    .with_value_to_string(formatters::v2s_f32_rounded(3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn identifiants_uniques_et_stables() {
        let map = SynthParams::default().param_map();
        let ids: HashSet<_> = map.iter().map(|(id, _, _)| id.as_str()).collect();
        assert_eq!(ids.len(), map.len());
        for id in [
            "position_1",
            "fine_2",
            "attack",
            "gain",
            "filter_cutoff",
            "env2_attack",
            "env3_release",
            "lfo_shape_1",
            "lfo_retrigger_4",
            "macro_4",
            "mod_source_1",
            "mod_amount_16",
        ] {
            assert!(ids.contains(id), "{id}");
        }
    }

    #[test]
    fn le_projet_retient_la_wavetable_de_chaque_oscillateur() {
        let saved = SynthParams::default();
        saved.osc[1].wavetable.select(Some("pack/a.wav".into()));
        let restored = SynthParams::default();
        restored.deserialize_fields(&saved.serialize_fields());
        assert_eq!(restored.osc[0].wavetable.name(), None);
        assert_eq!(
            restored.osc[1].wavetable.name().as_deref(),
            Some("pack/a.wav")
        );
        assert!(restored.osc[1].wavetable.take_request());
    }
}
