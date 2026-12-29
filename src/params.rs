//! Paramètres exposés à l'hôte. Les `id` sont enregistrés dans les projets : ne jamais les renommer.

use nice_plug::prelude::*;

use crate::modulation::HostTarget;
use crate::modulation::params::ModParams;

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
    #[nested]
    pub modulation: ModParams,
}

#[derive(Params)]
pub struct OscParams {
    #[id = "position"]
    pub position: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "semis"]
    pub semis: IntParam,
    #[id = "fine"]
    pub fine: FloatParam,
}

impl OscParams {
    fn new(n: usize, position: f32, level: f32) -> Self {
        Self {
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
            attack: seconds("Attaque", 0.005),
            decay: seconds("Déclin", 0.3),
            sustain: percent("Maintien", 0.7),
            release: seconds("Relâchement", 0.2),
            gain: FloatParam::new(
                "Gain",
                util::db_to_gain(-12.0),
                FloatRange::Skewed {
                    min: 0.0,
                    max: 1.0,
                    factor: 0.4,
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            modulation: ModParams::default(),
        }
    }
}

pub fn percent(name: impl Into<String>, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(10.0))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

pub fn seconds(name: impl Into<String>, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min: 0.001,
            max: 10.0,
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
}
