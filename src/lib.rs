//! RIP-ost : synthétiseur wavetable polyphonique à trois oscillateurs, un sub et deux bruits, en VST3 et CLAP.

mod banks;
mod browser;
mod curves;
mod dsp;
mod effects;
mod effects_edit;
mod effects_params;
mod envelope;
mod factory;
mod file_dialog;
mod filter;
mod modulation;
mod noise;
mod params;
mod presets;
mod theme;
mod ui;
mod warp;
mod wav;
mod wave_edit;
mod wavetables;

use std::sync::Arc;

use nice_plug::midi::{Channel, Key, VoiceID};
use nice_plug::prelude::*;
use nice_plug_egui::{EguiEditor, RepaintNotifier};

use dsp::{
    Engine, FilterMix, MAX_VOICES, Mix, OscMix, OscPatch, Patch, SourceMix, SubPatch, Volume,
    Wavetable,
};
use effects::Effects;
use modulation::params::mono_offset;
use modulation::{HostTarget, ModPatch};
use noise::{NoisePatch, Sample};
use params::SynthParams;
use warp::Warp;

const BEND_RANGE_SEMIS: f32 = 2.0;

/// Travail fait hors du thread audio.
enum Task {
    LoadWavetable(usize),
    LoadSample(usize),
    /// Libèrent un fichier remplacé.
    DiscardWavetable(Box<Wavetable>),
    DiscardSample(Box<Sample>),
}

struct RipOst {
    params: Arc<SynthParams>,
    engine: Engine,
    effects: Effects,
    bend_semis: f32,
    /// Réveille la fenêtre quand une note commence ou finit.
    repaint: RepaintNotifier,
}

impl Default for RipOst {
    fn default() -> Self {
        let params = Arc::new(SynthParams::default());
        let mut engine = Engine::new();
        engine.modulation.drawings = params.modulation.drawings.clone();
        Self {
            params,
            engine,
            effects: Effects::new(44_100.0),
            bend_semis: 0.0,
            repaint: RepaintNotifier::new(),
        }
    }
}

impl RipOst {
    fn patch(&self) -> Patch {
        let p = &self.params;
        Patch {
            on: p.sources().map(|s| s.on.value()),
            osc: p.osc.each_ref().map(|osc| OscPatch {
                semis: osc.semis.value() as f32 + osc.fine.value() / 100.0 + self.bend_semis,
                phase: osc.phase.value(),
                unison: osc.unison.value() as usize,
                detune: osc.detune.value(),
            }),
            sub: SubPatch {
                wave: p.sub.wave.value(),
                semis: 12.0 * p.sub.octave.value() as f32
                    + p.sub.fine.value() / 100.0
                    + self.bend_semis,
                phase: p.sub.phase.value(),
            },
            noise: p.noise.each_ref().map(|noise| NoisePatch {
                kind: noise.kind.value(),
                semis: noise.semis.value(),
                track: noise.track.value(),
                start: noise.start.value(),
                repeat: noise.repeat.value(),
            }),
            bend: self.bend_semis,
            volume: [
                Volume {
                    delay: 0.0,
                    env: p.env.adsr(),
                },
                p.sub.volume.volume(),
                p.noise[0].volume.volume(),
                p.noise[1].volume.volume(),
            ],
            filter: p.sources().map(|s| p.route(s.filter)),
            chain: p.sources().map(|s| s.chain.value() as usize - 1),
            filter_env: p.filter_env.adsr(),
            mono: p.mono.value(),
            glide: p.glide.value(),
        }
    }

    fn mod_patch(&self) -> ModPatch {
        let mut patch = self.params.modulation.patch();
        for (i, o) in self.params.osc.iter().enumerate() {
            for (target, offset) in [
                (HostTarget::Position(i), mono_offset(&o.position)),
                (HostTarget::Level(i), mono_offset(&o.level)),
                (HostTarget::Semis(i), mono_offset(&o.semis)),
                (HostTarget::Fine(i), mono_offset(&o.fine)),
            ] {
                patch.host_mono[target.id() as usize] = offset;
            }
        }
        patch
    }

    fn prepare(&mut self) {
        self.engine.prepare(&self.patch());
        self.engine.modulation.prepare(&self.mod_patch());
    }

