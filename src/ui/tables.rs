//! Vue Tables : banques à gauche, éditeur à droite.

use std::collections::HashMap;
use std::time::Duration;

use egui::{
    Align, Button, Color32, CornerRadius, EventFilter, FontId, Key, Layout, Painter, Rect,
    RichText, Role, ScrollArea, Sense, Slider, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};

use super::Cx;
use super::controls::{at_right, focus_ring, panel_at, tab};
use crate::banks::{self, BANKS};
use crate::dsp::{TABLE_LEN, Wavetable};
use crate::file_dialog::FileDialog;
use crate::theme;
use crate::wave_edit::{COLUMNS, HARMONICS, WaveEdit};
use crate::wavetables::{self, SaveError, Thumbnail, WavetableSlot};

/// Hauteur d'une vue dans la fenêtre de 1280 × 820.
const HEIGHT: f32 = 598.0;
const BANKS_WIDTH: f32 = 360.0;
const GAP: f32 = 12.0;
const ROW: f32 = 32.0;
const HARMONICS_HEIGHT: f32 = 128.0;
/// Deux lignes.
const WARNING_HEIGHT: f32 = 34.0;
const COUNT_HEIGHT: f32 = 18.0;
const FRAMES_HEIGHT: f32 = 72.0;
/// Onglets : la table intégrée, les banques, puis les tables de l'utilisateur.
const BUILT_IN: usize = 0;
const MINE: usize = BANKS.len() + 1;
/// Pas des flèches haut et bas, sur une amplitude de -1 à 1.
const KEY_STEP: f32 = 0.05;
/// Hauteur utile de l'onde : une série de Fourier tronquée dépasse un peu 1.
const MARGIN: f32 = 0.84;
/// Attente après la dernière retouche avant de la jouer, en secondes. Préparer 256 trames est trop lent pour le faire à
/// chaque image.
const SETTLE: f64 = 0.15;
/// Miniatures de fichiers lues par image, pour que la liste défile sans à-coup.
const READS_PER_PASS: usize = 4;

#[derive(Default)]
pub struct State {
    /// Oscillateur réglé.
    osc: usize,
    /// Onglet choisi, `None` pour suivre la table de l'oscillateur.
    tab: Option<usize>,
    /// Table ouverte pour chaque oscillateur.
    editors: Vec<Option<Editor>>,
    /// Tables retouchées puis quittées sans être enregistrées.
    drafts: Vec<WaveEdit>,
    /// Fichiers de l'utilisateur, `None` pour relire son dossier.
    files: Option<Vec<String>>,
    /// Miniatures par nom, `None` pour un fichier illisible.
    thumbnails: HashMap<String, Option<Thumbnail>>,
    built_in: Option<Thumbnail>,
    /// Nombre de tables créées, pour les nommer.
    created: usize,
    dialog: FileDialog,
    /// Oscillateur réglé à l'ouverture du sélecteur de fichiers, qui recevra la table.
    importing: usize,
}

struct Editor {
    /// Table de l'oscillateur à l'ouverture. Un autre nom veut dire qu'une autre table a été chargée.
    source: Option<String>,
    edit: WaveEdit,
    /// Colonne choisie au clavier.
    column: usize,
    /// Dernier point du tracé en cours à la souris.
    last: Option<(f32, f32)>,
    /// Une suite de flèches haut et bas dans la même colonne s'annule d'un coup.
    raising: bool,
    /// Heure de la dernière retouche, tant qu'elle n'est pas jouée.
    changed: Option<f64>,
    /// Le nom est déjà pris : le prochain enregistrement remplace le fichier.
    replace: bool,
    message: String,
}

enum Choice {
    Table(Option<String>),
    Draft(usize),
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let slots: Vec<_> = cx.params.osc.iter().map(|osc| &osc.wavetable).collect();
    let answer = cx.state.tables.dialog.poll();
    let imported = matches!(answer, Some(Ok(Some(_))));
    if let Some(message) = answer.and_then(|a| cx.state.tables.receive(a, &slots)) {
        cx.state.message = message;
    }
    if view(ui, &slots, &mut cx.state.tables) || imported {
        cx.state.voix.refresh();
    }
    if cx.state.tables.dialog.is_open() {
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }
}

/// Vrai quand un fichier vient d'être enregistré.
fn view(ui: &mut Ui, slots: &[&WavetableSlot], state: &mut State) -> bool {
    state.open(slots);
    let area = ui.available_rect_before_wrap();
    let area = area.with_max_y(area.bottom().min(area.top() + HEIGHT));
    let split = area.left() + BANKS_WIDTH;
    let left = area.with_max_x(split);
    let right = area.with_min_x(split + GAP);
    panel(ui, left, |ui| state.banks(ui, slots));
    let slot = slots[state.osc];
    let mut saved = false;
    panel(ui, right, |ui| {
        if let Some(editor) = &mut state.editors[state.osc] {
            let own = editor.edit.is_own();
            saved = editor.show(ui, slot);
            if saved {
                // Le fichier enregistré peut être nouveau ou avoir changé de forme.
                state.files = None;
                state.thumbnails.clear();
            }
            if own != editor.edit.is_own() {
                state.tab = Some(MINE);
            }
        }
    });
    saved
}

