//! Fenêtre du plugin : réglages des oscillateurs, du filtre, des enveloppes et du jeu.

use std::sync::Arc;
use std::time::Duration;

use egui::{ComboBox, Response, Slider, SliderClamping, Ui};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::baseview::{HandlerError, dpi::LogicalSize};
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
    create_egui_editor,
};

use crate::banks::{self, BANKS};
use crate::params::SynthParams;
use crate::wave_view::{WaveEditor, waveform};
use crate::wavetables::{self, WavetableSlot};

const WIDTH: f32 = 960.0;
const HEIGHT: f32 = 642.0;

pub struct Gui {
    params: Arc<SynthParams>,
    context: Option<GuiContext>,
    /// Wavetables proposées, relues à chaque ouverture d'un menu.
    wavetables: Vec<String>,
    /// Écran d'édition, à la place des réglages quand il est ouvert.
    wave_editor: Option<WaveEditor>,
}

pub fn create(params: Arc<SynthParams>) -> Option<EguiEditor<Gui>> {
    create_egui_editor(
        EguiEditorState::from_size(LogicalSize::new(WIDTH, HEIGHT), 1.0),
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_tile("RIP-ost"),
        Gui {
            params,
            context: None,
            wavetables: Vec::new(),
            wave_editor: None,
        },
    )
}

impl NiceEguiApp for Gui {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        context: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), HandlerError> {
        egui_ctx.set_theme(egui::Theme::Dark);
        self.context = Some(context);
        self.wavetables = wavetables::list();
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        if let Some(editor) = &mut self.wave_editor {
            let slot = &self.params.osc[editor.osc].wavetable;
            let closed = egui::CentralPanel::default().show(ui, |ui| editor.show(ui, slot));
            if closed.inner {
                self.wave_editor = None;
                self.wavetables = wavetables::list();
            }
        } else if let Some(context) = &self.context {
            let edited = draw(
                ui,
                &self.params,
                &context.param_setter(),
                &mut self.wavetables,
            );
            self.wave_editor = edited.map(|o| WaveEditor::new(o, &self.params.osc[o].wavetable));
        }
    }
}

/// Rend l'oscillateur dont l'utilisateur veut éditer la wavetable.
fn draw(
    ui: &mut Ui,
    params: &SynthParams,
    setter: &ParamSetter,
    files: &mut Vec<String>,
) -> Option<usize> {
    let mut edited = None;
    egui::CentralPanel::default().show(ui, |ui| {
        ui.spacing_mut().slider_width = 140.0;
        ui.columns(4, |columns| {
            for (o, osc) in params.osc.iter().enumerate() {
                let ui = &mut columns[o];
                ui.heading(format!("Oscillateur {}", o + 1));
                if wavetable_menu(ui, &osc.wavetable, files) {
                    *files = wavetables::list();
                }
                waveform(ui, &osc.wavetable.shown(), osc.position.value());
                if ui.button("Éditer la wavetable").clicked() {
                    edited = Some(o);
                }
                control(ui, setter, "Position", &osc.position);
                control(ui, setter, "Niveau", &osc.level);
                control(ui, setter, "Demi-tons", &osc.semis);
                control(ui, setter, "Accord fin", &osc.fine);
                control(ui, setter, "Unisson", &osc.unison);
                control(ui, setter, "Désaccord", &osc.detune);
                control(ui, setter, "Largeur", &osc.width);
                control(ui, setter, "Panoramique", &osc.pan);
                control(ui, setter, "Phase de départ", &osc.phase);
                control(ui, setter, "Déformation", &osc.warp);
                control(ui, setter, "Quantité de déformation", &osc.warp_amount);
            }
            let ui = &mut columns[2];
            ui.heading("Filtre");
            let f = &params.filter;
            control(ui, setter, "Type", &f.kind);
            control(ui, setter, "Coupure", &f.cutoff);
            control(ui, setter, "Résonance", &f.resonance);
            control(ui, setter, "Effet de l'enveloppe", &f.amount);
            control(ui, setter, "Attaque", &f.attack);
            control(ui, setter, "Déclin", &f.decay);
            control(ui, setter, "Maintien", &f.sustain);
            control(ui, setter, "Relâchement", &f.release);
            let ui = &mut columns[3];
            ui.heading("Volume et jeu");
            control(ui, setter, "Attaque", &params.attack);
            control(ui, setter, "Déclin", &params.decay);
            control(ui, setter, "Maintien", &params.sustain);
            control(ui, setter, "Relâchement", &params.release);
            control(ui, setter, "Sub", &params.sub);
            control(ui, setter, "Bruit", &params.noise);
            control(ui, setter, "Mode", &params.mono);
            control(ui, setter, "Glissando", &params.glide);
            control(ui, setter, "Gain", &params.gain);
        });
    });
    edited
}

