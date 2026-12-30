//! Contrôles communs aux vues : curseur, menus et envoi des réglages à l'hôte.

// À retirer quand toutes les vues utiliseront ces contrôles.
#![allow(dead_code)]

use egui::epaint::Shadow;
use egui::{
    Align, Align2, Button, Color32, CornerRadius, FontFamily, FontId, IntoAtoms, Label, Layout,
    Margin, Painter, Pos2, Rect, Response, RichText, Role, Sense, Shape, Slider, SliderClamping,
    Stroke, StrokeKind, TextStyle, Ui, UiBuilder, WidgetInfo, vec2,
};
use nice_plug::prelude::*;

use crate::theme;

/// Change un réglage en un seul geste pour l'hôte.
pub fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

const RADIUS: f32 = 4.0;
/// Marge d'un panneau, contour compris.
const MARGIN: Margin = Margin::symmetric(12, 10);
/// Hauteur d'une case de réglage : étiquette, contrôle ou bouton rotatif, valeur.
pub const CELL: f32 = 90.0;

/// Contour d'un panneau.
#[derive(Clone, Copy)]
pub enum Edge {
    /// Couleur du drapeau, pour les réglages.
    Accent,
    /// Gris, pour le cadre commun et les panneaux secondaires.
    Plain,
}

impl Edge {
    fn stroke(self) -> Stroke {
        let theme = theme::current();
        let color = match self {
            Self::Accent => theme.bd,
            Self::Plain => theme.edge,
        };
        Stroke::new(2.0, color)
    }
}

/// Panneau d'une vue, à une place donnée. Le curseur de `ui` ne bouge pas.
pub fn panel_at<R>(ui: &mut Ui, rect: Rect, edge: Edge, add: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = theme::current().pan;
    ui.painter()
        .rect(rect, RADIUS, fill, edge.stroke(), StrokeKind::Inside);
    let builder = UiBuilder::new().max_rect(rect - MARGIN);
    add(&mut ui.new_child(builder))
}

/// Écran noir, à une place donnée. Rend de quoi y dessiner sans déborder.
pub fn screen(ui: &Ui, rect: Rect) -> Painter {
    ui.painter().rect_filled(rect, RADIUS, theme::current().dsp);
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()))
}

/// Titre italique d'un écran ou d'un panneau : 32 pour une source, 21 à 26 ailleurs.
pub fn heading(ui: &mut Ui, text: &str, size: f32) -> Response {
    let text = title(text, ui).size(size);
    ui.add(Label::new(text).extend())
}

/// Case de réglage haute de `CELL` : étiquette centrée, contrôle dessous. Un bouton rotatif a déjà les siennes.
pub fn cell<R>(ui: &mut Ui, width: f32, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (_, rect) = ui.allocate_space(vec2(width, CELL));
    let font = FontId::proportional(LABEL);
    let color = theme::current().mut_;
    let painter = ui.painter();
    painter.text(rect.center_top(), Align2::CENTER_TOP, label, font, color);
    let builder = UiBuilder::new()
        .max_rect(rect.with_min_y(rect.top() + 28.0))
        .layout(Layout::top_down(Align::Center));
    // Un enfant indépendant : la case suivante d'une rangée ne dépend pas de la largeur du contrôle.
    add(&mut ui.new_child(builder))
}

/// Ligne au néon, faite de quatre traits superposés, sans flou. `strength` va de 0 (éteint) à 1.
pub fn neon(painter: &Painter, points: Vec<Pos2>, width: f32, strength: f32) {
    let lit = theme::current().lit;
    let g = strength.clamp(0.0, 1.0);
    let hot = lit.lerp_to_gamma(Color32::WHITE, 0.55);
    for (scale, color, opacity) in [
        (3.4, lit, 0.24 * g),
        (2.0, lit, 0.06 + 0.36 * g),
        (1.0, lit, 0.5 + 0.5 * g),
        (0.36, hot, g),
    ] {
        let stroke = Stroke::new(width * scale, color.gamma_multiply(opacity));
        painter.add(Shape::line(points.clone(), stroke));
    }
}