    /// Signale à l'hôte les voix terminées : il en a besoin pour la modulation par note.
    fn report_ended(&mut self, timing: u32, context: &mut impl ProcessContext<Self>) {
        while let Some(note) = self.engine.take_ended() {
            // Tampon de l'hôte plein ou absent : rien à faire ici, le son n'en dépend pas.
            let _ = context.try_send_event(NoteEvent::VoiceTerminated {
                timing,
                voice_id: note.host_id.map_or(VoiceID::Wildcard, VoiceID::ID),
                channel: Channel::Number(note.channel),
                key: Key::Number(note.key),
            });
        }
    }

    /// Avance d'un échantillon les réglages lissés.
    fn next_mix(&self) -> Mix {
        let p = &self.params;
        Mix {
            osc: p.osc.each_ref().map(|osc| OscMix {
                position: osc.position.smoothed.next(),
                width: osc.width.smoothed.next(),
                warp: Warp::new(osc.warp.value(), osc.warp_amount.smoothed.next()),
            }),
            source: p.sources().map(|s| SourceMix {
                level: s.level.smoothed.next(),
                pan: s.pan.smoothed.next(),
            }),
            filter: p.filters.each_ref().map(|f| FilterMix {
                cutoff: f.cutoff.smoothed.next(),
                resonance: f.resonance.smoothed.next(),
                amount: f.amount.smoothed.next(),
            }),
        }
    }

    /// Rend un échantillon : les voix, les effets, puis le volume général.
    fn tick(&mut self) -> [f32; 2] {
        let chains = self.engine.tick(&self.next_mix());
        self.effects.modulate(&self.engine.effect_cutoffs);
        let out = self.effects.tick(chains);
        let gain = self.params.gain.smoothed.next();
        out.map(|x| x * gain)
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
            NoteEvent::PolyPressure {
                voice_id,
                channel,
                key,
                pressure,
                ..
            } => {
                self.engine
                    .pressure(key.number(), channel.number(), voice_id.id(), pressure);
            }
            NoteEvent::MidiChannelPressure { pressure, .. } => {
                self.engine.modulation.pressure = pressure;
            }
            NoteEvent::MidiCC {
                cc: control_change::MODULATION_MSB,
                value,
                ..
            } => self.engine.modulation.wheel = value,
            NoteEvent::PolyModulation {
                voice_id,
                poly_modulation_id,
                normalized_offset,
                ..
            } => self
                .engine
                .host_modulation(voice_id, poly_modulation_id, normalized_offset),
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
                self.engine.modulation.wheel = 0.0;
                self.engine.modulation.pressure = 0.0;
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

    type Editor = EguiEditor<ui::Gui>;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let params = self.params.clone();
        Box::new(move |task| match task {
            Task::LoadWavetable(osc) => params.osc[osc].wavetable.load(),
            Task::LoadSample(noise) => params.noise[noise].sample.load(),
            Task::DiscardWavetable(table) => drop(table),
            Task::DiscardSample(sample) => drop(sample),
        })
    }

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        ui::create(self.params.clone(), self.repaint.clone())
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
        for (n, noise) in self.params.noise.iter().enumerate() {
            if noise.sample.take_request() {
                context.execute(Task::LoadSample(n));
            }
        }
        self.engine.set_sample_rate(config.sample_rate);
        self.effects = Effects::new(config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.params.modulation.live.publish(None);
        self.effects.reset();
        self.bend_semis = 0.0;
        self.engine.modulation.wheel = 0.0;
        self.engine.modulation.pressure = 0.0;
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
                context.execute_background(Task::DiscardWavetable(old));
            }
        }
        for (n, noise) in self.params.noise.iter().enumerate() {
            if noise.sample.take_request() {
                context.execute_background(Task::LoadSample(n));
            }
            if let Some(sample) = noise.sample.take_ready() {
                let old = self.engine.swap_sample(n, sample);
                context.execute_background(Task::DiscardSample(old));
            }
        }
        let transport = context.transport();
        let beats = transport.playing.then(|| transport.pos_beats()).flatten();
        self.engine.modulation.set_transport(transport.tempo, beats);
        let mut next = context.next_event();
        self.prepare();
        let tempo = self.engine.modulation.tempo;
        self.effects.prepare(&self.params.effects.settings(tempo));
        for (i, frame) in buffer.iter_samples().enumerate() {
            let mut changed = false;
            while let Some(event) = next.filter(|e| e.timing() as usize <= i) {
                self.handle(event);
                self.report_ended(i as u32, context);
                next = context.next_event();
                changed = true;
            }
            if changed {
                self.prepare();
            }
            let out = self.tick();
            self.report_ended(i as u32, context);
            for (sample, out) in frame.into_iter().zip(out) {
                *sample = effects::flush(out);
            }
        }
        let amounts = self.params.filters.each_ref().map(|f| f.amount.value());
        let shown = self.engine.shown_modulation(amounts);
        let changed = self.params.modulation.live.publish(shown.as_ref());
        self.repaint.request_repaint_with(changed);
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
    const CLAP_POLY_MODULATION_CONFIG: Option<PolyModulationConfig> = Some(PolyModulationConfig {
        max_voice_capacity: MAX_VOICES as u32,
        supports_overlapping_voices: true,
    });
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
    struct Host(RefCell<Vec<Task>>, Transport);

    impl ProcessContext<RipOst> for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, task: Task) {
            self.0.borrow_mut().push(task);
        }
        fn execute_gui(&self, _: Task) {}
        fn transport(&self) -> &Transport {
            &self.1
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
        let mut host = Host(RefCell::default(), Transport::new(44_100.0));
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
        assert!(matches!(tasks[..], [Task::DiscardWavetable(_)]));
        assert!(run(&mut plugin).is_empty());

        // Même chemin pour les samples.
        let slot = &plugin.params.noise[1].sample;
        slot.select(Some("../refuse.wav".into()));
        let mut tasks = run(&mut plugin);
        assert!(matches!(tasks[..], [Task::LoadSample(1)]));
        execute(tasks.remove(0));
        let tasks = run(&mut plugin);
        assert!(matches!(tasks[..], [Task::DiscardSample(_)]));
    }
}

