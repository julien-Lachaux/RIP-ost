//! Navigateur de presets : choix, passage au suivant, enregistrement.

use std::path::PathBuf;

use egui::containers::menu::{MenuButton, MenuConfig};
use egui::{ComboBox, PopupCloseBehavior, Role, TextEdit, Ui, WidgetInfo};
use nice_plug::context::gui::GuiContext;

use crate::factory::FACTORY;
use crate::presets;
use crate::ui::{focus_ring, menu_item};

#[derive(Clone, PartialEq)]
struct Entry {
    /// Catégorie d'un preset d'origine, `None` pour ceux de l'utilisateur.
    category: Option<&'static str>,
    name: String,
}

pub struct Browser {
    dir: Option<PathBuf>,
    entries: Vec<Entry>,
    current: Option<Entry>,
    /// Nom saisi pour l'enregistrement.
    name: String,
    status: String,
    /// Le nom saisi est déjà pris : on attend une confirmation.
    confirm: bool,
}

impl Browser {
    pub fn new(dir: Option<PathBuf>) -> Self {
        let mut browser = Self {
            dir,
            entries: Vec::new(),
            current: None,
            name: String::new(),
            status: String::new(),
            confirm: false,
        };
        browser.refresh();
        browser
    }

    /// Relit le dossier : l'utilisateur a pu y déposer des fichiers.
    pub fn refresh(&mut self) {
        let user = match self.dir.as_deref().map(presets::list) {
            Some(Ok(names)) => names,
            Some(Err(e)) => {
                self.status = format!("Dossier de presets illisible : {e}.");
                Vec::new()
            }
            None => Vec::new(),
        };
        let factory = FACTORY.iter().map(|preset| Entry {
            category: Some(preset.category),
            name: preset.name.into(),
        });
        let user = user.into_iter().map(|name| Entry {
            category: None,
            name,
        });
        self.entries = factory.chain(user).collect();
    }