/// Bouton marche/arrêt : contour et symbole au néon en marche, gris à l'arrêt. `name` est celui de la source ou de
/// l'effet. L'étiquette « Marche » ou « Arrêt » se met au-dessus, avec `cell`.
pub fn power(ui: &mut Ui, on: bool, name: &str) -> Response {
    let theme = theme::current();
    let (rect, response) = ui.allocate_exact_size(vec2(56.0, 32.0), Sense::click());
    let label = format!("{name}, en marche");
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, &label));
    let painter = ui.painter();
    if on {
        let halo = Shadow {
            offset: [0, 0],
            blur: 12,
            spread: 1,
            color: theme.lit.gamma_multiply(0.6),
        };
        painter.add(halo.as_shape(rect, 3.0));
        let border = Stroke::new(2.0, theme.lit);
        painter.rect(rect, 3.0, theme.dsp, border, StrokeKind::Inside);
        // Halo intérieur, de plus en plus faible vers le centre.
        for i in 0..4 {
            let inside = rect.shrink(2.0 + i as f32);
            let color = theme.lit.gamma_multiply(0.28 - 0.07 * i as f32);
            painter.rect_stroke(inside, 2.0, Stroke::new(1.0, color), StrokeKind::Inside);
        }
    } else {
        let fill = if response.hovered() {
            theme.cap
        } else {
            theme.ctl
        };
        let border = Stroke::new(1.0, theme.trk);
        painter.rect(rect, 3.0, fill, border, StrokeKind::Inside);
    }
    // Anneau ouvert en haut, traversé par une barre, dans un carré de 18.
    let corner = rect.center() - vec2(9.0, 9.0);
    let at = |x: f32, y: f32| corner + 1.125 * vec2(x, y);
    let ring = (0..=24).map(|i| {
        let (sin, cos) = (-51.3 + 282.6 * i as f32 / 24.0).to_radians().sin_cos();
        at(8.0 + 5.6 * cos, 8.0 + 5.6 * sin)
    });
    for line in [ring.collect::<Vec<_>>(), vec![at(8.0, 1.5), at(8.0, 7.0)]] {
        if on {
            neon(painter, line, 2.0, 1.0);
        } else {
            painter.add(Shape::line(line, Stroke::new(1.8, theme.mut_)));
        }
    }
    focus_ring(ui, &response);
    response
}

/// Choix collés les uns aux autres, de même largeur. `names` sont les noms lus à voix haute. Rend celui qui vient d'être
/// choisi.
pub fn segments(
    ui: &mut Ui,
    width: f32,
    texts: &[&str],
    names: &[&str],
    chosen: usize,
) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = -1.0;
        ui.spacing_mut().button_padding.x = 2.0;
        for (i, (&text, &name)) in texts.iter().zip(names).enumerate() {
            let last = texts.len() - 1;
            let corners = CornerRadius {
                nw: if i == 0 { 3 } else { 0 },
                sw: if i == 0 { 3 } else { 0 },
                ne: if i == last { 3 } else { 0 },
                se: if i == last { 3 } else { 0 },
            };
            let button = Button::selectable(i == chosen, text).corner_radius(corners);
            let button = outlined(i == chosen, button);
            let response = lit(ui, i == chosen, |ui| ui.add_sized([width, 32.0], button));
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, i == chosen, name));
            focus_ring(ui, &response);
            if response.clicked() && i != chosen {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// Un bouton choisi garde ses couleurs dans une source estompée : son texte n'y serait plus lisible.
pub fn lit<R>(ui: &mut Ui, chosen: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let opacity = ui.opacity();
    if chosen {
        ui.set_opacity(1.0);
    }
    let result = add(ui);
    ui.set_opacity(opacity);
    result
}

/// Fond et contour d'un bouton à état.
pub fn outlined(selected: bool, button: Button) -> Button {
    let theme = theme::current();
    let (fill, border) = if selected {
        (theme.acc, theme.acc)
    } else {
        (theme.ctl, theme.trk)
    };
    button.fill(fill).stroke(Stroke::new(1.0, border))
}

/// Carte d'une source, à gauche des vues.
pub struct Card<'a> {
    pub name: &'a str,
    /// Source en marche.
    pub on: bool,
    /// Carte choisie, ou `None` pour une carte qui ne se choisit pas.
    pub selected: Option<bool>,
    /// Lu à voix haute après le nom, comme « niveau 80 % ».
    pub detail: &'a str,
}

impl Card<'_> {
    /// Texte et tracés posés sur la carte.
    pub fn ink(&self) -> Color32 {
        let theme = theme::current();
        match self.selected {
            Some(true) => theme.onk,
            _ if self.on => theme.ink,
            _ => theme.mut_,
        }
    }

    /// Place de la carte `i` dans la zone d'une vue.
    pub fn place(view: Rect, i: usize) -> Rect {
        const HEIGHT: f32 = 550.0 / 6.0;
        let min = view.min + vec2(0.0, i as f32 * (HEIGHT + 8.0));
        Rect::from_min_size(min, vec2(SOURCES_WIDTH, HEIGHT))
    }

    /// Dessine le fond, le voyant et le nom, puis `add` dans la place restante : le mini-écran, la barre de niveau, etc.
    pub fn show(&self, ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) -> Response {
        let theme = theme::current();
        let selected = self.selected == Some(true);
        let sense = self.selected.map_or(Sense::hover(), |_| Sense::click());
        let response = ui.interact(rect, ui.scope_id().with(self.name), sense);
        let (fill, border) = if selected {
            (theme.acc, theme.acc)
        } else {
            (theme.pan, theme.edge)
        };
        let border = Stroke::new(2.0, border);
        ui.painter()
            .rect(rect, RADIUS, fill, border, StrokeKind::Inside);
        let ink = self.ink();
        let lamp = rect.left_top() + vec2(18.0, 25.0);
        let light = match (self.on, selected) {
            (false, _) => Color32::TRANSPARENT,
            (true, true) => theme.onk,
            (true, false) => theme.lit,
        };
        ui.painter().circle(lamp, 5.0, light, Stroke::new(1.5, ink));
        let font = FontId::new(21.0, FontFamily::Name(TITLES.into()));
        let at = lamp + vec2(12.0, 0.0);
        ui.painter()
            .text(at, Align2::LEFT_CENTER, self.name, font, ink);
        add(&mut ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 10.0)))));
        if self.selected.is_some() {
            let state = if self.on { "en marche" } else { "à l'arrêt" };
            let label = format!("{}, {state}, {}", self.name, self.detail);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &label));
            focus_ring(ui, &response);
        }
        response
    }
}