fn panel(ui: &mut Ui, rect: Rect, content: impl FnOnce(&mut Ui)) {
    panel_at(ui, rect, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.spacing_mut().interact_size.y = ROW;
        content(ui);
    });
}

impl State {
    /// Ouvre l'éditeur sur la table d'un oscillateur, pour le crayon de la vue Voix.
    pub fn edit(&mut self, osc: usize) {
        self.osc = osc;
        self.tab = None;
    }

    /// Suit la table de l'oscillateur réglé, qui peut changer depuis une autre vue, un preset ou le projet.
    fn open(&mut self, slots: &[&WavetableSlot]) {
        self.editors.resize_with(slots.len(), || None);
        let name = slots[self.osc].name();
        let current = &self.editors[self.osc];
        if current.as_ref().is_none_or(|e| e.source != name) {
            self.put_aside();
            self.editors[self.osc] = Some(Editor::open(name));
        }
    }

    /// Ferme la table de l'oscillateur réglé. Si elle n'est pas enregistrée, elle reste dans « Les tiennes ».
    fn put_aside(&mut self) {
        if let Some(editor) = self.editors[self.osc].take()
            && !editor.edit.is_saved()
        {
            self.drafts.push(editor.edit);
        }
    }

    fn choose(&mut self, choice: Choice, slot: &WavetableSlot, now: f64) {
        match choice {
            Choice::Table(name) => {
                self.put_aside();
                slot.select(name);
            }
            Choice::Draft(i) => {
                let edit = self.drafts.remove(i);
                self.put_aside();
                self.editors[self.osc] = Some(Editor::new(slot.name(), edit, Some(now)));
            }
        }
    }

    /// Réponse du sélecteur de fichiers, et message à montrer. En cas d'échec, l'ancienne table reste.
    fn receive(
        &mut self,
        answer: Result<Option<String>, String>,
        slots: &[&WavetableSlot],
    ) -> Option<String> {
        let osc = self.importing;
        match answer {
            Ok(None) => None,
            Ok(Some(file)) => {
                let name = file.strip_suffix(".wav").unwrap_or(&file);
                let message = format!("{name} chargé dans Osc {}.", osc + 1);
                slots[osc].select(Some(file));
                self.files = None;
                self.edit(osc);
                Some(message)
            }
            Err(error) => Some(format!("Osc {} : {error}.", osc + 1)),
        }
    }

    /// Tables qui seraient perdues à la fermeture, tous oscillateurs compris.
    fn unsaved(&self) -> usize {
        let open = self.editors.iter().flatten();
        self.drafts.len() + open.filter(|e| !e.edit.is_saved()).count()
    }

