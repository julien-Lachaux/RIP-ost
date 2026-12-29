//! RIP-ost : synthétiseur wavetable polyphonique à deux oscillateurs, en VST3 et CLAP.

mod dsp;
mod editor;
mod effects;
mod effects_params;
mod params;

use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;

use dsp::{Engine, OscMix, Patch};
use effects::Effects;
use params::SynthParams;

const BEND_RANGE_SEMIS: f32 = 2.0;

struct RipOst {
    params: Arc<SynthParams>,
    engine: Engine,
    effects: Effects,
    bend_semis: f32,
}

impl Default for RipOst {
    fn default() -> Self {
        Self {
            params: Arc::new(SynthParams::default()),
            engine: Engine::new(),
            effects: Effects::new(44_100.0),
            bend_semis: 0.0,
        }
    }
}

impl RipOst {
    fn patch(&self) -> Patch {
        let p = &self.params;
        Patch {
            semis: [0, 1].map(|o| {
                p.osc[o].semis.value() as f32 + p.osc[o].fine.value() / 100.0 + self.bend_semis
            }),
            attack: p.attack.value(),
            decay: p.decay.value(),
            sustain: p.sustain.value(),
            release: p.release.value(),
        }
    }

    fn handle(&mut self, event: NoteEvent<()>) {
        match event {
            NoteEvent::NoteOn {
                voice_id,
                channel,
                key,
                velocity,
                ..
            } => self.engine.note_on(
                key.number_or_middle_c(),
                channel.number().unwrap_or(0),
                voice_id.id(),
                velocity,
            ),
            NoteEvent::NoteOff {
                voice_id,
                channel,
                key,
                ..
            } => self
                .engine
                .note_off(key.number(), channel.number(), voice_id.id()),
            NoteEvent::Choke {
                voice_id,
                channel,
                key,
                ..
            } => self
                .engine
                .choke(key.number(), channel.number(), voice_id.id()),
            NoteEvent::MidiPitchBend { value, .. } => {
                self.bend_semis = (value * 2.0 - 1.0) * BEND_RANGE_SEMIS;
            }
            NoteEvent::MidiCC {
                cc: control_change::ALL_SOUND_OFF,
                ..
            } => {
                self.engine.reset();
                self.effects.reset();
            }
            NoteEvent::MidiCC {
                cc: control_change::ALL_NOTES_OFF,
                ..
            } => self.engine.note_off(None, None, None),
            _ => {}
        }
    }
}

impl Plugin for RipOst {
    const NAME: &'static str = "RIP-ost";
    const VENDOR: &'static str = "Julien Lachaux";
    const URL: &'static str = env!("CARGO_PKG_REPOSITORY");
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = EguiEditor<editor::Gui>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.params.clone())
    }

    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.engine.set_sample_rate(config.sample_rate);
        self.effects = Effects::new(config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.effects.reset();
        self.bend_semis = 0.0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mut next = context.next_event();
        self.engine.prepare(&self.patch());
        self.effects.prepare(&self.params.effects.settings());
        for (i, frame) in buffer.iter_samples().enumerate() {
            let mut changed = false;
            while let Some(event) = next.filter(|e| e.timing() as usize <= i) {
                self.handle(event);
                next = context.next_event();
                changed = true;
            }
            if changed {
                self.engine.prepare(&self.patch());
            }
            let mix = [0, 1].map(|o| OscMix {
                position: self.params.osc[o].position.smoothed.next(),
                level: self.params.osc[o].level.smoothed.next(),
            });
            let out = self.effects.tick([self.engine.tick(mix); 2]);
            let gain = self.params.gain.smoothed.next();
            for (sample, out) in frame.into_iter().zip(out) {
                *sample = out * gain;
            }
        }
        if self.engine.active_voices() > 0 || self.effects.is_ringing() {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

// Identifiants enregistrés dans les projets des hôtes : ne jamais les changer.
impl ClapPlugin for RipOst {
    const CLAP_ID: &'static str = "io.github.julien-lachaux.rip-ost";
    const CLAP_DESCRIPTION: Option<&'static str> = Some(env!("CARGO_PKG_DESCRIPTION"));
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for RipOst {
    const VST3_CLASS_ID: [u8; 16] = *b"RIPostSynthJulLa";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nice_export_clap!(RipOst);
nice_export_vst3!(RipOst);