/// Largeur de la colonne des sources, à gauche des vues Voix, Tables et Effets.
pub const SOURCES_WIDTH: f32 = 176.0;
/// Familles de police : titres italiques, puis texte appuyé.
pub const TITLES: &str = "titres";
pub const STRONG: &str = "gras";
/// Taille des étiquettes.
pub const LABEL: f32 = 13.0;

/// Texte dans la police des titres, à la taille `TextStyle::Heading`.
pub fn title(text: &str, ui: &Ui) -> RichText {
    RichText::new(text)
        .font(TextStyle::Heading.resolve(ui.style()))
        .strong()
}

/// Titre d'une partie de panneau.
pub fn subtitle(ui: &mut Ui, text: &str) -> Response {
    let font = FontId::new(15.0, FontFamily::Name(STRONG.into()));
    ui.label(RichText::new(text).font(font).strong())
}

/// Bouton à état : onglet, choix d'un groupe ou réglage Oui et Non. Haut de 32.
pub fn tab(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let button = Button::selectable(selected, text).min_size(vec2(0.0, 32.0));
    let response = ui.add(outlined(selected, button));
    focus_ring(ui, &response);
    response
}

/// Groupe collé à droite. Ses éléments s'ajoutent de gauche à droite, l'ordre que suit la touche Tab.
pub fn at_right(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> Rect {
    let id = ui.next_auto_id().with("à droite");
    // La largeur vient de l'image précédente ; à la première, l'image est recommencée.
    let known = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let space = ui.available_width() - known;
    let from = ui.cursor().left() + space.max(0.0);
    let rect = ui.available_rect_before_wrap().with_min_x(from);
    let builder = UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::left_to_right(Align::Center));
    let used = ui.scope_builder(builder, add).response.rect;
    if (used.width() - known).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, used.width()));
        ui.ctx().request_discard("largeur du groupe de droite");
    }
    used
}

/// Contour du focus, autour de l'élément : celui d'egui se confond avec le fond clair d'un élément choisi. Fait aussi
/// défiler la liste jusqu'à l'élément, ce qu'egui ne fait pas.
pub fn focus_ring(ui: &Ui, response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        ring(ui.painter(), response.rect.expand(2.0));
    }
}

/// Trait clair autour de `rect`, bordé de sombre : il reste visible contre un voisin choisi, parfois clair lui aussi.
pub fn ring(painter: &Painter, rect: Rect) {
    let theme = theme::current();
    let edge = Stroke::new(5.0, theme.bg);
    painter.rect_stroke(rect.expand(1.0), 6.0, edge, StrokeKind::Middle);
    let stroke = Stroke::new(2.0, theme.ink);
    painter.rect_stroke(rect, 6.0, stroke, StrokeKind::Outside);
}

/// Ligne d'un menu déroulant, vraie quand elle est choisie.
pub fn menu_item(ui: &mut Ui, selected: bool, text: &str) -> bool {
    menu_row(ui, selected, text).clicked()
}

/// La même ligne, avec sa réponse entière.
pub fn menu_row<'a>(ui: &mut Ui, selected: bool, text: impl IntoAtoms<'a>) -> Response {
    let response = ui.selectable_label(selected, text);
    focus_ring(ui, &response);
    response
}

/// Valeur affichée, à la française : virgule décimale et signe « − ».
pub fn text<P: Param>(param: &P, normalized: f32) -> String {
    let raw = param.normalized_value_to_string(normalized, true);
    let raw = match raw.strip_prefix('-') {
        Some(rest) => format!("−{}", rest.replace("inf", "∞")),
        None => raw,
    };
    let mut chars = raw.chars().peekable();
    let mut text = String::with_capacity(raw.len());
    while let Some(c) = chars.next() {
        let decimal = c == '.' && chars.peek().is_some_and(char::is_ascii_digit);
        text.push(if decimal { ',' } else { c });
    }
    text
}

