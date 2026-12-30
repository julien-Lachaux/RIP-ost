//! Paramètres exposés à l'hôte. Les `id` sont enregistrés dans les projets : ne jamais les renommer.

use std::sync::{Arc, Mutex};

use crossbeam_utils::atomic::AtomicCell;
use nice_plug::prelude::*;

use crate::dsp::{FILTERS, MAX_UNISON, NOISES, OSCS, Route, SOURCES, SubWave, Volume};
use crate::effects_params::{EffectsParams, chain};
use crate::filter::FilterType;
use crate::modulation::HostTarget;
use crate::modulation::params::{EnvParams, ModParams};
use crate::noise::NoiseKind;
use crate::warp::WarpMode;
use crate::wavetables::{SampleSlot, WavetableSlot};

#[derive(Params)]
pub struct SynthParams {
    #[nested(array, group = "Oscillateurs")]
    pub osc: [OscParams; OSCS],
    #[nested(id_prefix = "sub", group = "Sub")]
    pub sub: SubParams,
    #[nested(array, group = "Bruits")]
    pub noise: [NoiseParams; NOISES],
    /// Enveloppe de volume des oscillateurs.
    #[nested]
    pub env: EnvParams,
    #[nested(array, group = "Filtres")]
    pub filters: [FilterParams; FILTERS],
    /// Enveloppe commune à tous les filtres.
    #[nested(id_prefix = "filter", group = "Enveloppe des filtres")]
    pub filter_env: EnvParams,
    #[id = "gain"]
    pub gain: FloatParam,
    #[nested(group = "Effets")]
    pub effects: EffectsParams,
    #[id = "mono"]
    pub mono: BoolParam,
    #[id = "glide"]
    pub glide: FloatParam,
    #[nested]
    pub modulation: ModParams,
    /// Dernier preset chargé ou enregistré, pour l'afficher à la réouverture du projet.
    #[persist = "preset"]
    pub preset: Mutex<PresetName>,
    /// Taille de la fenêtre choisie par l'utilisateur, sans l'échelle de l'écran. Gardée par le projet, jamais par un
    /// preset.
    #[persist = "zoom"]
    pub zoom: AtomicCell<Option<f32>>,
}

/// Vrai pour un preset de l'utilisateur, qui peut porter le nom d'un preset d'origine, puis son nom.
pub type PresetName = (bool, String);

/// Filtre où passe une source.
#[derive(Enum, Clone, Copy, Debug, PartialEq)]
pub enum FilterChoice {
    #[id = "none"]
    #[name = "Aucun"]
    None,
    #[id = "filter1"]
    #[name = "Filtre 1"]
    Filter1,
    #[id = "filter2"]
    #[name = "Filtre 2"]
    Filter2,
    #[id = "filter3"]
    #[name = "Filtre 3"]
    Filter3,
    #[id = "filter4"]
    #[name = "Filtre 4"]
    Filter4,
    #[id = "filter5"]
    #[name = "Filtre 5"]
    Filter5,
    #[id = "filter6"]
    #[name = "Filtre 6"]
    Filter6,
}

impl FilterChoice {
    /// Le filtre `f`, à partir de zéro.
    pub fn of(f: usize) -> Self {
        Self::from_index(f + 1)
    }
}

#[derive(Params)]
pub struct FilterParams {
    /// Faux tant que le filtre n'est pas ajouté. Les autres gardent leur numéro quand il est supprimé.
    #[id = "filter_present"]
    pub present: BoolParam,
    #[id = "filter_type"]
    pub kind: EnumParam<FilterType>,
    #[id = "filter_cutoff"]
    pub cutoff: FloatParam,
    #[id = "filter_resonance"]
    pub resonance: FloatParam,
    #[id = "filter_amount"]
    pub amount: FloatParam,
}

/// Volume propre au sub et à chaque bruit.
#[derive(Params)]
pub struct VolumeParams {
    #[id = "delay"]
    pub delay: FloatParam,
    #[nested]
    pub env: EnvParams,
}

#[derive(Params)]
pub struct SubParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "wave"]
    pub wave: EnumParam<SubWave>,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "octave"]
    pub octave: IntParam,
    #[id = "fine"]
    pub fine: FloatParam,
    #[id = "pan"]
    pub pan: FloatParam,
    #[id = "phase"]
    pub phase: FloatParam,
    #[nested]
    pub volume: VolumeParams,
    #[id = "filter"]
    pub filter: EnumParam<FilterChoice>,
    #[id = "chain"]
    pub chain: IntParam,
}

