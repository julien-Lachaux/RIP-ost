//! RIP-ost : synthétiseur wavetable polyphonique à deux oscillateurs, en VST3 et CLAP.

mod dsp;
mod editor;
mod params;
mod wav;
mod wave_edit;
mod wave_view;
mod wavetables;

use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;

use dsp::{Engine, OscMix, Patch, Wavetable};
use params::SynthParams;

const BEND_RANGE_SEMIS: f32 = 2.0;

/// Travail fait hors du thread audio.
enum Task {
    LoadWavetable(usize),
    /// Libère une table remplacée.
    Discard(Box<Wavetable>),
}

struct RipOst {
    params: Arc<SynthParams>,
    engine: Engine,
    bend_semis: f32,
}

impl Default for RipOst {
    fn default() -> Self {
        Self {
            params: Arc::new(SynthParams::default()),
            engine: Engine::new(),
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
            } => self.engine.reset(),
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
    type BackgroundTask = Task;

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let params = self.params.clone();
        Box::new(move |task| match task {
            Task::LoadWavetable(osc) => params.osc[osc].wavetable.load(),
            Task::Discard(table) => drop(table),
        })
    }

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
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // Chargement immédiat, pour qu'un rendu hors ligne commence avec les bonnes tables.
        for (o, osc) in self.params.osc.iter().enumerate() {
            if osc.wavetable.take_request() {
                context.execute(Task::LoadWavetable(o));
            }
        }
        self.engine.set_sample_rate(config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.bend_semis = 0.0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        for (o, osc) in self.params.osc.iter().enumerate() {
            if osc.wavetable.take_request() {
                context.execute_background(Task::LoadWavetable(o));
            }
            if let Some(table) = osc.wavetable.take_ready() {
                let old = self.engine.swap_table(o, table);
                context.execute_background(Task::Discard(old));
            }
        }
        let mut next = context.next_event();
        self.engine.prepare(&self.patch());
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
            let out = self.engine.tick(mix) * self.params.gain.smoothed.next();
            for sample in frame {
                *sample = out;
            }
        }
        if self.engine.active_voices() > 0 {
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use nice_plug::context::process::SendEventError;

    use super::*;

    /// Hôte factice qui garde les tâches demandées au lieu de les exécuter.
    #[derive(Default)]
    struct Host(RefCell<Vec<Task>>);

    impl ProcessContext<RipOst> for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, task: Task) {
            self.0.borrow_mut().push(task);
        }
        fn execute_gui(&self, _: Task) {}
        fn transport(&self) -> &Transport {
            unimplemented!()
        }
        fn next_event(&mut self) -> Option<NoteEvent<()>> {
            None
        }
        fn try_send_event(
            &mut self,
            event: NoteEvent<()>,
        ) -> Result<(), (NoteEvent<()>, SendEventError)> {
            Err((event, SendEventError::NoOutputBuffer))
        }
        fn set_latency_samples(&self, _: u32) {}
        fn request_restart(&self) {}
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    #[test]
    fn la_wavetable_choisie_est_chargee_hors_du_thread_audio() {
        let mut plugin = RipOst::default();
        let execute = plugin.task_executor();
        let mut host = Host::default();
        let mut run = |plugin: &mut RipOst| {
            let mut aux = AuxiliaryBuffers {
                inputs: &mut [],
                outputs: &mut [],
            };
            plugin.process(&mut Buffer::default(), &mut aux, &mut host);
            host.0.take()
        };
        assert!(run(&mut plugin).is_empty());

        // Refusée sans accès disque : la table intégrée est livrée par le même chemin.
        plugin.params.osc[1]
            .wavetable
            .select(Some("../refusee.wav".into()));
        let mut tasks = run(&mut plugin);
        assert!(matches!(tasks[..], [Task::LoadWavetable(1)]));
        assert!(run(&mut plugin).is_empty(), "une seule demande");
        execute(tasks.remove(0));
        let tasks = run(&mut plugin);
        assert!(matches!(tasks[..], [Task::Discard(_)]));
        assert!(run(&mut plugin).is_empty());
    }
}