    fn banks(&mut self, ui: &mut Ui, slots: &[&WavetableSlot]) {
        let theme = theme::current();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Banques").size(19.0).strong());
            at_right(ui, |ui| {
                ui.label(RichText::new("Table de").color(theme.mut_));
                for o in 0..slots.len() {
                    let name = format!("Osc {}", o + 1);
                    if tab(ui, o == self.osc, &name).clicked() {
                        self.edit(o);
                    }
                }
            });
        });
        // Le choix d'un autre oscillateur, juste au-dessus, prend effet tout de suite.
        self.open(slots);
        let slot = slots[self.osc];
        let editor = self.editors[self.osc].as_ref();
        let open = editor.filter(|e| e.edit.is_saved()).map(|e| &e.source);
        let shown = self.tab.unwrap_or_else(|| match editor {
            Some(e) if !e.edit.is_own() => e.source.as_deref().map_or(BUILT_IN, bank_of),
            _ => MINE,
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let names = BANKS.iter().map(|bank| bank.name);
            let names = ["RIP-ost"].into_iter().chain(names).chain(["Les tiennes"]);
            for (i, name) in names.enumerate() {
                if tab(ui, i == shown, name).clicked() {
                    self.tab = Some(i);
                    // Des fichiers ont pu être ajoutés au dossier depuis.
                    self.files = None;
                }
            }
        });
        let about = match shown {
            BUILT_IN => "Table intégrée au synthé.".into(),
            MINE => wavetables::user_dir::<Wavetable>().map_or_else(
                || "Dossier personnel introuvable.".into(),
                |dir| format!("Tes fichiers WAV : {}", dir.display()),
            ),
            bank => BANKS[bank - 1].about.to_owned(),
        };
        ui.label(RichText::new(about).size(13.0).color(theme.mut_));

        let mut rows: Vec<(Choice, String, bool)> = Vec::new();
        let mut current = None;
        match shown {
            BUILT_IN => rows.push((Choice::Table(None), "Intégrée".into(), open == Some(&None))),
            MINE => {
                current = editor.map(|e| &e.edit).filter(|edit| !edit.is_saved());
                for (i, draft) in self.drafts.iter().enumerate() {
                    rows.push((Choice::Draft(i), draft.name().into(), false));
                }
                let files = self.files.get_or_insert_with(wavetables::list::<Wavetable>);
                for file in files {
                    let selected = open.is_some_and(|name| name.as_ref() == Some(file));
                    let name = file.strip_suffix(".wav").unwrap_or(file).to_owned();
                    rows.push((Choice::Table(Some(file.clone())), name, selected));
                }
            }
            bank => {
                for table in BANKS[bank - 1].tables {
                    let id = Some(table.id.to_owned());
                    let selected = open == Some(&id);
                    rows.push((Choice::Table(id), table.name.into(), selected));
                }
            }
        }

        let mut chosen = None;
        let mut reads = 0;
        let unsaved = self.unsaved();
        let warning = if unsaved > 0 {
            WARNING_HEIGHT + 8.0
        } else {
            0.0
        };
        let height = ui.available_height() - ROW - 8.0 - warning;
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
            ui.set_min_height(height);
            ui.spacing_mut().item_spacing.y = 4.0;
            if let Some(edit) = current {
                table_row(ui, edit.name(), Some(&edit_thumbnail(edit)), true, true);
            }
            if rows.is_empty() && current.is_none() {
                ui.label(
                    RichText::new(
                        "Aucune table à toi pour l’instant. Crée une table, ou retouche celle d’une banque.",
                    )
                    .color(theme.mut_),
                );
            }
            // L'identifiant change avec l'onglet, pour que chaque banque garde sa place de défilement.
            ScrollArea::vertical()
                .id_salt(shown)
                .auto_shrink(false)
                .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, visible| {
                    for (choice, name, selected) in rows.drain(visible) {
                        let drawn;
                        let (thumbnail, draft) = match &choice {
                            Choice::Draft(i) => {
                                drawn = edit_thumbnail(&self.drafts[*i]);
                                (Some(&drawn), true)
                            }
                            Choice::Table(None) => {
                                (Some(&*self.built_in.get_or_insert_default()), false)
                            }
                            Choice::Table(Some(file)) => {
                                if !self.thumbnails.contains_key(file) && reads < READS_PER_PASS {
                                    reads += 1;
                                    self.thumbnails
                                        .insert(file.clone(), wavetables::open(file).ok());
                                    ui.ctx().request_repaint();
                                }
                                (self.thumbnails.get(file).and_then(Option::as_ref), false)
                            }
                        };
                        if table_row(ui, &name, thumbnail, selected, draft) {
                            chosen = Some(choice);
                        }
                    }
                });
        });
        let now = ui.input(|i| i.time);
        if let Some(choice) = chosen {
            self.tab = Some(shown);
            self.choose(choice, slot, now);
            self.open(slots);
        }
        if unsaved > 0 {
            let text = match unsaved {
                1 => "1 table non enregistrée. Elle sera perdue à la fermeture du projet.".into(),
                n => format!(
                    "{n} tables non enregistrées. Elles seront perdues à la fermeture du projet."
                ),
            };
            let text = RichText::new(text).size(13.0).color(theme.modulation);
            ui.add_sized(
                vec2(ui.available_width(), WARNING_HEIGHT),
                egui::Label::new(text).wrap(),
            );
        }
        let (mut fresh, mut import) = (false, false);
        ui.columns(2, |columns| {
            let size = vec2(columns[0].available_width(), ROW);
            fresh = columns[0]
                .add_sized(size, Button::new("Nouvelle table"))
                .clicked();
            let closed = !self.dialog.is_open();
            import = columns[1]
                .add_enabled_ui(closed, |ui| {
                    ui.add_sized(size, Button::new("Importer un WAV"))
                })
                .inner
                .clicked();
        });
        if import {
            self.importing = self.osc;
            self.dialog.open::<Wavetable>();
        }
        if fresh {
            self.created += 1;
            self.put_aside();
            let edit = WaveEdit::sine(&format!("Nouvelle table {}", self.created));
            self.editors[self.osc] = Some(Editor::new(slot.name(), edit, Some(now)));
            self.tab = Some(MINE);
        }
    }
}

/// Onglet où se trouve une table.
fn bank_of(name: &str) -> usize {
    BANKS
        .iter()
        .position(|bank| bank.tables.iter().any(|table| table.id == name))
        .map_or(MINE, |i| i + 1)
}

const ROW_HEIGHT: f32 = 40.0;

