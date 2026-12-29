//! RIP-ost : synthétiseur wavetable polyphonique à deux oscillateurs, en VST3 et CLAP.

mod dsp;
mod editor;
mod effects;
mod effects_params;
mod envelope;
mod filter;
mod params;

use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;

use dsp::{Engine, Mix, OscMix, OscPatch, Patch};
use effects::Effects;
use envelope::Adsr;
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
        let f = &p.filter;
        Patch {
            osc: [0, 1].map(|o| {
                let osc = &p.osc[o];
                OscPatch {
                    semis: osc.semis.value() as f32 + osc.fine.value() / 100.0 + self.bend_semis,
                    phase: osc.phase.value(),
                    unison: osc.unison.value() as usize,
                    detune: osc.detune.value(),
                }
            }),
            bend: self.bend_semis,
            amp: Adsr {
                attack: p.attack.value(),
                decay: p.decay.value(),
                sustain: p.sustain.value(),
                release: p.release.value(),
            },
            filter: f.kind.value(),
            filter_env: Adsr {
                attack: f.attack.value(),
                decay: f.decay.value(),
                sustain: f.sustain.value(),
                release: f.release.value(),
            },
            mono: p.mono.value(),
            glide: p.glide.value(),
        }
    }

    /// Avance d'un échantillon les réglages lissés.
    fn next_mix(&self) -> Mix {
        let p = &self.params;
        Mix {
            osc: [0, 1].map(|o| OscMix {
                position: p.osc[o].position.smoothed.next(),
                level: p.osc[o].level.smoothed.next(),
                pan: p.osc[o].pan.smoothed.next(),
                width: p.osc[o].width.smoothed.next(),
            }),
            sub: p.sub.smoothed.next(),
            noise: p.noise.smoothed.next(),
            cutoff: p.filter.cutoff.smoothed.next(),
            resonance: p.filter.resonance.smoothed.next(),
            filter_amount: p.filter.amount.smoothed.next(),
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
                self.engine.choke(None, None, None);
                self.effects.cut();
            }
            NoteEvent::MidiCC {
                cc: control_change::ALL_NOTES_OFF,
                ..
            } => self.engine.all_notes_off(),
            NoteEvent::MidiCC {
                cc: control_change::DAMPER_PEDAL,
                channel,
                value,
                ..
            } => self.engine.set_pedal(channel, value >= 0.5),
            NoteEvent::MidiCC {
                cc: control_change::RESET_ALL_CONTROLLERS,
                channel,
                ..
            } => {
                self.engine.set_pedal(channel, false);
                self.bend_semis = 0.0;
            }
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
            let out = self.effects.tick(self.engine.tick(&self.next_mix()));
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