/// Texte saisi pour un réglage, en valeur normalisée. Inchangé, il garde la valeur exacte et non son arrondi.
pub fn parse<P: Param>(param: &P, typed: &str) -> Option<f32> {
    let current = param.unmodulated_normalized_value();
    if typed == text(param, current) {
        return Some(current);
    }
    let mut typed = typed.trim().replace(',', ".").replace('−', "-");
    typed = typed.replace('∞', "inf");
    if typed.ends_with(['k', 'K']) {
        typed.push_str("Hz");
    }
    param.string_to_normalized_value(&typed)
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
        .custom_formatter(|v, _| text(param, v as f32))
        .custom_parser(|typed| parse(param, typed).map(f64::from));
    if let Some(step) = step {
        slider = slider.step_by(step);
    }
    let response = ui.add(slider);
    // `response` entoure le curseur et le champ, mais son identifiant est celui des deux qui a le focus.
    if let Some(focused) = ui.ctx().read_response(response.id) {
        focus_ring(ui, &focused);
    }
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
    use egui::{Event, Key, RawInput};

    use super::*;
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
    fn les_valeurs_s_affichent_et_se_saisissent_a_la_francaise() {
        let p = SynthParams::default();
        let cutoff = &p.filters[0].cutoff;
        let hz = |hz| text(cutoff, cutoff.preview_normalized(hz));
        assert_eq!(hz(420.0), "420 Hz");
        assert_eq!(crate::params::hertz()(0.5), "0.50 Hz", "vitesse du chorus");
        assert_eq!(hz(999.9), "1,00 kHz");
        assert_eq!(hz(12_340.0), "12,34 kHz");
        assert_eq!(text(&p.gain, p.gain.default_normalized_value()), "−14,0 dB");
        assert_eq!(text(&p.gain, 0.0), "−∞ dB");
        for (typed, hz) in [
            ("1,5k", 1500.0),
            ("1.5 kHz", 1500.0),
            ("1,50 kHz", 1500.0),
            ("440", 440.0),
            ("99999", 20_000.0),
        ] {
            let got = cutoff.preview_plain(parse(cutoff, typed).unwrap());
            assert!((got - hz).abs() < 1.0, "{typed} : {got}");
        }
        assert_eq!(parse(cutoff, "abc"), None);
        for shown in ["−∞ dB", "−6,0 dB", "−6.0", "-6"] {
            let got = p.gain.preview_plain(parse(&p.gain, shown).unwrap());
            let want = if shown.contains('∞') {
                0.0
            } else {
                util::db_to_gain(-6.0)
            };
            assert!((got - want).abs() < 1e-4, "{shown} : {got}");
        }
        let fine = &p.osc[0].fine;
        assert_eq!(
            parse(fine, "−12,5 ct"),
            Some(fine.preview_normalized(-12.5))
        );
    }

    #[test]
    fn un_groupe_a_droite_se_suit_de_gauche_a_droite_et_se_place_une_fois() {
        let ctx = egui::Context::default();
        for i in 0..3 {
            let (mut rects, mut passes) = (vec![], 0);
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                passes += 1;
                rects.clear();
                ui.set_max_width(400.0);
                ui.horizontal(|ui| {
                    ui.label("Titre");
                    at_right(ui, |ui| {
                        rects = ["Un", "Deux"].map(|t| tab(ui, false, t).rect).to_vec();
                    });
                    rects.push(ui.max_rect());
                });
            });
            output.textures_delta.clear();
            assert!(rects[0].right() < rects[1].left());
            assert!(
                (rects[1].right() - rects[2].right()).abs() < 1.0,
                "{rects:?}"
            );
            assert_eq!(passes, if i == 0 { 2 } else { 1 });
        }
    }

    #[test]
    fn la_police_a_tous_les_symboles_de_la_fenetre() {
        let ctx = egui::Context::default();
        ctx.run_ui(RawInput::default(), |ui| {
            let font = egui::FontId::proportional(14.0);
            for symbol in "‹›∞−×…·".chars() {
                let found = ui.ctx().fonts_mut(|f| f.has_glyph(&font, symbol));
                assert!(found, "{symbol}");
            }
        })
        .textures_delta
        .clear();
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
    fn un_choix_reste_lisible_dans_une_source_estompee() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.multiply_opacity(0.5);
            segments(ui, 40.0, &["A", "B"], &["A", "B"], 0);
            assert_eq!(ui.opacity(), 0.5);
        });
        output.textures_delta.clear();
        let fills: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Rect(r) => Some(r.fill),
                _ => None,
            })
            .collect();
        let theme = theme::current();
        assert!(fills.contains(&theme.acc) && !fills.contains(&theme.ctl));
    }
}
