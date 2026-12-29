//! Dessin de l'onde d'un oscillateur, et écran d'édition de sa wavetable.

use egui::{
    Button, CornerRadius, EventFilter, Key, Painter, Rect, Response, Role, Sense, Slider, Stroke,
    StrokeKind, TextEdit, Ui, WidgetInfo, pos2, vec2,
};

use crate::banks;
use crate::dsp::{TABLE_LEN, Wavetable};
use crate::wave_edit::{COLUMNS, WaveEdit};
use crate::wavetables::{self, SaveError, WavetableSlot};

const VIEW_HEIGHT: f32 = 56.0;
const CANVAS_HEIGHT: f32 = 400.0;
/// Pas des flèches haut et bas, sur une amplitude de -1 à 1.
const KEY_STEP: f32 = 0.05;

/// Onde de la table à cette position, avant les modulations et la déformation.
pub fn waveform(ui: &mut Ui, table: &Wavetable, position: f32) {
    let size = vec2(ui.available_width(), VIEW_HEIGHT);
    let (response, painter) = ui.allocate_painter(size, Sense::hover());
    describe(&response, Role::Image, "Forme de l'onde");
    background(ui, &painter, response.rect, false);
    let points = response.rect.width().max(1.0) as usize;
    let wave = (0..=points).map(|i| {
        let phase = i as f32 / points as f32;
        (phase, table.sample(position, 0, phase))
    });
    curve(ui, &painter, response.rect, wave);
}

pub fn describe(response: &Response, role: Role, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(role, true, label));
}

