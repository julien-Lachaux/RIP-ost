#![no_main]

#[path = "../../src/wav.rs"]
mod wav;

use libfuzzer_sys::fuzz_target;
use wav::{FRAME_LEN, MAX_FRAMES, parse};

fuzz_target!(|bytes: &[u8]| {
    if let Ok(out) = parse(bytes) {
        assert!(!out.is_empty() && out.len() % FRAME_LEN == 0);
        assert!(out.len() <= MAX_FRAMES * FRAME_LEN);
        assert!(out.iter().all(|s| s.abs() <= 1.0));
    }
});