#[cfg(test)]
mod compat {
    use nice_plug::params::internals::ParamPtr;

    use super::*;

    /// Ce que les projets enregistrent, une ligne par réglage : `id`, puis ses choix, ou ses valeurs à 0, 25, 50, 75 et
    /// 100 % de sa course.
    fn saved(params: &SynthParams) -> Vec<String> {
        let mut lines: Vec<_> = params
            .param_map()
            .into_iter()
            .map(|(id, ptr, _)| {
                // SAFETY: `params` vit plus longtemps que ses pointeurs.
                let values: Vec<_> = unsafe {
                    if let ParamPtr::EnumParam(p) = ptr {
                        let last = ptr.step_count().unwrap();
                        let choice = |i| {
                            ptr._internal_set_normalized_value(i as f32 / last as f32);
                            (*p).unmodulated_plain_id().unwrap().to_owned()
                        };
                        (0..=last).map(choice).collect()
                    } else {
                        let value = |x| format!("{:.4}", ptr.preview_plain(x));
                        [0.0, 0.25, 0.5, 0.75, 1.0].map(value).to_vec()
                    }
                };
                format!("{id} {}", values.join(" "))
            })
            .collect();
        lines.extend(params.serialize_fields().into_keys());
        lines.sort();
        lines
    }

    /// Un projet enregistré avec la 1.0 doit s'ouvrir à l'identique dans toutes les versions suivantes. Un réglage peut
    /// s'ajouter, et une liste s'allonger par la fin ; rien d'autre ne change.
    #[test]
    fn rien_de_ce_que_la_1_0_enregistre_ne_change() {
        assert_eq!(RipOst::CLAP_ID, "io.github.julien-lachaux.rip-ost");
        assert_eq!(&RipOst::VST3_CLASS_ID, b"RIPostSynthJulLa");
        let now = saved(&SynthParams::default());
        let kept = |line: &str| {
            let longer = format!("{line} ");
            now.iter().any(|n| n == line || n.starts_with(&longer))
        };
        let frozen = include_str!("../compat/1.0.txt");
        let lost: Vec<_> = frozen.lines().filter(|line| !kept(line)).collect();
        assert!(lost.is_empty(), "perdu ou changé : {lost:#?}");
    }

    /// En VST3, l'automation d'une liste se décale quand elle s'allonge.
    #[test]
    fn les_listes_qui_grandiront_sont_fermees_a_l_automation() {
        let params = SynthParams::default();
        let locked = |id: &str| {
            ["mod_source", "mod_dest", "warp_", "lfo_shape"]
                .iter()
                .any(|list| id.starts_with(list))
                || id.contains("filter_type")
        };
        for (id, ptr, _) in params.param_map() {
            // SAFETY: `params` vit plus longtemps que ses pointeurs.
            let open = !unsafe { ptr.flags() }.contains(ParamFlags::NON_AUTOMATABLE);
            let list = matches!(ptr, ParamPtr::EnumParam(_));
            assert!(!(list && locked(&id) && open), "{id}");
        }
    }
}