/// Ligne d'un menu déroulant, vraie quand elle est choisie. egui ne fait pas défiler la liste jusqu'au focus clavier.
fn menu_item(ui: &mut Ui, selected: bool, text: &str) -> bool {
    let response = ui.selectable_label(selected, text);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response.clicked()
}

/// Choix de la wavetable, et raison d'un échec de chargement. Vrai quand le menu vient d'être ouvert ou fermé.
fn wavetable_menu(ui: &mut Ui, slot: &WavetableSlot, files: &[String]) -> bool {
    let label = ui.label("Wavetable");
    let current = slot.name();
    let built_in = "Intégrée";
    let selected_text = current.as_deref().map_or(built_in, |name| {
        banks::find(name).map_or(name, |(table, _)| table.name)
    });
    let response = ComboBox::from_id_salt(label.id)
        .width(ui.available_width())
        .truncate()
        .height(320.0)
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            if menu_item(ui, current.is_none(), built_in) {
                slot.select(None);
            }
            ui.strong("Mes fichiers");
            for file in files.iter() {
                let selected = current.as_ref() == Some(file);
                if menu_item(ui, selected, file) {
                    slot.select(Some(file.clone()));
                }
            }
            if files.is_empty()
                && let Some(dir) = wavetables::user_dir()
            {
                ui.label(format!("Dépose tes fichiers WAV dans {}", dir.display()));
            }
            for bank in &BANKS {
                ui.separator();
                ui.strong(bank.name);
                for table in bank.tables {
                    let selected = current.as_deref() == Some(table.id);
                    if menu_item(ui, selected, table.name) {
                        slot.select(Some(table.id.into()));
                    }
                }
            }
        })
        .response
        .labelled_by(label.id);
    if let Some(error) = slot.error() {
        ui.colored_label(ui.visuals().warn_fg_color, format!("Échec : {error}"));
    }
    // Le chargement finit hors de la fenêtre : sans cela, son résultat attendrait un geste de la souris.
    ui.ctx().request_repaint_after(Duration::from_millis(250));
    response.clicked()
}

