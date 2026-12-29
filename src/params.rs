//! Paramètres exposés à l'hôte. Les `id` sont enregistrés dans les projets : ne jamais les renommer.

use nice_plug::prelude::*;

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
}

impl OscParams {
    fn new(n: usize, position: f32, level: f32) -> Self {
        Self {
            wavetable: WavetableSlot::default(),
            position: percent(format!("Osc {n} Position"), position),
            level: percent(format!("Osc {n} Niveau"), level),
            semis: IntParam::new(
                format!("Osc {n} Demi-tons"),
                0,
                IntRange::Linear { min: -24, max: 24 },
            )
            .with_unit(" st"),
            fine: FloatParam::new(
                format!("Osc {n} Fin"),
                0.0,
                FloatRange::Linear {
                    min: -100.0,
                    max: 100.0,
                },
            )
            .with_unit(" ct")
            .with_step_size(0.1),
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
        }
    }
}

fn percent(name: impl Into<String>, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(10.0))
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn seconds(name: &str, default: f32) -> FloatParam {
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