fn background(ui: &Ui, painter: &Painter, rect: Rect, focused: bool) {
    let visuals = ui.visuals();
    painter.rect_filled(rect, CornerRadius::ZERO, visuals.extreme_bg_color);
    let border = if focused {
        Stroke::new(3.0, visuals.strong_text_color())
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    painter.rect_stroke(rect, CornerRadius::ZERO, border, StrokeKind::Inside);
    let axis = visuals.widgets.noninteractive.bg_stroke;
    painter.hline(rect.x_range(), rect.center().y, axis);
}

/// `wave` donne des points `(phase, amplitude)`.
fn curve(ui: &Ui, painter: &Painter, rect: Rect, wave: impl Iterator<Item = (f32, f32)>) {
    // Une série de Fourier tronquée dépasse un peu 1 : la marge évite de couper ses crêtes.
    let scale = rect.height() / 2.0 * MARGIN;
    let points = wave
        .map(|(x, y)| {
            pos2(
                rect.left() + x * rect.width(),
                rect.center().y - y.clamp(-1.0 / MARGIN, 1.0 / MARGIN) * scale,
            )
        })
        .collect();
    let color = ui.visuals().strong_text_color();
    painter.line(points, Stroke::new(1.5, color));
}

const MARGIN: f32 = 0.84;

type Action = fn(&mut WaveEdit);

/// Écran d'édition. Il travaille sur une copie : rien n'est joué ni écrit avant « Enregistrer ».
pub struct WaveEditor {
    pub osc: usize,
    edit: WaveEdit,
    /// Colonne choisie au clavier.
    column: usize,
    /// Dernier point du tracé en cours à la souris.
    last: Option<(f32, f32)>,
    /// Une suite de flèches haut et bas dans la même colonne s'annule d'un coup.
    raising: bool,
    /// Le nom est déjà pris : le prochain enregistrement remplace le fichier.
    replace: bool,
    /// Fermeture demandée avec des changements non enregistrés.
    closing: bool,
    message: String,
}

impl WaveEditor {
    pub fn new(osc: usize, slot: &WavetableSlot) -> Self {
        let file = slot.name();
        let bank = file.as_deref().and_then(banks::find);
        let (name, own) = match (&file, bank) {
            (None, _) => ("Intégrée", false),
            (_, Some((table, _))) => (table.name, false),
            (Some(file), None) => {
                let file = file.rsplit('/').next().unwrap_or(file);
                (file.rsplit_once('.').map_or(file, |(stem, _)| stem), true)
            }
        };
        Self {
            osc,
            edit: WaveEdit::new(&slot.shown(), name, own),
            column: 0,
            last: None,
            raising: false,
            replace: false,
            closing: false,
            message: String::new(),
        }
    }

    /// Vrai quand l'écran doit se fermer.
    pub fn show(&mut self, ui: &mut Ui, slot: &WavetableSlot) -> bool {
        ui.heading(format!("Wavetable de l'oscillateur {}", self.osc + 1));
        self.frame_bar(ui);
        self.canvas(ui);
        ui.label("Dessine à la souris. Au clavier : gauche et droite choisissent une colonne, haut et bas la déplacent.");
        let close = self.file_bar(ui, slot);
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        close
    }

    fn changed(&mut self) {
        self.closing = false;
        self.message.clear();
    }

    fn frame_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let label = ui.label("Trame");
            let (count, at) = (self.edit.len(), self.edit.selected());
            let mut number = at + 1;
            let slider = Slider::new(&mut number, 1..=count).suffix(format!(" / {count}"));
            if ui.add(slider).labelled_by(label.id).changed() {
                self.edit.select(number - 1);
                self.raising = false;
            }
            let actions: [(&str, bool, Action); 7] = [
                ("Dupliquer", !self.edit.is_full(), WaveEdit::duplicate),
                ("Supprimer", count > 1, WaveEdit::remove),
                ("Reculer", at > 0, |e| e.swap_with(e.selected() - 1)),
                ("Avancer", at + 1 < count, |e| e.swap_with(e.selected() + 1)),
                ("Lisser", true, WaveEdit::smooth),
                ("Normaliser", true, WaveEdit::normalize),
                ("Annuler", self.edit.can_undo(), WaveEdit::undo),
            ];
            for (label, enabled, action) in actions {
                if ui.add_enabled(enabled, Button::new(label)).clicked() {
                    action(&mut self.edit);
                    self.raising = false;
                    self.changed();
                }
            }
        });
    }

    fn canvas(&mut self, ui: &mut Ui) -> Response {
        let size = vec2(ui.available_width(), CANVAS_HEIGHT);
        let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        describe(&response, Role::Canvas, "Dessin de la trame");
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
            self.changed();
        } else {
            self.last = None;
        }

        let focused = response.has_focus();
        if focused {
            self.keyboard(ui, &response);
        } else {
            self.raising = false;
        }

        background(ui, &painter, rect, focused);
        if focused {
            let width = rect.width() / COLUMNS as f32;
            let left = rect.left() + self.column as f32 * width;
            let column = Rect::from_x_y_ranges(left..=left + width, rect.y_range());
            painter.rect_filled(column, CornerRadius::ZERO, ui.visuals().selection.bg_fill);
        }
        let wave = self.edit.frame().iter().enumerate();
        let wave = wave.map(|(i, y)| (i as f32 / TABLE_LEN as f32, *y));
        curve(ui, &painter, rect, wave);
        response
    }

    fn keyboard(&mut self, ui: &Ui, response: &Response) {
        let arrows = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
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
            self.changed();
        }
    }

    fn file_bar(&mut self, ui: &mut Ui, slot: &WavetableSlot) -> bool {
        ui.horizontal(|ui| {
            let label = ui.label("Nom");
            let mut name = self.edit.name().to_owned();
            let field = TextEdit::singleline(&mut name).char_limit(60);
            let field = ui.add_enabled(self.edit.is_own(), field);
            if field.labelled_by(label.id).changed() {
                self.edit.rename(name);
                self.replace = false;
                self.message.clear();
            }
            let save = if self.replace {
                "Remplacer le fichier"
            } else {
                "Enregistrer"
            };
            let can_save = self.edit.is_own() && !self.edit.is_saved();
            if ui.add_enabled(can_save, Button::new(save)).clicked() {
                self.save(slot);
            }
            let close = if self.closing {
                "Fermer sans enregistrer"
            } else {
                "Fermer"
            };
            if !ui.button(close).clicked() {
                return false;
            }
            if !self.edit.is_saved() && !self.closing {
                self.closing = true;
                self.message = "Des changements ne sont pas enregistrés.".into();
                return false;
            }
            true
        })
        .inner
    }

    fn save(&mut self, slot: &WavetableSlot) {
        match wavetables::save(self.edit.name(), &self.edit.samples(), self.replace) {
            Ok(file) => {
                self.message = format!("Enregistré : {file}");
                slot.select(Some(file));
                self.edit.mark_saved();
                self.closing = false;
                self.replace = false;
            }
            Err(SaveError::Exists) => {
                self.replace = true;
                self.message = "Ce nom existe déjà : change-le, ou remplace le fichier.".into();
            }
            Err(SaveError::Failed(e)) => self.message = format!("Échec : {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, RawInput};

    use super::*;

    fn editor() -> WaveEditor {
        WaveEditor::new(0, &WavetableSlot::default())
    }

    fn frame(ctx: &egui::Context, editor: &mut WaveEditor, events: Vec<Event>) -> Rect {
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut rect = Rect::NOTHING;
        let mut output = ctx.run_ui(input, |ui| rect = editor.canvas(ui).rect);
        output.textures_delta.clear();
        rect
    }

    fn press(key: Key) -> Vec<Event> {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    }

    #[test]
    fn une_table_de_banque_s_edite_sous_son_nom() {
        let slot = WavetableSlot::default();
        slot.select(Some("akwf:flute".into()));
        slot.load();
        let e = WaveEditor::new(0, &slot);
        assert_eq!((e.edit.name(), e.edit.len()), ("Flûte", 17));
    }

    #[test]
    fn l_onde_se_modifie_au_clavier_et_s_annule_d_un_coup() {
        let (ctx, mut e) = (egui::Context::default(), editor());
        let before = *e.edit.frame();
        frame(&ctx, &mut e, vec![]);
        frame(&ctx, &mut e, press(Key::Tab));
        for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowUp, Key::ArrowUp] {
            frame(&ctx, &mut e, press(key));
        }
        assert_eq!(e.column, 2);
        assert!((e.edit.frame()[64] - before[64] - 0.1).abs() < 1e-5);
        assert_eq!(e.edit.frame()[..64], before[..64]);
        assert!(!e.edit.is_saved());
        e.edit.undo();
        assert_eq!(*e.edit.frame(), before);
        assert!(!e.edit.can_undo());
    }

    #[test]
    fn un_trace_a_la_souris_forme_un_seul_geste() {
        let (ctx, mut e) = (egui::Context::default(), editor());
        let rect = frame(&ctx, &mut e, vec![]);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let (a, b) = (rect.lerp_inside(vec2(0.25, 0.5)), rect.center());
        frame(&ctx, &mut e, vec![Event::PointerMoved(a)]);
        frame(&ctx, &mut e, vec![button(a, true)]);
        frame(&ctx, &mut e, vec![Event::PointerMoved(b)]);
        frame(&ctx, &mut e, vec![button(b, false)]);
        frame(&ctx, &mut e, vec![Event::PointerMoved(rect.left_top())]);
        assert!(e.edit.frame()[520..1016].iter().all(|s| s.abs() < 0.01));
        assert!(e.edit.frame()[256] > 0.5, "le reste est intact");
        e.edit.undo();
        assert!(!e.edit.can_undo());
    }
}
