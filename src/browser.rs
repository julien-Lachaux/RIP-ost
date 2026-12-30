//! Navigateur de presets : choix, passage au suivant, enregistrement.

use std::path::PathBuf;
use std::sync::Mutex;

use egui::containers::menu::{MenuButton, MenuConfig, SubMenuButton};
use egui::{
    Align, Atom, AtomExt, Button, FocusDirection, Frame, Id, IntoAtoms, Key, Layout, Modal,
    PopupCloseBehavior, RichText, Role, ScrollArea, Shape, Stroke, TextEdit, TextWrapMode, Ui,
    WidgetInfo, vec2,
};
use nice_plug::context::gui::GuiContext;

use crate::factory::FACTORY;
use crate::params::{PresetName, SynthParams};
use crate::ui::{focus_ring, menu_item, menu_row};
use crate::{presets, theme};

#[derive(Clone, PartialEq)]
struct Entry {
    /// Catégorie d'un preset d'origine, `None` pour ceux de l'utilisateur.
    category: Option<&'static str>,
    name: String,
}

impl Entry {
    fn preset(&self) -> PresetName {
        (self.category.is_none(), self.name.clone())
    }

    fn category(&self) -> &'static str {
        self.category.unwrap_or("Mes presets")
    }
}

/// Un seul filtre à la fois : seuls les presets d'origine ont une catégorie.
#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Factory,
    User,
    Category(&'static str),
}

/// Texte comparable : sans majuscules ni accents, même décomposés.
fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.to_lowercase().replace('œ', "oe").chars() {
        folded.push(match c {
            'à' | 'â' | 'ä' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            '\u{300}'..='\u{36f}' => continue,
            _ => c,
        });
    }
    folded
}

/// Colonne du navigateur, pour y circuler avec les flèches.
#[derive(Default)]
struct Column {
    rows: Vec<Id>,
    selected: Option<Id>,
}

impl Column {
    /// Ligne de la colonne, vraie quand elle est choisie. `go` est la ligne qui doit recevoir le focus.
    fn row<'a>(
        &mut self,
        ui: &mut Ui,
        go: Option<Id>,
        selected: bool,
        text: impl IntoAtoms<'a>,
    ) -> bool {
        let response = menu_row(ui, selected, text);
        if go == Some(response.id) {
            response.request_focus();
            response.scroll_to_me(None);
        }
        if selected {
            self.selected = Some(response.id);
        }
        self.rows.push(response.id);
        response.clicked()
    }

    /// Ligne choisie, ou la première.
    fn start(&self) -> Option<Id> {
        self.selected.or(self.rows.first().copied())
    }
}

/// Élément où mène une flèche, depuis `focused`. Au-dessus des colonnes, il y a la recherche.
fn arrow(key: Key, focused: Id, search: Id, filters: &Column, results: &Column) -> Option<Id> {
    if focused == search {
        let first = results.rows.first().copied();
        return first.filter(|_| key == Key::ArrowDown);
    }
    for (column, other, side) in [
        (filters, results, Key::ArrowRight),
        (results, filters, Key::ArrowLeft),
    ] {
        let Some(i) = column.rows.iter().position(|&id| id == focused) else {
            continue;
        };
        return match key {
            Key::ArrowDown => column.rows.get(i + 1).copied(),
            Key::ArrowUp if i == 0 => Some(search),
            Key::ArrowUp => Some(column.rows[i - 1]),
            _ if key == side => other.start(),
            _ => None,
        };
    }
    None
}

pub struct Browser {
    dir: Option<PathBuf>,
    entries: Vec<Entry>,
    current: Option<Entry>,
    /// Dernier nom lu dans l'état du plugin.
    seen: PresetName,
    /// Nom saisi pour l'enregistrement.
    name: String,
    status: String,
    /// Le nom saisi est déjà pris : on attend une confirmation.
    confirm: bool,
    /// Le navigateur est affiché par-dessus la fenêtre.
    pub open: bool,
    /// Il vient d'être fermé.
    closed: bool,
    search: String,
    filter: Filter,
    /// Élément du navigateur qui prend le focus à la prochaine image.
    go: Option<Id>,
}