    /// Barre de presets. `message` reçoit le résultat d'un chargement ou d'un enregistrement.
    pub fn ui(&mut self, ui: &mut Ui, context: &GuiContext, message: &mut String) {
        let mut chosen = None;
        let step = |ui: &mut Ui, text: &str, name: &str| {
            let response = ui.button(text).on_hover_text(name);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
            response.clicked()
        };
        if step(ui, "‹", "Preset précédent") {
            chosen = self.neighbour(-1);
        }
        let text = self.current.as_ref().map_or("Choisir…", |e| &e.name);
        let combo = ComboBox::from_id_salt("presets")
            .width(230.0)
            .truncate()
            .selected_text(text)
            .show_ui(ui, |ui| {
                for (i, entry) in self.entries.iter().enumerate() {
                    let first = i == 0 || self.entries[i - 1].category != entry.category;
                    if first {
                        ui.strong(entry.category.unwrap_or("Mes presets"));
                    }
                    let selected = self.current.as_ref() == Some(entry);
                    if menu_item(ui, selected, &entry.name) {
                        chosen = Some(entry.clone());
                    }
                }
            })
            .response;
        combo.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, true, "Preset");
            info.current_text_value = Some(text.into());
            info
        });
        if combo.clicked() {
            self.refresh();
        }
        if step(ui, "›", "Preset suivant") {
            chosen = self.neighbour(1);
        }
        let stay = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        MenuButton::new("Enregistrer…")
            .config(stay)
            .ui(ui, |ui| self.save_menu(ui, context, message));
        if let Some(entry) = chosen {
            self.load(context, entry);
            message.clone_from(&self.status);
        }
    }

    fn save_menu(&mut self, ui: &mut Ui, context: &GuiContext, message: &mut String) {
        ui.set_min_width(260.0);
        let label = ui.label("Nom du preset");
        let field = ui
            .add(TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY))
            .labelled_by(label.id);
        focus_ring(ui, &field);
        if field.changed() {
            self.confirm = false;
            self.status.clear();
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        let saved = ui.horizontal(|ui| {
            if !self.confirm {
                return ui.button("Enregistrer").clicked() && self.save(context, false);
            }
            if ui.button("Remplacer").clicked() {
                return self.save(context, true);
            }
            if ui.button("Annuler").clicked() {
                self.confirm = false;
                self.status.clear();
            }
            false
        });
        if saved.inner {
            message.clone_from(&self.status);
            self.status.clear();
            ui.close();
        }
    }

    /// Preset voisin, en boucle ; le premier ou le dernier si aucun n'est choisi.
    fn neighbour(&self, step: isize) -> Option<Entry> {
        let len = self.entries.len() as isize;
        let current = self
            .entries
            .iter()
            .position(|e| Some(e) == self.current.as_ref());
        let next = match current {
            Some(i) => (i as isize + step).rem_euclid(len),
            None if step > 0 => 0,
            None => len - 1,
        };
        self.entries.get(next as usize).cloned()
    }

    fn load(&mut self, context: &GuiContext, entry: Entry) {
        let state = if entry.category.is_some() {
            FACTORY
                .iter()
                .find(|preset| preset.name == entry.name)
                .ok_or_else(|| "preset absent".into())
                .and_then(|preset| presets::parse(preset.json.as_bytes()))
        } else {
            self.dir().and_then(|dir| presets::load(&dir, &entry.name))
        };
        self.confirm = false;
        self.status = match state {
            Ok(state) => {
                context.set_state(state);
                self.name.clone_from(&entry.name);
                String::new()
            }
            Err(e) => format!("« {} » n'est pas chargé : {e}.", entry.name),
        };
        // Même en cas d'échec, pour que « Suivant » passe au-delà d'un fichier abîmé.
        self.current = Some(entry);
    }

    /// Vrai quand le preset est enregistré.
    fn save(&mut self, context: &GuiContext, replace: bool) -> bool {
        let dir = match self.dir() {
            Ok(dir) => dir,
            Err(e) => {
                self.status = e;
                return false;
            }
        };
        self.confirm = !replace && presets::exists(&dir, &self.name);
        if self.confirm {
            self.status = format!("« {} » existe déjà.", self.name.trim());
            return false;
        }
        match presets::save(&dir, &self.name, &context.get_state(), replace) {
            Ok(name) => {
                self.status = format!("« {name} » est enregistré.");
                self.current = Some(Entry {
                    category: None,
                    name,
                });
                self.refresh();
                true
            }
            Err(e) => {
                self.status = format!("Pas enregistré : {e}.");
                false
            }
        }
    }

    fn dir(&self) -> Result<PathBuf, String> {
        self.dir
            .clone()
            .ok_or_else(|| "dossier personnel introuvable (HOME)".into())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use egui::{Event, Key, Modifiers, RawInput};
    use nice_plug::plugin::ParamValue;
    use nice_plug::prelude::*;

    use super::*;

    /// Hôte factice qui garde l'état du plugin.
    struct Host(Mutex<PluginState>);

    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {}
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            self.0.lock().unwrap().clone()
        }
        fn set_state(&self, state: PluginState) {
            *self.0.lock().unwrap() = state;
        }
        fn request_restart(&self) {}
    }

    fn set_attack(context: &GuiContext, value: f32) {
        let mut state = context.get_state();
        state.params.insert("attack".into(), ParamValue::F32(value));
        context.set_state(state);
    }

    fn attack(context: &GuiContext) -> f32 {
        match context.get_state().params["attack"] {
            ParamValue::F32(v) => v,
            ref other => panic!("{other:?}"),
        }
    }

    struct Bench {
        browser: Browser,
        context: GuiContext,
        dir: PathBuf,
    }

    impl Bench {
        fn new(test: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("rip-ost-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let init = presets::parse(FACTORY[0].json.as_bytes()).unwrap();
            Self {
                browser: Browser::new(Some(dir.clone())),
                context: GuiContext::new(Arc::new(Host(Mutex::new(init)))),
                dir,
            }
        }
        fn save(&mut self, name: &str, value: f32, replace: bool) {
            set_attack(&self.context, value);
            self.browser.name = name.into();
            self.browser.save(&self.context, replace);
        }
        fn step(&mut self, step: isize) -> &str {
            let entry = self.browser.neighbour(step).unwrap();
            self.browser.load(&self.context, entry);
            &self.browser.current.as_ref().unwrap().name
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn remplacer_un_preset_demande_confirmation() {
        let mut b = Bench::new("confirmer");
        b.save("Basse", 0.25, false);
        assert!(!b.browser.confirm, "{}", b.browser.status);
        b.save("Basse", 0.5, false);
        assert!(b.browser.confirm);
        b.step(-1);
        b.step(1);
        assert_eq!(attack(&b.context), 0.25, "rien n'est remplacé sans accord");
        b.save("Basse", 0.5, true);
        set_attack(&b.context, 1.0);
        b.step(-1);
        b.step(1);
        assert_eq!(attack(&b.context), 0.5);
    }

    #[test]
    fn suivant_et_precedent_bouclent_et_passent_un_fichier_abime() {
        let mut b = Bench::new("voisins");
        b.save("A", 0.25, false);
        b.save("C", 0.75, false);
        std::fs::write(b.dir.join("B.ripost"), b"{").unwrap();
        b.browser.refresh();
        b.browser.current = None;
        let factory = FACTORY.len();
        for _ in 0..factory {
            b.step(1);
        }
        assert_eq!(b.step(1), "A");
        assert_eq!(b.step(1), "B");
        assert!(b.browser.status.contains("B"));
        assert_eq!(attack(&b.context), 0.25, "le son ne change pas");
        assert_eq!(b.step(1), "C");
        assert!(b.browser.status.is_empty());
        assert_eq!(b.step(1), FACTORY[0].name);
        assert_eq!(b.step(-1), "C");
    }

    #[test]
    fn choisir_un_preset_au_clavier() {
        let mut b = Bench::new("clavier");
        set_attack(&b.context, 1.0);
        let ctx = egui::Context::default();
        let mut press = |key: Option<Key>| {
            let events = key.map_or(vec![], |key| {
                [true, false]
                    .map(|pressed| Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    })
                    .to_vec()
            });
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                b.browser.ui(ui, &b.context, &mut String::new());
            });
            output.textures_delta.clear();
        };
        press(None);
        // Après le bouton « Preset précédent ».
        press(Some(Key::Tab));
        press(Some(Key::Tab));
        press(Some(Key::Enter));
        for _ in 0..3 {
            press(None);
        }
        press(Some(Key::ArrowDown));
        press(None);
        press(Some(Key::Enter));
        press(None);
        assert_eq!(attack(&b.context), 0.005, "le preset Init est chargé");
    }
}
