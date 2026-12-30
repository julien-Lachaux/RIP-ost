//! Thèmes de la fenêtre : un par drapeau, thème courant et choix gardés d'une session à l'autre.
//!
//! Le thème est une préférence de l'utilisateur : il n'entre ni dans les presets ni dans l'état du projet. À appeler
//! depuis l'interface, jamais depuis `process`, car le premier appel lit un fichier.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use egui::{Color32, CornerRadius, Painter, Rect, Stroke, Visuals, vec2};

use crate::wavetables;

mod flags;
pub use flags::THEMES;

/// Couleurs d'un thème. Le fond, les panneaux et les textes sont communs à tous ; le drapeau donne le reste. Les textes
/// ont un contraste d'au moins 4,5:1 sur leurs fonds, contrôlé par un test.
#[derive(Debug)]
pub struct Theme {
    /// Nom enregistré dans les préférences : ne change plus.
    pub key: &'static str,
    pub name: &'static str,
    pub group: Group,
    /// Fond de la fenêtre et des champs de saisie.
    pub bg: Color32,
    /// Fond des panneaux, puis leur contour quand il est neutre.
    pub pan: Color32,
    pub edge: Color32,
    /// Capuchon des boutons rotatifs.
    pub cap: Color32,
    /// Rail des boutons rotatifs et contour des boutons.
    pub trk: Color32,
    pub ink: Color32,
    /// Texte secondaire.
    pub mut_: Color32,
    /// Fond des boutons et des menus.
    pub ctl: Color32,
    /// Fond des écrans, puis leur grille et leur trait.
    pub dsp: Color32,
    pub grid: Color32,
    pub line: Color32,
    /// Fond de ce qui est choisi ou en marche, puis texte et creux posés dessus.
    pub acc: Color32,
    pub onk: Color32,
    pub dim: Color32,
    /// Néon et voyants.
    pub lit: Color32,
    /// Contour des panneaux de réglage.
    pub bd: Color32,
    /// Bandes du drapeau, visibles sur `dsp`.
    stripes: &'static [u32],
    shapes: &'static [Shape],
}

/// Groupes de la vue Réglages, dans l'ordre de `THEMES`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Group {
    Struggles,
    Orientations,
    Genders,
}

impl Group {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Struggles, "Luttes et fiertés"),
        (Self::Orientations, "Orientations"),
        (Self::Genders, "Genres"),
    ];
}

/// Partie d'un drapeau, dans un cadre de 96 × 60, puis sa couleur.
#[derive(Debug)]
enum Shape {
    /// Bande sur toute la largeur, d'une hauteur à l'autre.
    Band(f32, f32, u32),
    /// Polygone convexe.
    Cut(&'static [(f32, f32)], u32),
    /// Anneau : centre, rayon au milieu du trait, épaisseur.
    Ring(f32, f32, f32, f32, u32),
}

/// Couleurs d'un drapeau, voir `Theme`.
struct Colors {
    acc: u32,
    onk: u32,
    dim: u32,
    lit: u32,
    bd: u32,
}

const fn theme(
    key: &'static str,
    name: &'static str,
    group: Group,
    colors: Colors,
    stripes: &'static [u32],
    shapes: &'static [Shape],
) -> Theme {
    Theme {
        key,
        name,
        group,
        bg: rgb(0x000000),
        pan: rgb(0x1a1a1a),
        edge: rgb(0x2b2b2b),
        cap: rgb(0x444444),
        trk: rgb(0x6a6a6a),
        ink: rgb(0xffffff),
        mut_: rgb(0xc0c0c0),
        ctl: rgb(0x262626),
        dsp: rgb(0x0a0a0a),
        grid: rgb(0x2e2e2e),
        line: rgb(0xffffff),
        acc: rgb(colors.acc),
        onk: rgb(colors.onk),
        dim: rgb(colors.dim),
        lit: rgb(colors.lit),
        bd: rgb(colors.bd),
        stripes,
        shapes,
    }
}

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// Bordeaux très foncé, derrière les drapeaux du choix de thème. Le même que sur le site.
pub const BEHIND_FLAGS: Color32 = Color32::from_rgb(0x4a, 0x09, 0x14);

/// Couleurs du logo, voir CHARTE.md. Une par forme de la police Logo : disque, cercle, drapeau noir, drapeau rouge, haut
/// et bas du nom, slogan, son point médian. Le drapeau rouge prend celles du thème, voir `Theme::flag_color`.
pub const LOGO: [Color32; 8] = {
    let (black, red) = (rgb(0x111111), rgb(0xd90d1e));
    let white = Color32::WHITE;
    [white, black, black, red, white, red, white, red]
};
/// Les quatre premières formes sont le signe, qui sert de drapeau à l'Antifa.
pub const SIGN: usize = 4;

impl Theme {
    /// Couleur de la tranche `i` parmi `n` : les bandes du drapeau, dans l'ordre.
    pub fn stripe(&self, i: usize, n: usize) -> Color32 {
        rgb(self.stripes[(i * self.stripes.len() / n.max(1)).min(self.stripes.len() - 1)])
    }