impl Browser {
    pub fn new(dir: Option<PathBuf>) -> Self {
        let mut browser = Self {
            dir,
            entries: Vec::new(),
            current: None,
            seen: PresetName::default(),
            name: String::new(),
            status: String::new(),
            confirm: false,
            open: false,
            closed: false,
            search: String::new(),
            filter: Filter::All,
            go: None,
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

    /// Affiche le nom gardé dans l'état du plugin quand il change : l'hôte a pu recharger un projet.
    fn follow(&mut self, preset: &Mutex<PresetName>) {
        let preset = preset.lock().unwrap();
        if *preset == self.seen {
            return;
        }
        self.seen = preset.clone();
        // Un preset absent de cette machine garde son nom affiché.
        let known = self.entries.iter().find(|e| e.preset() == *preset);
        self.current = known.cloned().or_else(|| {
            (!preset.1.is_empty()).then(|| Entry {
                category: None,
                name: preset.1.clone(),
            })
        });
    }

    /// Choix du preset, en colonne sur toute la largeur. `message` reçoit le résultat d'un chargement ou d'un enregistrement.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        params: &SynthParams,
        context: &GuiContext,
        message: &mut String,
    ) {
        self.follow(&params.preset);
        let mut chosen = None;
        let width = ui.available_width();
        ui.vertical_centered(|ui| ui.weak("Preset"));
        let size = vec2(width, ui.spacing().interact_size.y);
        ui.allocate_ui(size, |ui| {
            if let Some(entry) = self.menu(ui, size) {
                chosen = Some(entry);
            }
        });
        ui.horizontal(|ui| {
            let half = vec2((width - ui.spacing().item_spacing.x) / 2.0, size.y);
            for (text, name, step) in [("‹", "Preset précédent", -1), ("›", "Preset suivant", 1)]
            {
                let response = ui
                    .add_sized(half, Button::new(RichText::new(text).size(20.0)))
                    .on_hover_text(name);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                focus_ring(ui, &response);
                if response.clicked() {
                    chosen = self.neighbour(step);
                }
            }
        });
        let browse = ui.add_sized(size, Button::new("Parcourir…"));
        focus_ring(ui, &browse);
        let opening = browse.clicked();
        if opening {
            self.refresh();
            self.search.clear();
            self.status.clear();
            self.open = true;
        }
        if std::mem::take(&mut self.closed) {
            browse.request_focus();
        }
        if self.open {
            if let Some(entry) = self.window(ui, opening) {
                chosen = Some(entry);
            }
            // Le focus attend l'image suivante : le navigateur bloque encore la fenêtre pendant celle-ci.
            self.closed = !self.open;
            if self.closed {
                ui.ctx().request_repaint();
            }
        }
        let stay = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        MenuButton::from_button(Button::new("Enregistrer…").min_size(size))
            .config(stay)
            .ui(ui, |ui| self.save_menu(ui, params, context, message));
        if let Some(entry) = chosen {
            self.load(context, entry);
            message.clone_from(&self.status);
        }
    }

    /// Menu déroulant : un sous-menu par catégorie.
    fn menu(&mut self, ui: &mut Ui, size: egui::Vec2) -> Option<Entry> {
        let mut chosen = None;
        let text = self.current.as_ref().map_or("Choisir…", |e| &e.name);
        let button = Button::new(text)
            .truncate()
            .right_text("".atom_size(vec2(10.0, 6.0)))
            .min_size(size);
        let (response, _) = MenuButton::from_button(button).ui(ui, |ui| {
            for entries in self.entries.chunk_by(|a, b| a.category == b.category) {
                let here = self.current.as_ref();
                let button = Button::new(entries[0].category())
                    .selected(here.is_some_and(|e| e.category == entries[0].category))
                    .right_text(SubMenuButton::arrow_atom(None));
                let (response, _) = SubMenuButton::from_button(button).ui(ui, |ui| {
                    ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                        for entry in entries {
                            if menu_item(ui, here == Some(entry), &entry.name) {
                                chosen = Some(entry.clone());
                            }
                        }
                    });
                });
                focus_ring(ui, &response);
            }
        });
        focus_ring(ui, &response);
        // La police n'a pas de flèche vers le bas.
        let tip = response.rect.right_center() - vec2(14.0, -3.0);
        let points = [vec2(-5.0, -6.0), vec2(5.0, -6.0), vec2(0.0, 0.0)];
        let arrow = points.map(|d| tip + d).to_vec();
        let color = ui.visuals().text_color();
        let arrow = Shape::convex_polygon(arrow, color, Stroke::NONE);
        ui.painter().add(arrow);
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, true, "Preset");
            info.current_text_value = Some(text.into());
            info
        });
        if response.clicked() {
            self.refresh();
        }
        chosen
    }

    /// Presets du filtre choisi dont le nom ou la catégorie contient tous les mots cherchés.
    fn results(&self) -> Vec<&Entry> {
        let search = fold(&self.search);
        self.entries
            .iter()
            .filter(|e| match self.filter {
                Filter::All => true,
                Filter::Factory => e.category.is_some(),
                Filter::User => e.category.is_none(),
                Filter::Category(name) => e.category == Some(name),
            })
            .filter(|e| {
                let text = fold(&format!("{} {}", e.name, e.category()));
                search.split_whitespace().all(|word| text.contains(word))
            })
            .collect()
    }

    /// Navigateur par-dessus la fenêtre. Il reste ouvert après un choix, pour enchaîner les écoutes.
    fn window(&mut self, ui: &Ui, opening: bool) -> Option<Entry> {
        const HEIGHT: f32 = 560.0;
        let theme = theme::current();
        let mut chosen = None;
        let frame = Frame::popup(ui.style()).fill(theme.pan).inner_margin(16.0);
        let modal = Modal::new(Id::unique("navigateur de presets")).frame(frame);
        let modal = modal.show(ui.ctx(), |ui| {
            ui.set_width(760.0);
            ui.spacing_mut().interact_size.y = 28.0;
            let go = self.go.take();
            let search = ui.horizontal(|ui| {
                let label = ui.label("Rechercher");
                let field = TextEdit::singleline(&mut self.search)
                    .hint_text("Nom ou catégorie")
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(300.0);
                let field = ui.add(field).labelled_by(label.id);
                focus_ring(ui, &field);
                let pressed = |key| ui.input(|i| i.key_pressed(key));
                if opening || go == Some(field.id) {
                    field.request_focus();
                } else if field.lost_focus() && pressed(Key::Enter) {
                    chosen = self.results().first().map(|&e| e.clone());
                    field.request_focus();
                }
                let count = self.results().len();
                ui.label(format!(
                    "{count} preset{}",
                    if count > 1 { "s" } else { "" }
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = ui.button("Fermer");
                    focus_ring(ui, &close);
                    if close.clicked() {
                        ui.close();
                    }
                });
                field.id
            });
            let (mut filters, mut rows) = (Column::default(), Column::default());
            ui.label(&self.status);
            let columns = Layout::left_to_right(Align::Min);
            ui.allocate_ui_with_layout(vec2(760.0, HEIGHT), columns, |ui| {
                let list = Layout::top_down_justified(Align::Min);
                ui.allocate_ui_with_layout(vec2(180.0, HEIGHT), list, |ui| {
                    self.filters(ui, go, &mut filters);
                });
                ui.separator();
                let size = vec2(ui.available_width(), HEIGHT);
                ui.allocate_ui_with_layout(size, list, |ui| {
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                    let area = ScrollArea::vertical().id_salt("résultats");
                    area.auto_shrink(false).show(ui, |ui| {
                        let results = self.results();
                        if results.is_empty() {
                            ui.label("Aucun preset ne correspond.");
                        }
                        for entry in results {
                            let selected = self.current.as_ref() == Some(entry);
                            let text = (entry.name.as_str(), Atom::grow(), entry.category());
                            if rows.row(ui, go, selected, text) {
                                chosen = Some(entry.clone());
                            }
                        }
                    });
                });
            });
            let arrows = [
                Key::ArrowDown,
                Key::ArrowUp,
                Key::ArrowLeft,
                Key::ArrowRight,
            ];
            if let Some(key) = ui.input(|i| arrows.into_iter().find(|&k| i.key_pressed(k))) {
                // egui donnerait le focus à la fenêtre cachée derrière.
                ui.memory_mut(|m| m.move_focus(FocusDirection::None));
                let focused = ui.memory(|m| m.focused());
                self.go = focused.and_then(|id| arrow(key, id, search.inner, &filters, &rows));
                ui.ctx().request_repaint();
            }
        });
        self.open = !modal.should_close();
        chosen
    }

    fn filters(&mut self, ui: &mut Ui, go: Option<Id>, column: &mut Column) {
        ScrollArea::vertical().id_salt("filtres").show(ui, |ui| {
            let mut choice = |ui: &mut Ui, filter, name| {
                if column.row(ui, go, self.filter == filter, name) {
                    self.filter = filter;
                }
            };
            ui.strong("Origine");
            choice(ui, Filter::All, "Tous");
            choice(ui, Filter::Factory, "D'origine");
            choice(ui, Filter::User, "Mes presets");
            ui.add_space(8.0);
            ui.strong("Catégorie");
            for group in FACTORY.chunk_by(|a, b| a.category == b.category) {
                let name = group[0].category;
                choice(ui, Filter::Category(name), name);
            }
        });
    }

    fn save_menu(
        &mut self,
        ui: &mut Ui,
        params: &SynthParams,
        context: &GuiContext,
        message: &mut String,
    ) {
        let label = ui.label("Nom du preset");
        let field = ui
            .add(TextEdit::singleline(&mut self.name).desired_width(260.0))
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
                return ui.button("Enregistrer").clicked() && self.save(params, context, false);
            }
            if ui.button("Remplacer").clicked() {
                return self.save(params, context, true);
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
            Ok(mut state) => {
                let name = serde_json::to_string(&entry.preset()).expect("du texte simple");
                state.fields.insert("preset".into(), name);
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
    fn save(&mut self, params: &SynthParams, context: &GuiContext, replace: bool) -> bool {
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
                let entry = Entry {
                    category: None,
                    name,
                };
                *params.preset.lock().unwrap() = entry.preset();
                self.current = Some(entry);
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
            .ok_or_else(|| "dossier personnel introuvable".into())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::{Event, RawInput};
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
        params: SynthParams,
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
                params: SynthParams::default(),
                dir,
            }
        }
        fn save(&mut self, name: &str, value: f32, replace: bool) {
            set_attack(&self.context, value);
            self.browser.name = name.into();
            self.browser.save(&self.params, &self.context, replace);
        }
        fn frame(&mut self, ctx: &egui::Context, events: Vec<Event>) {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                self.browser
                    .ui(ui, &self.params, &self.context, &mut String::new());
            });
            output.textures_delta.clear();
        }
        fn press(&mut self, ctx: &egui::Context, key: Option<Key>) {
            self.frame(ctx, key.map_or(vec![], crate::ui::testing::key));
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
        let mut press = |key| b.press(&ctx, key);
        press(None);
        press(Some(Key::Tab));
        press(Some(Key::Enter));
        for _ in 0..3 {
            press(None);
        }
        // La catégorie, puis son premier preset.
        for key in [Key::ArrowDown, Key::ArrowRight, Key::Enter] {
            press(Some(key));
            press(None);
            press(None);
        }
        assert_eq!(attack(&b.context), 0.005, "le preset Init est chargé");
    }

    #[test]
    fn la_recherche_ignore_les_accents_et_suit_le_filtre() {
        let mut b = Bench::new("recherche");
        b.save("Ma sirène à moi", 0.25, false);
        let mut names = |search: &str, filter| {
            b.browser.search = search.into();
            b.browser.filter = filter;
            let results = b.browser.results().into_iter();
            results.map(|e| e.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names("SIRENE", Filter::All), ["Sirène", "Ma sirène à moi"]);
        assert_eq!(names("sire\u{300}ne", Filter::Factory), ["Sirène"]);
        assert_eq!(fold("Cœur ÇÀ"), "coeur ca");
        assert_eq!(names("", Filter::User), ["Ma sirène à moi"]);
        assert_eq!(names("mental kick", Filter::All), ["Kick mentalcore"]);
        assert_eq!(names("", Filter::Category("Acidcore")).len(), 6);
        assert!(names("sirène", Filter::Category("Acidcore")).is_empty());
        assert_eq!(names("", Filter::All).len(), FACTORY.len() + 1);
    }

    #[test]
    fn le_nom_suit_l_etat_recharge_par_l_hote() {
        let mut b = Bench::new("nom");
        let ctx = egui::Context::default();
        b.step(1);
        let name = |b: &Bench| b.browser.current.as_ref().map(|e| e.name.clone());
        assert_eq!(name(&b).unwrap(), "Init");
        let saved = b.context.get_state();
        // Le projet rouvert contient le preset ; un état plus ancien remplace ensuite ce nom.
        b.params.deserialize_fields(&saved.fields);
        b.browser.current = None;
        b.press(&ctx, None);
        assert_eq!(name(&b).unwrap(), "Init");
        for (user, preset, category) in [
            (false, "Hoover", Some("Frenchcore")),
            (true, "Absent", None),
        ] {
            *b.params.preset.lock().unwrap() = (user, preset.into());
            b.press(&ctx, None);
            assert_eq!(name(&b).unwrap(), preset);
            assert_eq!(b.browser.current.as_ref().unwrap().category, category);
        }
    }

    #[test]
    fn le_navigateur_s_utilise_au_clavier_et_reste_ouvert() {
        let mut b = Bench::new("navigateur");
        let ctx = egui::Context::default();
        b.press(&ctx, None);
        for _ in 0..4 {
            b.press(&ctx, Some(Key::Tab));
        }
        b.press(&ctx, Some(Key::Enter));
        b.press(&ctx, None);
        assert!(b.browser.open);
        b.frame(&ctx, vec![Event::Text("acid".into())]);
        assert_eq!(b.browser.search, "acid", "la recherche a le focus");
        let names: Vec<_> = b.browser.results().iter().map(|e| e.name.clone()).collect();
        b.press(&ctx, Some(Key::Enter));
        b.press(&ctx, None);
        assert_eq!(b.browser.current.as_ref().unwrap().name, names[0]);
        for _ in 0..2 {
            b.press(&ctx, Some(Key::ArrowDown));
            b.press(&ctx, None);
        }
        b.press(&ctx, Some(Key::Enter));
        b.press(&ctx, None);
        assert_eq!(b.browser.current.as_ref().unwrap().name, names[1]);
        // Jusqu'au dernier et au-delà, puis au filtre voisin et retour à la recherche.
        for _ in 0..names.len() {
            b.press(&ctx, Some(Key::ArrowDown));
            b.press(&ctx, None);
        }
        b.press(&ctx, Some(Key::Enter));
        b.press(&ctx, None);
        assert_eq!(
            b.browser.current.as_ref().unwrap().name,
            names[names.len() - 1]
        );
        for key in [Key::ArrowLeft, Key::ArrowDown, Key::Enter] {
            b.press(&ctx, Some(key));
            b.press(&ctx, None);
        }
        assert!(b.browser.filter == Filter::Factory);
        for _ in 0..2 {
            b.press(&ctx, Some(Key::ArrowUp));
            b.press(&ctx, None);
        }
        b.frame(&ctx, vec![Event::Text("x".into())]);
        assert_eq!(b.browser.search, "acidx");
        assert!(b.browser.open, "un choix ne ferme pas le navigateur");
        b.press(&ctx, Some(Key::Escape));
        assert!(!b.browser.open);
        b.press(&ctx, None);
        b.press(&ctx, Some(Key::Enter));
        assert!(b.browser.open, "le focus est revenu sur le bouton");
    }
}