/// Ligne d'une liste de tables, vraie quand elle est cliquée.
fn table_row(
    ui: &mut Ui,
    name: &str,
    thumbnail: Option<&Thumbnail>,
    selected: bool,
    draft: bool,
) -> bool {
    let count = match thumbnail {
        _ if draft => "non enregistrée".into(),
        None => String::new(),
        Some(t) if t.frames == 1 => "1 trame".into(),
        Some(t) => format!("{} trames", t.frames),
    };
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, clicked, color) = tile(ui, size, selected, &format!("{name}, {count}"));
    let screen = Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(56.0, 28.0));
    let wave = thumbnail.map_or(&[][..], |t| &t.wave);
    mini(ui.painter(), screen, wave);
    let count = ui
        .painter()
        .layout_no_wrap(count, FontId::proportional(13.0), color);
    let at = pos2(
        rect.right() - 10.0 - count.size().x,
        rect.center().y - count.size().y / 2.0,
    );
    let left = screen.right() + 10.0;
    let mut job =
        egui::text::LayoutJob::simple_singleline(name.into(), FontId::proportional(14.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(at.x - 8.0 - left);
    let name = ui.painter().layout_job(job);
    ui.painter().galley(at, count, color);
    let at = pos2(left, rect.center().y - name.size().y / 2.0);
    ui.painter().galley(at, name, color);
    clicked
}

fn edit_thumbnail(edit: &WaveEdit) -> Thumbnail {
    Thumbnail::new(edit.frame(), TABLE_LEN)
}

/// Bouton vide à remplir : son rectangle, s'il est cliqué, et la couleur du texte à y poser.
fn tile(ui: &mut Ui, size: egui::Vec2, selected: bool, name: &str) -> (Rect, bool, Color32) {
    let response = ui.allocate_response(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));
    // egui ne fait pas défiler une liste jusqu'au focus du clavier.
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let visuals = ui.style().interact_selectable(&response, selected);
    let rect = response.rect;
    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        StrokeKind::Inside,
    );
    // À l'intérieur, car les lignes d'une liste se touchent presque, et dans la couleur du texte, qui tranche toujours.
    if response.has_focus() {
        let stroke = Stroke::new(2.0, visuals.text_color());
        ui.painter()
            .rect_stroke(rect.shrink(2.0), 4.0, stroke, StrokeKind::Inside);
    }
    (rect, response.clicked(), visuals.text_color())
}

fn mini(painter: &Painter, rect: Rect, wave: &[f32]) {
    let theme = theme::current();
    painter.rect_filled(rect, CornerRadius::same(4), theme.dsp);
    let last = wave.len().saturating_sub(1).max(1) as f32;
    let wave = wave.iter().enumerate().map(|(i, y)| (i as f32 / last, *y));
    curve(painter, rect, wave, 1.8);
}

/// `wave` donne des points `(phase, amplitude)`.
fn curve(painter: &Painter, rect: Rect, wave: impl Iterator<Item = (f32, f32)>, width: f32) {
    let scale = rect.height() / 2.0 * MARGIN;
    let limit = 1.0 / MARGIN;
    let points = wave
        .map(|(x, y)| {
            pos2(
                rect.left() + x * rect.width(),
                rect.center().y - y.clamp(-limit, limit) * scale,
            )
        })
        .collect();
    painter.line(points, Stroke::new(width, theme::current().line));
}

impl Editor {
    fn new(source: Option<String>, edit: WaveEdit, changed: Option<f64>) -> Self {
        Self {
            source,
            edit,
            column: 0,
            last: None,
            raising: false,
            changed,
            replace: false,
            message: String::new(),
        }
    }

    /// Lit la table elle-même : celle de l'oscillateur n'est chargée qu'au prochain passage du thread audio.
    fn open(source: Option<String>) -> Self {
        let Some(name) = &source else {
            return Self::new(
                None,
                WaveEdit::new(&Wavetable::new(), "Intégrée", false),
                None,
            );
        };
        let (title, own) = match banks::find(name) {
            Some((table, _)) => (table.name, false),
            None => {
                let file = name.rsplit('/').next().unwrap_or(name);
                (file.rsplit_once('.').map_or(file, |(stem, _)| stem), true)
            }
        };
        match wavetables::open(name) {
            Ok(table) => {
                let edit = WaveEdit::new(&table, title, own);
                Self::new(source, edit, None)
            }
            Err(e) => {
                let message = format!("Échec : {e}. La table intégrée la remplace.");
                let edit = WaveEdit::new(&Wavetable::new(), "Intégrée", false);
                Self {
                    message,
                    ..Self::new(source, edit, None)
                }
            }
        }
    }

