//! Paramètres de modulation exposés à l'hôte. Les `id` sont enregistrés dans les projets : ne jamais les renommer.

use std::sync::Arc;

use nice_plug::prelude::*;

use super::lfo::{Drawings, Lfo, Shape, Sync};
use super::live::Live;
use super::{Dest, HostTarget, LFOS, MACROS, ModPatch, ROUTES, Route, Source};
use crate::envelope::Adsr;
use crate::params::{percent, seconds};

#[derive(Params)]
pub struct ModParams {
    /// L'enveloppe 1 est celle de l'amplitude, dans `SynthParams`.
    #[nested(id_prefix = "env2", group = "Enveloppe 2")]
    pub env2: EnvParams,
    #[nested(id_prefix = "env3", group = "Enveloppe 3")]
    pub env3: EnvParams,
    #[nested(array, group = "LFO")]
    pub lfos: [LfoParams; LFOS],
    #[nested(array, group = "Macros")]
    pub macros: [MacroParams; MACROS],
    #[nested(array, group = "Matrice")]
    pub routes: [RouteParams; ROUTES],
    #[persist = "lfo_drawings"]
    pub drawings: Drawings,
    /// Pour la fenêtre seulement : ni réglé ni enregistré.
    pub live: Live,
}

#[derive(Params)]
pub struct EnvParams {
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
pub struct LfoParams {
    #[id = "lfo_shape"]
    pub shape: EnumParam<Shape>,
    #[id = "lfo_sync"]
    pub sync: EnumParam<Sync>,
    #[id = "lfo_rate"]
    pub hz: FloatParam,
    #[id = "lfo_retrigger"]
    pub retrigger: BoolParam,
}

#[derive(Params)]
pub struct MacroParams {
    #[id = "macro"]
    pub value: FloatParam,
}

#[derive(Params)]
pub struct RouteParams {
    #[id = "mod_source"]
    pub source: EnumParam<Source>,
    #[id = "mod_dest"]
    pub dest: EnumParam<Dest>,
    #[id = "mod_amount"]
    pub amount: FloatParam,
}

impl EnvParams {
    pub fn new(name: &str, sustain: f32) -> Self {
        Self {
            attack: seconds(&format!("{name} Attaque"), 0.005, 0.001, 10.0),
            decay: seconds(&format!("{name} Déclin"), 0.3, 0.001, 10.0),
            sustain: percent(format!("{name} Maintien"), sustain),
            release: seconds(&format!("{name} Relâchement"), 0.2, 0.001, 10.0),
        }
    }

    pub fn adsr(&self) -> Adsr {
        Adsr {
            attack: self.attack.value(),
            decay: self.decay.value(),
            sustain: self.sustain.value(),
            release: self.release.value(),
        }
    }
}

impl Default for ModParams {
    fn default() -> Self {
        Self {
            env2: EnvParams::new("Env 2", 0.0),
            env3: EnvParams::new("Env 3", 0.0),
            // En VST3, allonger une liste décale son automation : les listes qui vont grandir y sont fermées. Les rouvrir
            // plus tard est possible, pas l'inverse.
            lfos: std::array::from_fn(|i| LfoParams {
                shape: EnumParam::new(format!("LFO {} Forme", i + 1), Shape::Sine)
                    .non_automatable(),
                sync: EnumParam::new(format!("LFO {} Synchro", i + 1), Sync::Free),
                hz: FloatParam::new(
                    format!("LFO {} Vitesse", i + 1),
                    2.0,
                    FloatRange::Skewed {
                        min: 0.01,
                        max: 40.0,
                        factor: 0.3,
                    },
                )
                .with_unit(" Hz")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
                retrigger: BoolParam::new(format!("LFO {} Relance par note", i + 1), true),
            }),
            macros: std::array::from_fn(|i| MacroParams {
                value: percent(format!("Macro {}", i + 1), 0.0)
                    .with_poly_modulation_id(HostTarget::Macro(i).id()),
            }),
            routes: std::array::from_fn(|i| RouteParams {
                source: EnumParam::new(format!("Mod {} Source", i + 1), Source::None)
                    .non_automatable(),
                dest: EnumParam::new(format!("Mod {} Destination", i + 1), Dest::Osc1Position)
                    .non_automatable(),
                amount: FloatParam::new(
                    format!("Mod {} Quantité", i + 1),
                    0.0,
                    FloatRange::Linear {
                        min: -1.0,
                        max: 1.0,
                    },
                )
                .with_unit(" %")
                .with_step_size(0.01)
                .with_value_to_string(Arc::new(signed_percent))
                .with_string_to_value(Arc::new(|text| {
                    formatters::s2v_f32_percentage()(&text.replace('−', "-"))
                })),
            }),
            drawings: Drawings::default(),
            live: Live::default(),
        }
    }
}

impl ModParams {
    /// `host_mono` des oscillateurs est à compléter par l'appelant.
    pub fn patch(&self) -> ModPatch {
        let mut patch = ModPatch {
            envs: [self.env2.adsr(), self.env3.adsr()],
            lfos: self.lfos.each_ref().map(|l| Lfo {
                shape: l.shape.value(),
                sync: l.sync.value(),
                hz: l.hz.value(),
                retrigger: l.retrigger.value(),
            }),
            macros: self.macros.each_ref().map(|m| m.value.value()),
            routes: self.routes.each_ref().map(|r| Route {
                source: r.source.value(),
                dest: r.dest.value(),
                amount: r.amount.value(),
            }),
            host_mono: [0.0; HostTarget::COUNT],
        };
        for (i, m) in self.macros.iter().enumerate() {
            patch.host_mono[HostTarget::Macro(i).id() as usize] = mono_offset(&m.value);
        }
        patch
    }
}

/// Pourcentage entier avec son signe, sauf pour zéro.
fn signed_percent(value: f32) -> String {
    match (value * 100.0).round() as i32 {
        0 => "0".into(),
        percent => format!("{percent:+}").replace('-', "−"),
    }
}

/// Modulation globale appliquée par l'hôte, en valeur normalisée.
pub fn mono_offset(p: &impl Param) -> f32 {
    p.modulated_normalized_value() - p.unmodulated_normalized_value()
}