/// Curseur et champ de saisie d'un paramètre, utilisables à la souris et au clavier.
fn control<P: Param>(ui: &mut Ui, setter: &ParamSetter, label: &str, param: &P) -> Response {
    let label = ui.label(label);
    let current = param.unmodulated_normalized_value();
    let mut value = f64::from(current);
    let mut slider = Slider::new(&mut value, 0.0..=1.0)
        .clamping(SliderClamping::Edits)
        .trailing_fill(true)
        .update_while_editing(false)
        .custom_formatter(|v, _| param.normalized_value_to_string(v as f32, true))
        .custom_parser(|text| {
            // Le champ relit son texte arrondi en perdant le focus : inchangé, il garde la valeur exacte.
            if text == param.normalized_value_to_string(current, true) {
                return Some(f64::from(current));
            }
            param
                .string_to_normalized_value(&text.replace(',', "."))
                .map(f64::from)
        });
    if let Some(steps) = param.step_count() {
        slider = slider.step_by(1.0 / steps as f64);
    }
    let response = ui.add(slider).labelled_by(label.id);

    // L'hôte enregistre l'automation entre `begin` et `end` : un glissement entier forme un seul geste.
    let dragging = response.dragged() || response.drag_stopped();
    let plain = param.preview_plain(value as f32);
    let changed = response.changed() && plain != param.preview_plain(current);
    if response.drag_started() || (changed && !dragging) {
        setter.begin_set_parameter(param);
    }
    if changed {
        setter.set_parameter(param, plain);
    }
    if response.drag_stopped() || (changed && !dragging) {
        setter.end_set_parameter(param);
    }
    response
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use egui::{Event, Key, Modifiers, RawInput};

    use super::*;

    /// Hôte factice qui note les appels reçus.
    #[derive(Default)]
    struct Host(Mutex<Vec<&'static str>>);

    impl Host {
        fn take(&self) -> Vec<&'static str> {
            std::mem::take(&mut self.0.lock().unwrap())
        }
    }

    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {
            self.0.lock().unwrap().push("begin");
        }
        unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {
            self.0.lock().unwrap().push("set");
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {
            self.0.lock().unwrap().push("end");
        }
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {}
        fn request_restart(&self) {}
    }

    fn frame<P: Param>(
        ctx: &egui::Context,
        host: &Host,
        param: &P,
        events: Vec<Event>,
    ) -> Response {
        let mut response = None;
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            response = Some(control(ui, &ParamSetter::new(host), "Test", param));
        });
        output.textures_delta.clear();
        response.unwrap()
    }

    fn key(key: Key) -> Vec<Event> {
        [true, false]
            .map(|pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .to_vec()
    }

    fn clavier<P: Param>(param: &P) {
        let (ctx, host) = (egui::Context::default(), Host::default());
        frame(&ctx, &host, param, vec![]);
        frame(&ctx, &host, param, vec![]);
        assert!(host.take().is_empty(), "rien n'est envoyé sans action");
        frame(&ctx, &host, param, key(Key::Tab));
        frame(&ctx, &host, param, key(Key::ArrowRight));
        frame(&ctx, &host, param, vec![]);
        assert_eq!(host.take(), ["begin", "set", "end"], "{}", param.name());
    }

    #[test]
    fn chaque_reglage_repond_au_clavier() {
        let p = SynthParams::default();
        for osc in &p.osc {
            clavier(&osc.semis);
            clavier(&osc.fine);
            clavier(&osc.unison);
            clavier(&osc.warp);
            for param in [
                &osc.detune,
                &osc.width,
                &osc.pan,
                &osc.phase,
                &osc.warp_amount,
            ] {
                clavier(param);
            }
        }
        let f = &p.filter;
        clavier(&f.kind);
        for param in [&f.cutoff, &f.resonance, &f.amount] {
            clavier(param);
        }
        for param in [&f.attack, &f.decay, &f.sustain, &f.release] {
            clavier(param);
        }
        clavier(&p.mono);
        for param in [&p.sub, &p.noise, &p.glide] {
            clavier(param);
        }
        clavier(&p.osc[1].position);
        clavier(&p.osc[1].level);
        for param in [&p.attack, &p.decay, &p.sustain, &p.release, &p.gain] {
            clavier(param);
        }
    }

    #[test]
    fn passer_sur_le_champ_ne_change_rien_et_la_saisie_est_envoyee() {
        // La valeur par défaut, 2/3, s'affiche arrondie : « 67 % ».
        let p = SynthParams::default();
        let param = &p.osc[0].position;
        let (ctx, host) = (egui::Context::default(), Host::default());
        frame(&ctx, &host, param, vec![]);
        for _ in 0..3 {
            frame(&ctx, &host, param, key(Key::Tab));
            frame(&ctx, &host, param, vec![]);
        }
        assert!(host.take().is_empty());

        let (ctx, host) = (egui::Context::default(), Host::default());
        frame(&ctx, &host, param, vec![]);
        for _ in 0..2 {
            frame(&ctx, &host, param, key(Key::Tab));
            frame(&ctx, &host, param, vec![]);
        }
        frame(&ctx, &host, param, vec![Event::Text("35".into())]);
        frame(&ctx, &host, param, key(Key::Enter));
        frame(&ctx, &host, param, vec![]);
        assert_eq!(host.take(), ["begin", "set", "end"]);
    }

    #[test]
    fn la_wavetable_se_choisit_au_clavier() {
        let (ctx, slot) = (egui::Context::default(), WavetableSlot::default());
        let files = ["a.wav".to_owned(), "b.wav".to_owned()];
        let mut opened = 0;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                opened += usize::from(wavetable_menu(ui, &slot, &files));
            });
            output.textures_delta.clear();
        };
        frame(vec![]);
        // Ouvrir le menu, puis descendre jusqu'au deuxième fichier.
        for k in [
            Key::Tab,
            Key::Enter,
            Key::Tab,
            Key::Tab,
            Key::Tab,
            Key::Enter,
        ] {
            frame(key(k));
            frame(vec![]);
        }
        assert_eq!(opened, 1);
        assert_eq!(slot.name().as_deref(), Some("b.wav"));
        assert!(slot.take_request());
    }

    #[test]
    fn la_derniere_table_des_banques_s_atteint_au_clavier() {
        let (ctx, slot) = (egui::Context::default(), WavetableSlot::default());
        let last = BANKS.last().unwrap().tables.last().unwrap();
        let mut visible = false;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                wavetable_menu(ui, &slot, &[]);
            });
            output.textures_delta.clear();
            visible = output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == last.name
                    && s.clip_rect.contains_rect(t.visual_bounding_rect()))
            });
            visible
        };
        frame(vec![]);
        let tabs = 1 + BANKS.iter().map(|b| b.tables.len()).sum::<usize>();
        for k in [Key::Tab, Key::Enter]
            .into_iter()
            .chain(std::iter::repeat_n(Key::Tab, tabs))
        {
            frame(key(k));
            frame(vec![]);
        }
        // Le défilement est animé.
        assert!((0..60).any(|_| frame(vec![])));
        frame(key(Key::Enter));
        assert_eq!(slot.name().as_deref(), Some(last.id));
    }

    #[test]
    fn tout_tient_dans_la_fenetre() {
        let (ctx, host) = (egui::Context::default(), Host::default());
        let p = SynthParams::default();
        for osc in &p.osc {
            // Refusé sans accès disque : le message d'erreur s'affiche.
            osc.wavetable
                .select(Some(format!("../{}.wav", "long".repeat(40))));
            osc.wavetable.load();
        }
        // Écran plus haut que la fenêtre, car egui ne dessine pas ce qui en dépasse.
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, 4.0 * HEIGHT));
        let mut bottom = 0.0f32;
        let mut editor = WaveEditor::new(0, &WavetableSlot::default());
        for pass in 0..6 {
            let input = RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if pass < 3 {
                    draw(ui, &p, &ParamSetter::new(&host), &mut Vec::new());
                } else {
                    let slot = &p.osc[0].wavetable;
                    egui::CentralPanel::default().show(ui, |ui| editor.show(ui, slot));
                }
            });
            output.textures_delta.clear();
            for shape in output.shapes {
                if let egui::Shape::Text(text) = shape.shape {
                    // egui signale ainsi deux menus qui s'ouvriraient ensemble.
                    assert!(!text.galley.text().contains("use of widget ID"));
                    let rect = text.visual_bounding_rect();
                    bottom = bottom.max(rect.bottom());
                    assert!(rect.right() <= WIDTH, "{} {rect}", text.galley.text());
                }
            }
        }
        assert!(bottom <= HEIGHT, "{bottom}");
    }

    #[test]
    fn un_glissement_forme_un_seul_geste() {
        let p = SynthParams::default();
        let (ctx, host) = (egui::Context::default(), Host::default());
        let rect = frame(&ctx, &host, &p.sustain, vec![]).rect;
        let button = |x, pressed| Event::PointerButton {
            pos: egui::pos2(x, rect.center().y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let to = |x| Event::PointerMoved(egui::pos2(x, rect.center().y));
        let x = rect.left() + 10.0;
        frame(&ctx, &host, &p.sustain, vec![to(x)]);
        frame(&ctx, &host, &p.sustain, vec![button(x, true)]);
        frame(&ctx, &host, &p.sustain, vec![to(x + 20.0)]);
        frame(&ctx, &host, &p.sustain, vec![to(x + 40.0)]);
        frame(&ctx, &host, &p.sustain, vec![button(x + 40.0, false)]);
        frame(&ctx, &host, &p.sustain, vec![]);
        let calls = host.take();
        assert_eq!(calls.first(), Some(&"begin"));
        assert_eq!(calls.last(), Some(&"end"));
        assert!(calls.len() > 3, "{calls:?}");
        assert!(
            calls[1..calls.len() - 1].iter().all(|c| *c == "set"),
            "{calls:?}"
        );
    }
}