    /// Vrai quand la table vient d'être enregistrée.
    fn show(&mut self, ui: &mut Ui, slot: &WavetableSlot) -> bool {
        let own = self.edit.is_own();
        let saved = self.file_bar(ui, slot);
        let below = ROW + HARMONICS_HEIGHT + COUNT_HEIGHT + FRAMES_HEIGHT + 4.0 * 8.0;
        self.canvas(ui, ui.available_height() - below);
        self.tools(ui);
        self.harmonics(ui);
        let count = format!("Trame {} sur {}", self.edit.selected() + 1, self.edit.len());
        ui.label(RichText::new(count).color(theme::current().mut_));
        self.frames(ui);
        if !own && self.edit.is_own() {
            self.message =
                "Copie créée dans « Les tiennes » : la banque d’origine ne change pas.".into();
        }
        self.play(ui, slot);
        saved
    }

    fn touched(&mut self, ui: &Ui) {
        let (now, pressed, down) =
            ui.input(|i| (i.time, i.pointer.any_pressed(), i.pointer.any_down()));
        self.changed = Some(now);
        // Le message reste affiché jusqu'à la fin du geste qui l'a provoqué.
        if pressed || !down {
            self.message.clear();
        }
        self.replace = false;
    }

    /// Fait entendre les retouches, une fois le geste fini.
    fn play(&mut self, ui: &Ui, slot: &WavetableSlot) {
        let Some(changed) = self.changed else {
            return;
        };
        let (now, down) = ui.input(|i| (i.time, i.pointer.any_down()));
        if !down && now - changed >= SETTLE {
            slot.preview(&self.edit.samples());
            self.changed = None;
        } else {
            let wait = std::time::Duration::from_secs_f64(SETTLE);
            ui.ctx().request_repaint_after(wait);
        }
    }

    fn file_bar(&mut self, ui: &mut Ui, slot: &WavetableSlot) -> bool {
        let mut saved = false;
        ui.horizontal(|ui| {
            let mut name = self.edit.name().to_owned();
            let field = TextEdit::singleline(&mut name)
                .char_limit(60)
                .font(FontId::proportional(17.0))
                .interactive(self.edit.is_own())
                .desired_width(234.0)
                .align(egui::Align2::LEFT_CENTER)
                .min_size(vec2(250.0, ROW));
            let field = ui.add(field);
            focus_ring(ui, &field);
            field.widget_info(|| {
                WidgetInfo::labeled(Role::TextInput, self.edit.is_own(), "Nom de la table")
            });
            if field.changed() {
                self.edit.rename(name);
                self.replace = false;
                self.message.clear();
            }
            let between = ui.cursor();
            let buttons = at_right(ui, |ui| {
                let undo = Button::new("Annuler");
                if ui.add_enabled(self.edit.can_undo(), undo).clicked() {
                    self.edit.undo();
                    self.touched(ui);
                }
                let label = if self.replace {
                    "Remplacer le fichier"
                } else {
                    "Enregistrer"
                };
                let ready = !self.edit.is_saved() && !self.edit.name().trim().is_empty();
                if ui.add_enabled(ready, Button::new(label)).clicked() {
                    saved = self.save(slot);
                }
            });
            let state = if !self.message.is_empty() {
                &self.message
            } else if !self.edit.is_own() {
                "Table de banque. Ta première retouche en crée une copie."
            } else if self.edit.is_saved() {
                "Enregistrée."
            } else {
                "Pas encore enregistrée."
            };
            let between = UiBuilder::new()
                .max_rect(
                    buttons
                        .with_min_x(between.left())
                        .with_max_x(buttons.left() - 8.0),
                )
                .layout(Layout::left_to_right(Align::Center));
            ui.scope_builder(between, |ui| {
                let state = RichText::new(state).color(theme::current().mut_);
                ui.add(egui::Label::new(state).truncate());
            });
        });
        saved
    }

    fn save(&mut self, slot: &WavetableSlot) -> bool {
        // Le fichier ouvert se réenregistre sans question, un autre jamais.
        let file = format!("{}.wav", self.edit.name().trim());
        let replace = self.replace || self.source.as_ref() == Some(&file);
        match wavetables::save(self.edit.name(), &self.edit.samples(), replace) {
            Ok(file) => {
                self.source = Some(file.clone());
                slot.select(Some(file));
                self.changed = None;
                self.replace = false;
                self.message.clear();
                self.edit.mark_saved();
                true
            }
            Err(SaveError::Exists) => {
                self.replace = true;
                self.message = "Ce nom existe déjà : change-le, ou remplace le fichier.".into();
                false
            }
            Err(SaveError::Failed(e)) => {
                self.message = format!("Échec : {e}");
                false
            }
        }
    }

