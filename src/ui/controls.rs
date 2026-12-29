//! Contrôles communs aux vues : curseur, menus et envoi des réglages à l'hôte.

use std::time::Duration;

use egui::{ComboBox, Response, Slider, SliderClamping, Ui};
use nice_plug::prelude::*;

use crate::banks::{self, Bank};
use crate::wavetables::{self, FileSlot, UserFile};

/// Change un réglage en un seul geste pour l'hôte.
pub fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

/// Ligne d'un menu déroulant, vraie quand elle est choisie. egui ne fait pas défiler la liste jusqu'au focus clavier.
pub fn menu_item(ui: &mut Ui, selected: bool, text: &str) -> bool {
    let response = ui.selectable_label(selected, text);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response.clicked()
}

/// Choix d'un fichier de l'utilisateur ou d'une table des banques, et raison d'un échec de chargement. Vrai quand le menu vient d'être ouvert ou fermé.
pub fn file_menu<T: UserFile>(
    ui: &mut Ui,
    label: &str,
    default: &str,
    slot: &FileSlot<T>,
    files: &[String],
    banks: &[Bank],
) -> bool {
    let label = ui.label(label);
    let current = slot.name();
    let selected_text = current.as_deref().map_or(default, |name| {
        banks::find(name).map_or(name, |(table, _)| table.name)
    });
    let response = ComboBox::from_id_salt(label.id)
        .width(ui.available_width())
        .truncate()
        .height(320.0)
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            if menu_item(ui, current.is_none(), default) {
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
                && let Some(dir) = wavetables::user_dir::<T>()
            {
                ui.label(format!("Dépose tes fichiers WAV dans {}", dir.display()));
            }
            for bank in banks {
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

/// Texte saisi pour un réglage, en valeur normalisée. Inchangé, il garde la valeur exacte et non son arrondi.
pub fn parse<P: Param>(param: &P, text: &str) -> Option<f32> {
    let current = param.unmodulated_normalized_value();
    if text == param.normalized_value_to_string(current, true) {
        return Some(current);
    }
    param.string_to_normalized_value(&text.replace(',', "."))
}

/// Envoie une valeur normalisée. L'hôte enregistre l'automation entre `begin` et `end` : un glissement entier forme un seul geste.
pub fn send<P: Param>(setter: &ParamSetter, param: &P, response: &Response, value: Option<f32>) {
    let dragging = response.dragged() || response.drag_stopped();
    let current = param.preview_plain(param.unmodulated_normalized_value());
    let plain = value
        .map(|v| param.preview_plain(v))
        .filter(|p| *p != current);
    let alone = plain.is_some() && !dragging;
    if response.drag_started() || alone {
        setter.begin_set_parameter(param);
    }
    if let Some(plain) = plain {
        setter.set_parameter(param, plain);
    }
    if response.drag_stopped() || alone {
        setter.end_set_parameter(param);
    }
}

/// Curseur et champ de saisie d'un paramètre, avec son étiquette.
pub fn control<P: Param>(ui: &mut Ui, setter: &ParamSetter, label: &str, param: &P) -> Response {
    let label = ui.label(label);
    let step = param.step_count().map(|steps| 1.0 / steps as f64);
    slider(ui, setter, param, step).labelled_by(label.id)
}

/// Curseur et champ de saisie d'un paramètre, utilisables à la souris et au clavier. L'appelant leur donne un nom.
pub fn slider<P: Param>(
    ui: &mut Ui,
    setter: &ParamSetter,
    param: &P,
    step: Option<f64>,
) -> Response {
    let mut value = f64::from(param.unmodulated_normalized_value());
    let mut slider = Slider::new(&mut value, 0.0..=1.0)
        .clamping(SliderClamping::Edits)
        .trailing_fill(true)
        .update_while_editing(false)
        .custom_formatter(|v, _| param.normalized_value_to_string(v as f32, true))
        .custom_parser(|text| parse(param, text).map(f64::from));
    if let Some(step) = step {
        slider = slider.step_by(step);
    }
    let response = ui.add(slider);
    send(
        setter,
        param,
        &response,
        response.changed().then_some(value as f32),
    );
    response
}

#[cfg(test)]
mod tests {
    use egui::{Event, Key, Modifiers, RawInput};

    use super::*;
    use crate::banks::BANKS;
    use crate::dsp::Wavetable;
    use crate::modulation::params::EnvParams;
    use crate::params::SynthParams;
    use crate::ui::testing::{Host, key};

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

    fn clavier<P: Param>(param: &P) {
        let (ctx, host) = (egui::Context::default(), Host::default());
        frame(&ctx, &host, param, vec![]);
        frame(&ctx, &host, param, vec![]);
        assert!(host.take().is_empty(), "rien n'est envoyé sans action");
        frame(&ctx, &host, param, key(Key::Tab));
        // Un réglage déjà au maximum ne peut que descendre.
        let at_max = param.unmodulated_normalized_value() >= 1.0;
        let arrow = if at_max {
            Key::ArrowLeft
        } else {
            Key::ArrowRight
        };
        frame(&ctx, &host, param, key(arrow));
        frame(&ctx, &host, param, vec![]);
        assert_eq!(host.take(), ["begin", "set", "end"], "{}", param.name());
    }

    #[test]
    fn chaque_reglage_repond_au_clavier() {
        let p = SynthParams::default();
        let env = |env: &EnvParams| {
            for param in [&env.attack, &env.decay, &env.sustain, &env.release] {
                clavier(param);
            }
        };
        for osc in &p.osc {
            clavier(&osc.semis);
            clavier(&osc.unison);
            clavier(&osc.warp);
            for param in [
                &osc.position,
                &osc.fine,
                &osc.detune,
                &osc.width,
                &osc.phase,
                &osc.warp_amount,
            ] {
                clavier(param);
            }
        }
        for source in p.sources() {
            clavier(source.on);
            clavier(source.level);
            clavier(source.pan);
            clavier(source.chain);
        }
        for f in &p.filters {
            clavier(&f.kind);
            for param in [&f.cutoff, &f.resonance, &f.amount] {
                clavier(param);
            }
        }
        clavier(&p.sub.wave);
        clavier(&p.sub.octave);
        clavier(&p.sub.fine);
        clavier(&p.sub.phase);
        for noise in &p.noise {
            clavier(&noise.kind);
            clavier(&noise.semis);
            clavier(&noise.start);
            clavier(&noise.repeat);
            clavier(&noise.track);
        }
        for volume in [&p.sub.volume, &p.noise[0].volume, &p.noise[1].volume] {
            clavier(&volume.delay);
            env(&volume.env);
        }
        env(&p.env);
        env(&p.filter_env);
        clavier(&p.mono);
        clavier(&p.glide);
        clavier(&p.gain);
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
        let (ctx, slot) = (egui::Context::default(), FileSlot::<Wavetable>::default());
        let files = ["a.wav".to_owned(), "b.wav".to_owned()];
        let mut opened = 0;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                opened += usize::from(file_menu(
                    ui,
                    "Wavetable",
                    "Intégrée",
                    &slot,
                    &files,
                    &BANKS,
                ));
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
        let (ctx, slot) = (egui::Context::default(), FileSlot::<Wavetable>::default());
        let last = BANKS.last().unwrap().tables.last().unwrap();
        let mut visible = false;
        let mut frame = |events| {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                file_menu(ui, "Wavetable", "Intégrée", &slot, &[], &BANKS);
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
    fn un_glissement_forme_un_seul_geste() {
        let p = SynthParams::default();
        let (ctx, host) = (egui::Context::default(), Host::default());
        let rect = frame(&ctx, &host, &p.env.sustain, vec![]).rect;
        let button = |x, pressed| Event::PointerButton {
            pos: egui::pos2(x, rect.center().y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let to = |x| Event::PointerMoved(egui::pos2(x, rect.center().y));
        let x = rect.left() + 10.0;
        frame(&ctx, &host, &p.env.sustain, vec![to(x)]);
        frame(&ctx, &host, &p.env.sustain, vec![button(x, true)]);
        frame(&ctx, &host, &p.env.sustain, vec![to(x + 20.0)]);
        frame(&ctx, &host, &p.env.sustain, vec![to(x + 40.0)]);
        frame(&ctx, &host, &p.env.sustain, vec![button(x + 40.0, false)]);
        frame(&ctx, &host, &p.env.sustain, vec![]);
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
