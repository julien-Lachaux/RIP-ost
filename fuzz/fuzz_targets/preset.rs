//! Un preset quelconque ne plante pas, et un preset accepté ne donne que des valeurs finies qui se relisent.
#![no_main]
#![allow(dead_code)]

use libfuzzer_sys::fuzz_target;
use nice_plug::plugin::ParamValue;

// Le plugin est une `cdylib`, qu'un autre crate ne peut pas importer.
#[path = "../../src/banks.rs"]
mod banks;
#[path = "../../src/curves.rs"]
mod curves;
#[path = "../../src/dsp.rs"]
mod dsp;
#[path = "../../src/effects.rs"]
mod effects;
#[path = "../../src/effects_params.rs"]
mod effects_params;
#[path = "../../src/envelope.rs"]
mod envelope;
#[path = "../../src/filter.rs"]
mod filter;
#[path = "../../src/modulation/mod.rs"]
mod modulation;
#[path = "../../src/noise.rs"]
mod noise;
#[path = "../../src/params.rs"]
mod params;
#[path = "../../src/presets.rs"]
mod presets;
#[path = "../../src/warp.rs"]
mod warp;
#[path = "../../src/wav.rs"]
mod wav;
#[path = "../../src/wavetables.rs"]
mod wavetables;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(state) = presets::parse(bytes) {
        for value in state.params.values() {
            assert!(!matches!(value, ParamValue::F32(v) if !v.is_finite()));
        }
        presets::parse(&serde_json::to_vec(&state).unwrap()).unwrap();
    }
});