    fn canvas(&mut self, ui: &mut Ui, height: f32) {
        let theme = theme::current();
        let size = vec2(ui.available_width(), height);
        let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Dessin de la trame"));
        let rect = response.rect;
        let pointer = response
            .is_pointer_button_down_on()
            .then(|| response.interact_pointer_pos())
            .flatten();
        if let Some(p) = pointer {
            let at = (
                (p.x - rect.left()) / rect.width(),
                (rect.center().y - p.y) / (rect.height() / 2.0 * MARGIN),
            );
            let from = self.last.unwrap_or_else(|| {
                response.request_focus();
                self.edit.begin();
                at
            });
            self.edit.draw(from, at);
            self.last = Some(at);
            self.raising = false;
            self.touched(ui);
        } else {
            self.last = None;
        }
        let focused = response.has_focus();
        if focused {
            self.keyboard(ui, response.id);
        } else {
            self.raising = false;
        }

        painter.rect_filled(rect, CornerRadius::same(6), theme.dsp);
        let grid = Stroke::new(1.0, theme.grid);
        for quarter in [0.25, 0.5, 0.75] {
            let x = rect.left() + quarter * rect.width();
            painter.vline(x, rect.y_range(), grid);
        }
        painter.hline(rect.x_range(), rect.center().y, grid);
        if focused {
            let width = rect.width() / COLUMNS as f32;
            let left = rect.left() + self.column as f32 * width;
            let column = Rect::from_x_y_ranges(left..=left + width, rect.y_range());
            painter.rect_filled(column, CornerRadius::ZERO, theme.grid);
            let border = Stroke::new(2.0, theme.line);
            painter.rect_stroke(rect, CornerRadius::same(6), border, StrokeKind::Inside);
        }
        let wave = self.edit.frame().iter().enumerate();
        let wave = wave.map(|(i, y)| (i as f32 / TABLE_LEN as f32, *y));
        curve(&painter, rect, wave, 2.5);
        response.on_hover_text(
            "Dessine à la souris. Au clavier : gauche et droite choisissent une colonne, haut et bas la déplacent.",
        );
    }

    fn keyboard(&mut self, ui: &Ui, id: egui::Id) {
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
        let presses = |key| ui.input(|i| i.num_presses(key));
        let column = (self.column + presses(Key::ArrowRight))
            .saturating_sub(presses(Key::ArrowLeft))
            .min(COLUMNS - 1);
        if column != self.column {
            self.column = column;
            self.raising = false;
        }
        let steps = presses(Key::ArrowUp) as f32 - presses(Key::ArrowDown) as f32;
        if steps != 0.0 {
            if !self.raising {
                self.edit.begin();
                self.raising = true;
            }
            self.edit.raise(self.column, steps * KEY_STEP);
            self.touched(ui);
        }
    }