#[derive(Params)]
pub struct NoiseParams {
    #[persist = "noise_sample"]
    pub sample: SampleSlot,
    #[id = "noise_on"]
    pub on: BoolParam,
    #[id = "noise_type"]
    pub kind: EnumParam<NoiseKind>,
    #[id = "noise_level"]
    pub level: FloatParam,
    #[id = "noise_pitch"]
    pub semis: FloatParam,
    #[id = "noise_start"]
    pub start: FloatParam,
    #[id = "noise_pan"]
    pub pan: FloatParam,
    #[id = "noise_loop"]
    pub repeat: BoolParam,
    #[id = "noise_track"]
    pub track: BoolParam,
    #[nested(id_prefix = "noise")]
    pub volume: VolumeParams,
    #[id = "noise_filter"]
    pub filter: EnumParam<FilterChoice>,
    #[id = "noise_chain"]
    pub chain: IntParam,
}

#[derive(Params)]
pub struct OscParams {
    #[persist = "wavetable"]
    pub wavetable: WavetableSlot,
    #[id = "on"]
    pub on: BoolParam,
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
    #[id = "filter"]
    pub filter: EnumParam<FilterChoice>,
    #[id = "chain"]
    pub chain: IntParam,
}

/// Réglages communs à toutes les sources.
pub struct SourceParams<'a> {
    pub on: &'a BoolParam,
    pub level: &'a FloatParam,
    pub pan: &'a FloatParam,
    pub filter: &'a EnumParam<FilterChoice>,
    pub chain: &'a IntParam,
}

impl SynthParams {
    /// Filtre choisi et son type. `None` aussi pour un filtre désactivé ou supprimé.
    pub fn route(&self, choice: &EnumParam<FilterChoice>) -> Route {
        let f = choice.value().to_index().checked_sub(1)?;
        let filter = &self.filters[f];
        let kind = filter.kind.value();
        (filter.present.value() && kind != FilterType::Off).then_some((f, kind))
    }

    /// Dans l'ordre des sources de `dsp`.
    pub fn sources(&self) -> [SourceParams<'_>; SOURCES] {
        macro_rules! source {
            ($p:expr) => {
                SourceParams {
                    on: &$p.on,
                    level: &$p.level,
                    pan: &$p.pan,
                    filter: &$p.filter,
                    chain: &$p.chain,
                }
            };
        }
        let ([a, b, c], [d, e]) = (&self.osc, &self.noise);
        [
            source!(a),
            source!(b),
            source!(c),
            source!(self.sub),
            source!(d),
            source!(e),
        ]
    }
}

impl VolumeParams {
    fn new(name: &str) -> Self {
        Self {
            delay: seconds(&format!("{name} Délai"), 0.0, 0.0, 5.0),
            env: EnvParams::new(name, 0.7),
        }
    }

    pub fn volume(&self) -> Volume {
        Volume {
            delay: self.delay.value(),
            env: self.env.adsr(),
        }
    }
}

impl NoiseParams {
    fn new(n: usize) -> Self {
        let name = format!("Bruit {n}");
        Self {
            sample: SampleSlot::default(),
            on: switch(format!("{name} Actif"), false),
            kind: EnumParam::new(format!("{name} Type"), NoiseKind::White),
            level: percent(format!("{name} Niveau"), 0.25),
            semis: FloatParam::new(
                format!("{name} Hauteur"),
                0.0,
                FloatRange::Linear {
                    min: -48.0,
                    max: 48.0,
                },
            )
            .with_unit(" st")
            .with_step_size(0.01),
            start: percent(format!("{name} Début"), 0.0),
            pan: percent_from(-1.0, format!("{name} Panoramique"), 0.0),
            repeat: switch(format!("{name} Boucle"), true),
            track: switch(format!("{name} Suivi du clavier"), false),
            volume: VolumeParams::new(&name),
            filter: filter_choice(&name),
            chain: chain(&name),
        }
    }
}

impl Default for SubParams {
    fn default() -> Self {
        Self {
            on: switch("Sub Actif", false),
            wave: EnumParam::new("Sub Forme", SubWave::Sine),
            level: percent("Sub Niveau", 0.5),
            octave: IntParam::new("Sub Octave", -1, IntRange::Linear { min: -4, max: 0 })
                .with_unit(" oct"),
            fine: cents("Sub Fin"),
            pan: percent_from(-1.0, "Sub Panoramique", 0.0),
            phase: percent("Sub Phase", 0.0),
            volume: VolumeParams::new("Sub"),
            filter: filter_choice("Sub"),
            chain: chain("Sub"),
        }
    }
}

impl OscParams {
    fn new(n: usize, on: bool, position: f32, level: f32) -> Self {
        Self {
            wavetable: WavetableSlot::default(),
            on: switch(format!("Osc {n} Actif"), on),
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
            fine: cents(format!("Osc {n} Fin"))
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
            warp: EnumParam::new(format!("Osc {n} Déformation"), WarpMode::Off).non_automatable(),
            warp_amount: percent(format!("Osc {n} Quantité de déformation"), 0.0),
            filter: filter_choice(&format!("Osc {n}")),
            chain: chain(&format!("Osc {n}")),
        }
    }
}

