//! Navigateur de presets : choix, passage au suivant, enregistrement.

use std::path::PathBuf;
use std::sync::Mutex;

use egui::containers::menu::{MenuButton, SubMenuButton};
use egui::{
    Align, Align2, Atom, AtomExt, Button, Color32, Context, Event, FocusDirection, Frame, Id,
    IntoAtoms, Key, Layout, Margin, Modal, ModalResponse, Rect, RichText, Role, ScrollArea, Sense,
    Shape, Stroke, TextEdit, TextWrapMode, Ui, UiBuilder, WidgetInfo, vec2,
};
use nice_plug::context::gui::GuiContext;

use crate::factory::FACTORY;
use crate::params::{PresetName, SynthParams};
use crate::ui::{at_right, focus_ring, heading, menu_item};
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

/// Fenêtre affichée par-dessus les autres.
#[derive(Clone, Copy, PartialEq)]
pub enum Dialog {
    Browse,
    Save,
}

impl Dialog {
    /// Contenu large de `width`, sur un voile noir. Il garde le clavier et la souris pour lui.
    fn show<T>(
        ctx: &Context,
        name: &str,
        width: f32,
        add: impl FnOnce(&mut Ui) -> T,
    ) -> ModalResponse<T> {
        let theme = theme::current();
        let frame = Frame::new()
            .fill(theme.pan)
            .stroke(Stroke::new(2.0, theme.bd))
            .corner_radius(4.0)
            .inner_margin(16.0);
        let modal = Modal::new(Id::unique(name)).backdrop_color(Color32::from_black_alpha(184));
        modal.frame(frame).show(ctx, |ui| {
            let role = UiBuilder::new().accessibility_role(Role::Dialog);
            ui.scope_builder(role.accessibility_label(name), |ui| {
                ui.set_width(width);
                ui.spacing_mut().interact_size.y = 32.0;
                ui.spacing_mut().button_padding.x = 12.0;
                ui.spacing_mut().item_spacing = vec2(10.0, 12.0);
                add(ui)
            })
            .inner
        })
    }
}

/// Champ de texte haut de 36.
fn field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text)
        .align(Align2::LEFT_CENTER)
        .background_color(theme::current().ctl)
        .margin(Margin::symmetric(10, 0))
        .min_size(vec2(0.0, 36.0))
}

/// Boutons du navigateur rangés sur `columns` colonnes, pour y circuler avec les flèches.
struct Grid {
    columns: usize,
    rows: Vec<Id>,
    selected: Option<Id>,
}

impl Grid {
    /// Écart entre deux boutons.
    const GAP: f32 = 4.0;

    fn new(columns: usize) -> Self {
        Self {
            columns,
            rows: Vec::new(),
            selected: None,
        }
    }

    /// Bouton suivant, vrai quand il est choisi. `go` est celui qui doit recevoir le focus.
    fn button<'a>(
        &mut self,
        ui: &mut Ui,
        height: f32,
        go: Option<Id>,
        selected: bool,
        text: impl IntoAtoms<'a>,
    ) -> bool {
        let button = Button::selectable(selected, text).frame_when_inactive(true);
        let button = button.min_size(vec2(0.0, height));
        let response = ui.add(button);
        focus_ring(ui, &response);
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

    /// Bouton choisi, ou le premier.
    fn start(&self) -> Option<Id> {
        self.selected.or(self.rows.first().copied())
    }
}