    /// Dessine le drapeau, ou rend `false` s'il n'a qu'une couleur, comme l'Antifa : c'est alors le signe du logo.
    pub fn flag(&self, painter: &Painter, rect: Rect) -> bool {
        if self.shapes.len() < 2 {
            return false;
        }
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        let at = |x: f32, y: f32| rect.min + rect.size() * vec2(x / 96.0, y / 60.0);
        for shape in self.shapes {
            match *shape {
                Shape::Band(from, to, color) => {
                    let band = Rect::from_min_max(at(0.0, from), at(96.0, to));
                    painter.rect_filled(band, 0.0, rgb(color));
                }
                Shape::Cut(points, color) => {
                    let points = points.iter().map(|&(x, y)| at(x, y)).collect();
                    let shape = egui::Shape::convex_polygon(points, rgb(color), Stroke::NONE);
                    painter.add(shape);
                }
                Shape::Ring(x, y, radius, width, color) => {
                    let scale = rect.height() / 60.0;
                    let stroke = Stroke::new(width * scale, rgb(color));
                    painter.circle_stroke(at(x, y), radius * scale, stroke);
                }
            }
        }
        true
    }

    /// Couleur du drapeau en un point du cadre de 96 × 60, ou `None` pour l'Antifa, dont le logo garde son drapeau rouge.
    pub fn flag_color(&self, x: f32, y: f32) -> Option<Color32> {
        let hit = |shape: &&Shape| match **shape {
            Shape::Band(from, to, _) => (from..to).contains(&y),
            Shape::Cut(points, _) => (0..points.len()).all(|i| {
                let ((ax, ay), (bx, by)) = (points[i], points[(i + 1) % points.len()]);
                (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.0
            }),
            Shape::Ring(cx, cy, radius, width, _) => {
                ((x - cx).hypot(y - cy) - radius).abs() <= width / 2.0
            }
        };
        self.shapes
            .iter()
            .rev()
            .find(hit)
            .map(|shape| match *shape {
                Shape::Band(_, _, color)
                | Shape::Cut(_, color)
                | Shape::Ring(_, _, _, _, color) => rgb(color),
            })
    }

    /// Couleurs des widgets standard d'egui.
    pub fn visuals(&self) -> Visuals {
        let mut v = Visuals::dark();
        v.panel_fill = self.pan;
        v.window_fill = self.pan;
        v.window_stroke = Stroke::new(2.0, self.bd);
        v.extreme_bg_color = self.bg;
        v.faint_bg_color = self.ctl;
        v.code_bg_color = self.ctl;
        v.weak_text_color = Some(self.mut_);
        v.hyperlink_color = self.lit;
        v.warn_fg_color = self.ink;
        v.error_fg_color = self.ink;
        v.selection.bg_fill = self.acc;
        v.selection.stroke = Stroke::new(2.0, self.onk);
        v.slider_trailing_fill = true;
        let w = &mut v.widgets;
        // `active` sert aussi au focus du clavier : son contour doit se voir.
        for (widget, fill, border) in [
            (&mut w.noninteractive, self.pan, Stroke::new(1.0, self.trk)),
            (&mut w.inactive, self.ctl, Stroke::new(1.0, self.trk)),
            (&mut w.hovered, self.cap, Stroke::new(1.0, self.trk)),
            (&mut w.active, self.ctl, Stroke::new(2.0, self.ink)),
            (&mut w.open, self.ctl, Stroke::new(1.0, self.ink)),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = border;
            widget.fg_stroke.color = self.ink;
            widget.corner_radius = CornerRadius::same(3);
            widget.expansion = 0.0;
        }
        v
    }
}

/// Luminance relative, selon WCAG 2.
#[cfg(test)]
fn luminance(color: Color32) -> f32 {
    let linear = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

/// Contraste de deux couleurs opaques, selon WCAG 2.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Indice dans `THEMES`, commun à toutes les fenêtres RIP-ost du même hôte.
static CURRENT: LazyLock<AtomicUsize> =
    LazyLock::new(|| AtomicUsize::new(preference("drapeau").map_or(0, |path| load(&path))));

/// Faux quand l'utilisateur a coupé l'animation des réglages modulés.
static ANIMATED: LazyLock<AtomicBool> = LazyLock::new(|| {
    let off = preference("animation").is_some_and(|path| read(&path).trim() == OFF);
    AtomicBool::new(!off)
});
const OFF: &str = "non";

pub fn animated() -> bool {
    ANIMATED.load(Ordering::Relaxed)
}

/// Coupe ou remet l'animation tout de suite, puis enregistre ce choix.
pub fn animate(on: bool) -> Result<(), String> {
    ANIMATED.store(on, Ordering::Relaxed);
    let path = preference("animation").ok_or("dossier personnel introuvable")?;
    store(&path, if on { "oui" } else { OFF })
}

#[cfg(test)]
thread_local! {
    /// Thème essayé par un test, sans toucher aux autres tests ni au fichier de préférence.
    pub static TRIED: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

pub fn current() -> &'static Theme {
    #[cfg(test)]
    if let Some(index) = TRIED.get() {
        return &THEMES[index];
    }
    &THEMES[CURRENT.load(Ordering::Relaxed)]
}

/// Applique le thème d'indice `index` tout de suite, puis l'enregistre. En cas d'erreur, il reste appliqué jusqu'à la
/// fermeture de l'hôte.
pub fn select(index: usize) -> Result<(), String> {
    let theme = &THEMES[index];
    CURRENT.store(index, Ordering::Relaxed);
    let path = preference("drapeau").ok_or("dossier personnel introuvable")?;
    store(&path, theme.key)
}

/// `~/.config/rip-ost/drapeau` ou `animation`, par défaut sous Linux. Le premier contient la clé du thème. Avant la 1.0,
/// il s'appelait `theme` : ses clés `gris` et `nb` désignaient d'autres thèmes.
fn preference(name: &str) -> Option<PathBuf> {
    Some(wavetables::home_dir("XDG_CONFIG_HOME", ".config")?.join(name))
}

/// Contenu d'un fichier de préférence, vide s'il est absent ou illisible.
fn read(path: &Path) -> String {
    let mut text = String::new();
    // Avant l'ouverture : ouvrir un tube nommé bloquerait la fenêtre.
    if path.is_file()
        && let Ok(file) = File::open(path)
        && file.take(64).read_to_string(&mut text).is_err()
    {
        text.clear();
    }
    text
}

/// Indice du thème enregistré. Une clé inconnue, comme celles des douze thèmes d'avant la 1.0, donne l'Antifa.
fn load(path: &Path) -> usize {
    let key = read(path);
    let known = THEMES.iter().position(|theme| theme.key == key.trim());
    known.unwrap_or(0)
}

fn store(path: &Path, text: &str) -> Result<(), String> {
    if path.exists() && !path.is_file() {
        return Err(format!("{} n'est pas un fichier", path.display()));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Pas d'écriture atomique : un fichier coupé redonne seulement le thème par défaut.
    fs::write(path, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_textes_de_chaque_theme_sont_lisibles() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        for t in &THEMES {
            let chosen = t.visuals().selection;
            assert_ne!(chosen.bg_fill, t.ctl, "{} : choisi comme les autres", t.key);
            for (text, grounds) in [
                (chosen.stroke.color, &[chosen.bg_fill][..]),
                (t.ink, &[t.pan, t.bg, t.ctl, t.cap, t.dsp]),
                (t.mut_, &[t.pan, t.bg, t.ctl, t.dsp]),
                (t.onk, &[t.acc]),
                (t.lit, &[t.pan]),
            ] {
                for &ground in grounds {
                    let ratio = contrast(text, ground);
                    assert!(
                        ratio >= 4.5,
                        "{} : {text:?} sur {ground:?}, {ratio:.2}",
                        t.key
                    );
                }
            }
        }
    }

    #[test]
    fn les_traits_utiles_se_voient_dans_chaque_theme() {
        for t in &THEMES {
            let stripes = (0..7).map(|i| (t.stripe(i, 7), t.dsp));
            // Un bouton choisi se distingue aussi de son panneau par son texte en gras : 2:1 suffit à son fond.
            for (shape, ground) in stripes.chain([(t.bd, t.pan), (t.trk, t.pan)]) {
                let ratio = contrast(shape, ground);
                assert!(ratio >= 3.0, "{} : {shape:?}, {ratio:.2}", t.key);
            }
        }
    }

    #[test]
    fn le_logo_se_voit_et_son_drapeau_noir_reste_noir() {
        let [disc, _, black, red, top, bottom, slogan, dot] = LOGO;
        let ground = THEMES[0].bg;
        for (shape, ground) in [
            (black, disc),
            (red, disc),
            (top, ground),
            (bottom, ground),
            (slogan, ground),
            (dot, ground),
        ] {
            assert!(contrast(shape, ground) >= 3.0, "{shape:?}");
        }
        assert_ne!(black, Color32::WHITE);
    }

    #[test]
    fn chaque_drapeau_couvre_tout_le_logo() {
        for t in &THEMES[1..] {
            for (x, y) in [(0.0, 0.0), (48.0, 30.0), (95.9, 59.9), (2.0, 57.0)] {
                assert!(t.flag_color(x, y).is_some(), "{} : {x}, {y}", t.key);
            }
        }
        assert_eq!(THEMES[0].flag_color(48.0, 30.0), None);
        let find = |key| THEMES.iter().find(|t| t.key == key).unwrap();
        let demi = find("demi");
        assert_eq!(demi.flag_color(5.0, 30.0), Some(Color32::BLACK));
        assert_eq!(demi.flag_color(90.0, 5.0), Some(Color32::WHITE));
        let anarchie = find("anarchie");
        for (x, y, color) in [
            (48.0, 38.0, 0xffffff),
            (22.0, 19.5, 0xff5fa2),
            (35.0, 19.0, 0),
        ] {
            assert_eq!(anarchie.flag_color(x, y), Some(rgb(color)), "{x}, {y}");
        }
    }

    #[test]
    fn chaque_theme_a_sa_cle_et_son_nom() {
        assert_eq!(THEMES[0].name, "Antifa");
        for (i, t) in THEMES.iter().enumerate() {
            assert!(
                THEMES[..i]
                    .iter()
                    .all(|u| u.key != t.key && u.name != t.name)
            );
        }
    }

    #[test]
    fn le_choix_est_relu_et_un_fichier_abime_donne_le_theme_par_defaut() {
        let dir = std::env::temp_dir().join(format!("rip-ost-theme-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("rip-ost/drapeau");
        assert_eq!(load(&path), 0, "fichier absent");
        for (i, theme) in THEMES.iter().enumerate() {
            store(&path, theme.key).unwrap();
            assert_eq!(load(&path), i);
        }
        let long = [b'a'; 10_000];
        for (bytes, expected) in [
            (&b""[..], 0),
            (b"inconnu", 0),
            (b"../../magma", 0),
            (&[0xff; 8], 0),
            (&long, 0),
            (b" arc\r\n", 5),
            // Un des douze thèmes d'avant la 1.0.
            (b"magma", 0),
        ] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(load(&path), expected, "{bytes:?}");
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(load(&path), 0, "un dossier à la place du fichier");
        assert!(store(&path, "arc").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