impl Default for SynthParams {
    fn default() -> Self {
        Self {
            // Position 2/3 : dent de scie (voir `Wavetable`).
            osc: [
                OscParams::new(1, true, 2.0 / 3.0, 1.0),
                OscParams::new(2, true, 0.0, 0.5),
                OscParams::new(3, false, 0.0, 0.5),
            ],
            sub: SubParams::default(),
            noise: [NoiseParams::new(1), NoiseParams::new(2)],
            env: EnvParams::new("Env 1", 0.7),
            filters: std::array::from_fn(|f| FilterParams::new(f + 1)),
            filter_env: EnvParams::new("Filtres", 0.5),
            gain: volume("Gain", util::db_to_gain(-14.0)),
            effects: EffectsParams::default(),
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
            preset: Mutex::default(),
            zoom: AtomicCell::new(None),
        }
    }
}

impl FilterParams {
    fn new(n: usize) -> Self {
        // Un seul filtre au départ, désactivé. Un filtre ajouté démarre en passe-bas.
        let first = n == 1;
        let kind = if first {
            FilterType::Off
        } else {
            FilterType::Low
        };
        Self {
            // L'automatiser ferait disparaître un filtre en cours de morceau.
            present: switch(format!("Filtre {n} Présent"), first).non_automatable(),
            kind: EnumParam::new(format!("Filtre {n} Type"), kind).non_automatable(),
            cutoff: FloatParam::new(
                format!("Filtre {n} Coupure"),
                2_000.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(10.0))
            .with_value_to_string(hertz())
            .with_string_to_value(formatters::s2v_f32_hz_then_khz()),
            resonance: percent(format!("Filtre {n} Résonance"), 0.0),
            amount: FloatParam::new(
                format!("Filtre {n} Enveloppe"),
                0.0,
                FloatRange::Linear {
                    min: -96.0,
                    max: 96.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" st")
            .with_step_size(0.1),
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

fn filter_choice(source: &str) -> EnumParam<FilterChoice> {
    EnumParam::new(format!("{source} Filtre"), FilterChoice::Filter1)
}

fn switch(name: impl Into<String>, default: bool) -> BoolParam {
    BoolParam::new(name, default)
        .with_value_to_string(Arc::new(|on| if on { "Oui" } else { "Non" }.into()))
        .with_string_to_value(Arc::new(|text| match text.trim().to_lowercase().as_str() {
            "oui" => Some(true),
            "non" => Some(false),
            _ => None,
        }))
}

fn cents(name: impl Into<String>) -> FloatParam {
    let range = FloatRange::Linear {
        min: -100.0,
        max: 100.0,
    };
    FloatParam::new(name, 0.0, range)
        .with_unit(" ct")
        .with_step_size(0.1)
}

/// En Hz sous 1000, avec deux décimales sous 10, sinon en kHz avec deux décimales.
pub(crate) fn hertz() -> Arc<dyn Fn(f32) -> String + Send + Sync> {
    Arc::new(|hz| {
        if hz < 10.0 {
            format!("{hz:.2} Hz")
        } else if hz.round() < 1000.0 {
            format!("{hz:.0} Hz")
        } else {
            format!("{:.2} kHz", hz / 1000.0)
        }
    })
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
            "on_3",
            "filter_attack",
            "filter_1",
            "filter_cutoff_1",
            "filter_present_6",
            "sub_on",
            "sub_delay",
            "sub_attack",
            "sub_filter",
            "chain_3",
            "sub_chain",
            "noise_chain_2",
            "noise_loop_2",
            "noise_delay_1",
            "noise_release_2",
            "noise_filter_2",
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
    fn chaque_source_expose_ses_propres_reglages() {
        let p = SynthParams::default();
        let names = ["Osc 1", "Osc 2", "Osc 3", "Sub", "Bruit 1", "Bruit 2"];
        for (s, name) in p.sources().iter().zip(names) {
            let params = [s.on.name(), s.level.name(), s.pan.name(), s.filter.name()];
            assert!(params.iter().all(|p| p.starts_with(name)), "{params:?}");
        }
        assert_eq!(
            p.sources().map(|s| s.on.value()),
            [true, true, false, false, false, false]
        );
    }

    #[test]
    fn le_projet_retient_le_sample_de_chaque_bruit() {
        let saved = SynthParams::default();
        saved.noise[1].sample.select(Some("vent.wav".into()));
        let restored = SynthParams::default();
        restored.deserialize_fields(&saved.serialize_fields());
        assert_eq!(restored.noise[0].sample.name(), None);
        assert_eq!(restored.noise[1].sample.name().as_deref(), Some("vent.wav"));
        assert!(restored.noise[1].sample.take_request());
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