/// Élément où mène une flèche, depuis `focused`. Au-dessus des boutons, il y a la recherche.
fn arrow(key: Key, focused: Id, search: Id, filters: &Grid, results: &Grid) -> Option<Id> {
    if focused == search {
        let first = results.rows.first().copied();
        return first.filter(|_| key == Key::ArrowDown);
    }
    for (grid, other, side) in [
        (filters, results, Key::ArrowRight),
        (results, filters, Key::ArrowLeft),
    ] {
        let Some(i) = grid.rows.iter().position(|&id| id == focused) else {
            continue;
        };
        let (columns, last) = (grid.columns, grid.rows.len() - 1);
        return match key {
            // La dernière rangée peut être incomplète.
            Key::ArrowDown if i / columns < last / columns => {
                Some(grid.rows[(i + columns).min(last)])
            }
            Key::ArrowUp if i < columns => Some(search),
            Key::ArrowUp => Some(grid.rows[i - columns]),
            Key::ArrowRight if (i + 1) % columns != 0 && i < last => Some(grid.rows[i + 1]),
            Key::ArrowLeft if i % columns != 0 => Some(grid.rows[i - 1]),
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
    pub dialog: Option<Dialog>,
    /// Celui qui vient d'être fermé : son bouton reprend le focus.
    closed: Option<Dialog>,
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
            dialog: None,
            closed: None,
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
        let mut opening = false;
        for (dialog, text) in [
            (Dialog::Browse, "Parcourir…"),
            (Dialog::Save, "Enregistrer…"),
        ] {
            let button = ui.add_sized(size, Button::new(text));
            focus_ring(ui, &button);
            if button.clicked() {
                opening = true;
                self.dialog = Some(dialog);
                self.confirm = false;
                self.search.clear();
                self.status.clear();
                self.refresh();
            }
            if self.closed == Some(dialog) {
                self.closed = None;
                button.request_focus();
            }
        }
        if let Some(dialog) = self.dialog {
            let close = match dialog {
                Dialog::Browse => {
                    let modal = self.browse(ui.ctx(), opening);
                    chosen = modal.inner.clone().or(chosen);
                    modal.should_close()
                }
                Dialog::Save => {
                    let modal = self.save_as(ui.ctx(), opening, params, context);
                    if modal.inner {
                        message.clone_from(&self.status);
                    }
                    modal.inner || modal.should_close()
                }
            };
            if close {
                self.dialog = None;
                // Le focus attend l'image suivante : la fenêtre ouverte bloque encore le reste pendant celle-ci.
                self.closed = Some(dialog);
                ui.ctx().request_repaint();
            }
        }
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

    /// Navigateur. Il reste ouvert après un choix, pour enchaîner les écoutes. Rend le preset choisi.
    fn browse(&mut self, ctx: &Context, opening: bool) -> ModalResponse<Option<Entry>> {
        Dialog::show(ctx, "Presets", 864.0, |ui| {
            let bottom = ui.cursor().top() + 604.0;
            let mut chosen = None;
            let go = self.go.take();
            let search = ui.horizontal(|ui| {
                heading(ui, "Presets", 26.0);
                ui.add_space(6.0);
                let label = ui.label(RichText::new("Rechercher").size(15.0));
                let field = field(&mut self.search)
                    .hint_text("Nom ou catégorie")
                    .desired_width(280.0);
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
                let count = format!("{count} preset{}", if count > 1 { "s" } else { "" });
                ui.weak(RichText::new(count).size(15.0));
                at_right(ui, |ui| {
                    let close = ui.button("Fermer");
                    focus_ring(ui, &close);
                    if close.clicked() {
                        ui.close();
                    }
                });
                field.id
            });
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
            let (mut filters, mut results) = (Grid::new(1), Grid::new(2));
            let size = vec2(ui.available_width(), bottom - ui.cursor().top());
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let (left, right) = rect.split_left_right_at_x(rect.left() + 197.0);
            let mut part = |rect: Rect, name: &str, add: &mut dyn FnMut(&mut Ui)| {
                let builder = UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down_justified(Align::Min))
                    .accessibility_role(Role::Group)
                    .accessibility_label(name);
                ui.scope_builder(builder, |ui| {
                    ui.spacing_mut().item_spacing = vec2(Grid::GAP, Grid::GAP);
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                    let area = ScrollArea::vertical().id_salt(name).auto_shrink(false);
                    // La marge laisse voir le contour du focus.
                    let margin = Frame::new().inner_margin(4.0);
                    area.show(ui, |ui| margin.show(ui, |ui| add(ui)));
                });
            };
            part(left, "Catégorie", &mut |ui| {
                self.filters(ui, go, &mut filters);
            });
            part(
                right.with_min_x(right.left() + 14.0),
                "Presets trouvés",
                &mut |ui| {
                    let found = self.results();
                    if found.is_empty() {
                        ui.weak(RichText::new("Aucun preset ne correspond.").size(15.0));
                    }
                    for pair in found.chunks(results.columns) {
                        ui.columns(results.columns, |columns| {
                            for (ui, &entry) in columns.iter_mut().zip(pair) {
                                let selected = self.current.as_ref() == Some(entry);
                                let category = RichText::new(entry.category()).size(13.0);
                                let text = (entry.name.as_str(), Atom::grow(), category);
                                if results.button(ui, 36.0, go, selected, text) {
                                    chosen = Some(entry.clone());
                                }
                            }
                        });
                    }
                },
            );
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
                self.go = focused.and_then(|id| arrow(key, id, search.inner, &filters, &results));
                ui.ctx().request_repaint();
            }
            chosen
        })
    }

    /// Origine, puis catégories.
    fn filters(&mut self, ui: &mut Ui, go: Option<Id>, grid: &mut Grid) {
        let origins = [
            (Filter::All, "Tous"),
            (Filter::Factory, "D’origine"),
            (Filter::User, "Mes presets"),
        ];
        let categories = FACTORY
            .chunk_by(|a, b| a.category == b.category)
            .map(|group| (Filter::Category(group[0].category), group[0].category));
        for (filter, name) in origins.into_iter().chain(categories) {
            if grid.button(ui, 32.0, go, self.filter == filter, (name, Atom::grow())) {
                self.filter = filter;
            }
        }
    }

    /// Enregistrement sous un nom. Rend vrai quand c'est fait.
    fn save_as(
        &mut self,
        ctx: &Context,
        opening: bool,
        params: &SynthParams,
        context: &GuiContext,
    ) -> ModalResponse<bool> {
        Dialog::show(ctx, "Enregistrer le preset", 384.0, |ui| {
            heading(ui, "Enregistrer", 26.0);
            let label = ui.label(RichText::new("Nom du preset").size(15.0));
            let name = field(&mut self.name)
                .char_limit(60)
                .desired_width(f32::INFINITY);
            let name = ui.add(name).labelled_by(label.id);
            focus_ring(ui, &name);
            if opening {
                name.request_focus();
            }
            if name.changed() {
                self.confirm = false;
                self.status.clear();
            }
            let enter = name.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            // La place du message est gardée : les boutons ne bougent pas quand il apparaît.
            let message = vec2(ui.available_width(), 18.0);
            ui.allocate_ui(message, |ui| {
                ui.set_min_height(message.y);
                ui.weak(&self.status);
            });
            let mut save = enter;
            ui.horizontal(|ui| {
                at_right(ui, |ui| {
                    let cancel = ui.button("Annuler");
                    focus_ring(ui, &cancel);
                    if cancel.clicked() {
                        ui.close();
                    }
                    let theme = theme::current();
                    let text = RichText::new("Enregistrer").color(theme.onk);
                    let button = ui.add(Button::new(text).fill(theme.acc));
                    focus_ring(ui, &button);
                    save |= button.clicked();
                });
            });
            // Garder la touche enfoncée ne doit pas confirmer un remplacement.
            let held = |e: &Event| matches!(e, Event::Key { repeat: true, .. });
            let held = ui.input(|i| i.events.iter().any(held));
            let saved = save && !held && self.save(params, context, self.confirm);
            if !saved && enter {
                name.request_focus();
            }
            saved
        })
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
        if self.name.trim().is_empty() {
            self.status = "Donne un nom au preset.".into();
            return false;
        }
        let dir = match self.dir() {
            Ok(dir) => dir,
            Err(e) => {
                self.status = e;
                return false;
            }
        };
        self.confirm = !replace && presets::exists(&dir, &self.name);
        if self.confirm {
            self.status = format!(
                "« {} » existe déjà. Enregistre encore pour le remplacer.",
                self.name.trim()
            );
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
            // Un preset d'origine renommé depuis : le projet garde le son et l'ancien nom.
            (false, "Kick techno", None),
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
        assert!(b.browser.dialog == Some(Dialog::Browse));
        b.frame(&ctx, vec![Event::Text("acid".into())]);
        assert_eq!(b.browser.search, "acid", "la recherche a le focus");
        let names: Vec<_> = b.browser.results().iter().map(|e| e.name.clone()).collect();
        b.press(&ctx, Some(Key::Enter));
        b.press(&ctx, None);
        assert_eq!(b.browser.current.as_ref().unwrap().name, names[0]);
        for key in [Key::ArrowDown, Key::ArrowRight] {
            b.press(&ctx, Some(key));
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
        // Le dernier est dans la colonne de gauche.
        assert_eq!(names.len() % 2, 1);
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
        assert!(
            b.browser.dialog.is_some(),
            "un choix ne ferme pas le navigateur"
        );
        b.press(&ctx, Some(Key::Escape));
        assert!(b.browser.dialog.is_none());
        b.press(&ctx, None);
        b.press(&ctx, Some(Key::Enter));
        assert!(
            b.browser.dialog.is_some(),
            "le focus est revenu sur le bouton"
        );
    }

    #[test]
    fn les_fleches_suivent_les_deux_colonnes() {
        let grid = |columns, names: &[&str]| Grid {
            rows: names.iter().map(Id::unique).collect(),
            ..Grid::new(columns)
        };
        let filters = grid(1, &["tous", "basses"]);
        let results = grid(2, &["1", "2", "3", "4", "5"]);
        let search = Id::unique("recherche");
        for (from, key, to) in [
            ("recherche", Key::ArrowDown, Some("1")),
            ("2", Key::ArrowUp, Some("recherche")),
            ("1", Key::ArrowRight, Some("2")),
            ("2", Key::ArrowRight, None),
            ("2", Key::ArrowDown, Some("4")),
            ("4", Key::ArrowDown, Some("5")),
            ("5", Key::ArrowDown, None),
            ("5", Key::ArrowRight, None),
            ("4", Key::ArrowLeft, Some("3")),
            ("3", Key::ArrowLeft, Some("tous")),
            ("basses", Key::ArrowRight, Some("1")),
            ("basses", Key::ArrowDown, None),
        ] {
            let found = arrow(key, Id::unique(from), search, &filters, &results);
            assert_eq!(found, to.map(Id::unique), "{from} {key:?}");
        }
    }

    #[test]
    fn enregistrer_au_clavier_demande_deux_fois_avant_de_remplacer() {
        let mut b = Bench::new("enregistrer");
        b.save("Basse", 0.25, false);
        set_attack(&b.context, 0.5);
        b.browser.name.clear();
        let ctx = egui::Context::default();
        b.press(&ctx, None);
        for _ in 0..5 {
            b.press(&ctx, Some(Key::Tab));
        }
        let enter = |b: &mut Bench| {
            b.press(&ctx, Some(Key::Enter));
            b.press(&ctx, None);
        };
        enter(&mut b);
        assert!(b.browser.dialog == Some(Dialog::Save));
        enter(&mut b);
        assert_eq!(b.browser.status, "Donne un nom au preset.");
        b.frame(&ctx, vec![Event::Text("Basse".into())]);
        // Touche gardée enfoncée : une seule demande.
        let down = |_| Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        for i in 0..5 {
            b.frame(&ctx, vec![down(i)]);
        }
        let release = crate::ui::testing::key(Key::Enter).split_off(1);
        b.frame(&ctx, release);
        assert!(b.browser.confirm && b.browser.dialog.is_some());
        let kept = |b: &Bench| match presets::load(&b.dir, "Basse").unwrap().params["attack"] {
            ParamValue::F32(v) => v,
            ref other => panic!("{other:?}"),
        };
        assert_eq!(kept(&b), 0.25);
        // Un autre nom annule la demande.
        b.frame(&ctx, vec![Event::Text("s".into())]);
        assert!(!b.browser.confirm);
        b.press(&ctx, Some(Key::Backspace));
        enter(&mut b);
        assert_eq!(kept(&b), 0.25);
        enter(&mut b);
        assert_eq!(kept(&b), 0.5);
        assert!(b.browser.dialog.is_none());
        enter(&mut b);
        assert!(
            b.browser.dialog == Some(Dialog::Save),
            "le focus est revenu"
        );
        b.press(&ctx, Some(Key::Escape));
        assert!(b.browser.dialog.is_none());
    }
}