    fn tools(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Cette trame").color(theme::current().mut_));
            let count = self.edit.len();
            let mut button = |ui: &mut Ui, name, enabled, action: fn(&mut WaveEdit)| {
                if ui.add_enabled(enabled, Button::new(name)).clicked() {
                    action(&mut self.edit);
                    self.touched(ui);
                }
            };
            button(ui, "Normaliser", true, WaveEdit::normalize);
            button(ui, "Lisser", true, WaveEdit::smooth);
            button(
                ui,
                "Dupliquer",
                count < crate::wav::MAX_FRAMES,
                WaveEdit::duplicate,
            );
            button(ui, "Supprimer", count > 1, WaveEdit::remove);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = "Fondre de la première à la dernière";
                button(ui, name, count > 2, WaveEdit::morph);
            });
        });
    }

    fn harmonics(&mut self, ui: &mut Ui) {
        let theme = theme::current();
        let area = Rect::from_min_size(
            ui.cursor().min,
            vec2(ui.available_width(), HARMONICS_HEIGHT),
        );
        let label = Rect::from_min_size(area.min, vec2(92.0, area.height()));
        let text = RichText::new("Harmoniques").color(theme.mut_);
        ui.put(label, egui::Label::new(text));
        let width = (area.width() - label.width()) / HARMONICS as f32;
        for h in 1..=HARMONICS {
            let left = label.right() + (h - 1) as f32 * width;
            let cell = Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height()));
            let (track, number) = cell.split_top_bottom_at_y(cell.bottom() - 18.0);
            let shown = (self.edit.harmonic(h).min(1.0) * 100.0).round() / 100.0;
            let mut amplitude = shown;
            let response = ui
                .scope_builder(UiBuilder::new().max_rect(track), |ui| {
                    ui.spacing_mut().slider_width = track.height() - 8.0;
                    ui.visuals_mut().selection.bg_fill = theme.a;
                    ui.vertical_centered(|ui| {
                        let slider = Slider::new(&mut amplitude, 0.0..=1.0)
                            .vertical()
                            .step_by(0.01)
                            .show_value(false)
                            .trailing_fill(true);
                        ui.add(slider)
                    })
                    .inner
                })
                .inner;
            ui.painter().text(
                pos2(response.rect.center().x, number.center().y),
                egui::Align2::CENTER_CENTER,
                h,
                FontId::proportional(13.0),
                theme.mut_,
            );
            let percent = f64::from(amplitude) * 100.0;
            response.widget_info(|| {
                let name = format!("Harmonique {h}, en pour cent");
                WidgetInfo::slider(true, percent, name)
            });
            // Le curseur arrondit la valeur dès l'affichage et se dit alors modifié : seul un vrai pas compte.
            if (amplitude - shown).abs() > 0.005 {
                self.edit.set_harmonic(h, amplitude);
                self.touched(ui);
            }
            focus_ring(ui, &response);
            response.on_hover_text(format!("Harmonique {h} : {percent:.0} %"));
        }
        ui.advance_cursor_after_rect(area);
    }

    fn frames(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (i, frame) in self.edit.frames().enumerate() {
                    let selected = i == self.edit.selected();
                    let name = format!("Trame {}", i + 1);
                    let (rect, clicked, color) = tile(ui, vec2(72.0, 58.0), selected, &name);
                    if clicked {
                        chosen = Some(i);
                    }
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let min = rect.min + vec2(4.0, 4.0);
                    let screen = Rect::from_min_size(min, vec2(64.0, 30.0));
                    mini(ui.painter(), screen, &Thumbnail::new(frame, TABLE_LEN).wave);
                    ui.painter().text(
                        pos2(rect.center().x, (screen.bottom() + rect.bottom()) / 2.0),
                        egui::Align2::CENTER_CENTER,
                        i + 1,
                        FontId::proportional(13.0),
                        color,
                    );
                }
            });
        });
        if let Some(i) = chosen {
            self.edit.select(i);
            self.raising = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, RawInput, Shape};

    use super::*;

    const SIZE: egui::Vec2 = vec2(1248.0, HEIGHT);

    struct Window {
        ctx: egui::Context,
        slots: [WavetableSlot; 3],
        state: State,
        time: f64,
        texts: Vec<(String, Rect)>,
    }

    impl Window {
        fn new() -> Self {
            let mut window = Self {
                ctx: egui::Context::default(),
                slots: Default::default(),
                state: State {
                    // Le vrai dossier de l'utilisateur n'entre pas dans les tests.
                    files: Some(Vec::new()),
                    ..Default::default()
                },
                time: 0.0,
                texts: Vec::new(),
            };
            window.pass(vec![]);
            window.pass(vec![]);
            window
        }

        fn pass(&mut self, events: Vec<Event>) {
            self.time += 0.02;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let slots = self.slots.each_ref();
            let state = &mut self.state;
            let mut output = self.ctx.run_ui(input, |ui| {
                view(ui, &slots, state);
            });
            output.textures_delta.clear();
            self.texts.clear();
            for shape in output.shapes {
                if let Shape::Text(text) = shape.shape
                    && !text.galley.text().is_empty()
                {
                    let rect = text.visual_bounding_rect();
                    if shape.clip_rect.intersects(rect) {
                        self.texts.push((text.galley.text().into(), rect));
                    }
                }
            }
        }

        fn shows(&self, text: &str) -> bool {
            self.texts.iter().any(|(t, _)| t == text)
        }

        fn button(&mut self, pos: egui::Pos2, pressed: bool) {
            self.pass(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        fn click(&mut self, text: &str) {
            let found = self.texts.iter().find(|(t, _)| t == text);
            let pos = found.unwrap_or_else(|| panic!("{text} absent")).1.center();
            self.button(pos, true);
            self.button(pos, false);
            self.pass(vec![]);
        }

        fn press(&mut self, key: Key) {
            self.pass(vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }

        fn wait(&mut self) {
            self.time += SETTLE;
            self.pass(vec![]);
        }

        fn editor(&mut self) -> &mut Editor {
            let osc = self.state.osc;
            self.state.editors[osc].as_mut().unwrap()
        }
    }

    #[test]
    fn un_clic_charge_la_table_dans_l_oscillateur_choisi() {
        let mut w = Window::new();
        w.click("Osc 2");
        w.click("Adventure Kid");
        w.click("Basse électrique");
        assert_eq!(w.slots[1].name().as_deref(), Some("akwf:ebass"));
        assert_eq!((w.slots[0].name(), w.slots[2].name()), (None, None));
        assert!(w.shows("Table de banque. Ta première retouche en crée une copie."));
        assert!(w.shows("Trame 1 sur 70"));
        w.click("Osc 1");
        assert!(w.shows("Trame 1 sur 4"));
    }

    #[test]
    fn retoucher_une_banque_cree_une_copie_qui_s_entend_et_se_retrouve() {
        let mut w = Window::new();
        w.click("Adventure Kid");
        w.click("Violon");
        w.click("Lisser");
        assert!(w.shows("Violon (copie)"));
        assert!(w.shows("Copie créée dans « Les tiennes » : la banque d’origine ne change pas."));
        w.wait();
        assert_eq!(w.slots[0].take_ready().unwrap().frames.len(), 14);
        assert_eq!(w.slots[0].name().as_deref(), Some("akwf:violin"));

        // Revenir à l'original garde la copie, même quand l'oscillateur porte déjà son nom.
        w.click("Adventure Kid");
        w.click("Violon");
        assert!(!w.editor().edit.is_own());
        assert!(w.slots[0].take_request());
        w.click("Les tiennes");
        w.state.files = Some(Vec::new());
        w.click("Violon (copie)");
        assert!(w.editor().edit.is_own() && w.state.drafts.is_empty());
        w.wait();
        assert!(w.slots[0].take_ready().is_some());
        w.click("Annuler");
        assert!(!w.editor().edit.can_undo());
    }

    #[test]
    fn une_table_chargee_ailleurs_remplace_celle_affichee() {
        let mut w = Window::new();
        w.click("Nouvelle table");
        assert!(w.shows("Trame 1 sur 1") && w.shows("Pas encore enregistrée."));
        w.slots[0].select(Some("waveedit:vocal".into()));
        w.pass(vec![]);
        w.pass(vec![]);
        assert!(w.shows("Trame 1 sur 64"));
        assert_eq!(w.state.drafts[0].name(), "Nouvelle table 1");
        w.slots[0].select(Some("../absent.wav".into()));
        w.pass(vec![]);
        w.pass(vec![]);
        assert!(w.editor().message.starts_with("Échec"));
    }

    #[test]
    fn un_fichier_importe_va_a_l_oscillateur_qui_l_a_demande() {
        let mut w = Window::new();
        w.click("Nouvelle table");
        w.state.importing = 1;
        let slots = w.slots.each_ref();
        assert_eq!(w.state.receive(Ok(None), &slots), None);
        let refused = w.state.receive(Err("fichier refusé".into()), &slots);
        assert_eq!(refused.as_deref(), Some("Osc 2 : fichier refusé."));
        assert_eq!((slots[1].name(), w.state.osc), (None, 0));
        let done = w.state.receive(Ok(Some("Chœur.wav".into())), &slots);
        assert_eq!(done.as_deref(), Some("Chœur chargé dans Osc 2."));
        assert_eq!(slots[1].name().as_deref(), Some("Chœur.wav"));
        assert_eq!((slots[0].name(), w.state.osc), (None, 1));
    }

    #[test]
    fn le_repere_non_enregistree_se_voit_dans_chaque_onglet_et_oscillateur() {
        let one = "1 table non enregistrée. Elle sera perdue à la fermeture du projet.";
        let mut w = Window::new();
        assert!(!w.shows(one));
        w.click("Nouvelle table");
        for place in ["WaveEdit", "Osc 2", "Adventure Kid"] {
            w.click(place);
            assert!(w.shows(one), "{place}");
        }
        w.click("Nouvelle table");
        assert!(
            w.shows("2 tables non enregistrées. Elles seront perdues à la fermeture du projet.")
        );
        w.editor().edit.mark_saved();
        w.pass(vec![]);
        assert!(w.shows(one));
    }

    #[test]
    fn l_onde_se_dessine_a_la_souris_et_au_clavier() {
        let mut w = Window::new();
        let before = *w.editor().edit.frame();
        // Entre la barre du nom et les outils, à droite.
        let canvas = egui::pos2(700.0, 180.0);
        w.button(canvas, true);
        w.pass(vec![Event::PointerMoved(canvas + vec2(100.0, 0.0))]);
        assert!(w.shows("Copie créée dans « Les tiennes » : la banque d’origine ne change pas."));
        w.button(canvas + vec2(100.0, 0.0), false);
        assert!(*w.editor().edit.frame() != before);
        w.editor().edit.undo();
        assert!(*w.editor().edit.frame() == before && !w.editor().edit.can_undo());

        for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowUp, Key::ArrowUp] {
            w.press(key);
        }
        assert!((w.editor().edit.frame()[64] - before[64] - 0.1).abs() < 1e-5);
        assert!(w.editor().edit.frame()[..64] == before[..64]);
        w.editor().edit.undo();
        assert!(!w.editor().edit.can_undo(), "un seul geste");
    }

    #[test]
    fn tout_tient_dans_la_vue() {
        let mut w = Window::new();
        w.slots[0].select(Some("akwf:eorgan".into()));
        for tab in 0..=MINE {
            w.state.tab = Some(tab);
            w.pass(vec![]);
            w.pass(vec![]);
            for (text, rect) in &w.texts {
                assert!(!text.contains("use of widget ID"), "{text}");
                // Les trames et les listes défilent.
                if text.parse::<usize>().is_err() && !text.ends_with(" trames") {
                    assert!(rect.right() <= SIZE.x, "{text} {rect}");
                }
            }
        }
        assert!(w.shows("Trame 1 sur 154"));
        let label = |t: &str| w.texts.iter().find(|(x, _)| x == t).unwrap().1;
        assert!(label("Nouvelle table").bottom() < SIZE.y);
        assert!(label("Trame 1 sur 154").bottom() < SIZE.y - FRAMES_HEIGHT);
    }
}
