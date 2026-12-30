//! Thèmes de la fenêtre : couleurs, thème courant et choix gardé d'une session à l'autre.
//!
//! Le thème est une préférence de l'utilisateur : il n'entre ni dans les presets ni dans l'état du projet. À appeler
//! depuis l'interface, jamais depuis `process`, car le premier appel lit un fichier.

// À retirer quand la fenêtre utilisera toutes ces couleurs.
#![allow(dead_code)]

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui::{Color32, Stroke, Visuals};

/// Couleurs d'un thème. Les couleurs de texte ont un contraste d'au moins 4,5:1 sur leurs fonds, contrôlé par un test.
#[derive(Debug)]
pub struct Theme {
    /// Nom enregistré dans les préférences : ne change plus.
    pub key: &'static str,
    pub name: &'static str,
    pub credit: &'static str,
    /// Fond de la fenêtre et des champs de saisie.
    pub bg: Color32,
    /// Fond des panneaux.
    pub pan: Color32,
    /// Capuchon des boutons rotatifs.
    pub cap: Color32,
    /// Piste vide des boutons rotatifs.
    pub trk: Color32,
    pub ink: Color32,
    /// Texte secondaire.
    pub mut_: Color32,
    /// Accents des oscillateurs 1, 2 et 3.
    pub a: Color32,
    pub b: Color32,
    pub c: Color32,
    pub modulation: Color32,
    /// Texte posé sur `modulation`.
    pub on_mod: Color32,
    /// Fond des boutons et des menus.
    pub ctl: Color32,
    /// Fond des afficheurs, puis leur grille, leur trait et les accents des trois oscillateurs.
    pub dsp: Color32,
    pub grid: Color32,
    pub line: Color32,
    pub da: Color32,
    pub db: Color32,
    pub dc: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// Couleurs de la marque, réservées au logo : voir CHARTE.md.
const BRAND_RED: Color32 = rgb(0xd90d1e);
const BRAND_BLACK: Color32 = rgb(0x111111);

/// Couleurs des six formes du logo : disque, cercle, drapeau noir, drapeau rouge, haut et bas du nom.
pub type Logo = [Color32; 6];

/// Les douze thèmes, dans l'ordre de la galerie. Le premier est celui par défaut.
pub static THEMES: [Theme; 12] = [
    Theme {
        key: "sombre",
        name: "RIP-ost sombre",
        credit: "Thème d’origine",
        bg: rgb(0x1f2326),
        pan: rgb(0x2d3236),
        cap: rgb(0x505558),
        trk: rgb(0x585c60),
        ink: rgb(0xf1f3f3),
        mut_: rgb(0xb2b5b7),
        a: rgb(0xff8064),
        b: rgb(0x72b6ff),
        c: rgb(0x6fd6a0),
        modulation: rgb(0xe9dc4f),
        on_mod: rgb(0x111111),
        ctl: rgb(0x414549),
        dsp: rgb(0x15181b),
        grid: rgb(0x414446),
        line: rgb(0xf1f3f3),
        da: rgb(0xff8064),
        db: rgb(0x72b6ff),
        dc: rgb(0x6fd6a0),
    },
    Theme {
        key: "clair",
        name: "RIP-ost clair",
        credit: "Thème d’origine",
        bg: rgb(0xc3c9cc),
        pan: rgb(0xe9ecec),
        cap: rgb(0xc3c6c6),
        trk: rgb(0xb0b3b4),
        ink: rgb(0x16191b),
        mut_: rgb(0x505354),
        a: rgb(0xb4301a),
        b: rgb(0x0a54ad),
        c: rgb(0x1f6b43),
        modulation: rgb(0x756500),
        on_mod: rgb(0xffffff),
        ctl: rgb(0xd2d5d5),
        dsp: rgb(0x15181b),
        grid: rgb(0x414446),
        line: rgb(0xf1f3f3),
        da: rgb(0xff8064),
        db: rgb(0x72b6ff),
        dc: rgb(0x6fd6a0),
    },
    Theme {
        key: "magma",
        name: "Magma",
        credit: "D’après Magma, NextDAW",
        bg: rgb(0x121415),
        pan: rgb(0x313132),
        cap: rgb(0x545353),
        trk: rgb(0x5c5a5a),
        ink: rgb(0xf6ece7),
        mut_: rgb(0xb8b2af),
        a: rgb(0xed7653),
        b: rgb(0xe6cdbb),
        c: rgb(0x9fcf8a),
        modulation: rgb(0x8fd3e0),
        on_mod: rgb(0x111111),
        ctl: rgb(0x454444),
        dsp: rgb(0x0b0c0d),
        grid: rgb(0x3a3939),
        line: rgb(0xf6ece7),
        da: rgb(0xed7653),
        db: rgb(0xe6cdbb),
        dc: rgb(0x9fcf8a),
    },
    Theme {
        key: "bordeaux",
        name: "Bordeaux",
        credit: "D’après Vintage, NextDAW",
        bg: rgb(0x1c0709),
        pan: rgb(0x3f2d30),
        cap: rgb(0x604f4f),
        trk: rgb(0x675756),
        ink: rgb(0xf4eadc),
        mut_: rgb(0xbdb1a9),
        a: rgb(0xe98f94),
        b: rgb(0xc2cacd),
        c: rgb(0x9fce9c),
        modulation: rgb(0xefd28c),
        on_mod: rgb(0x111111),
        ctl: rgb(0x514041),
        dsp: rgb(0x140405),
        grid: rgb(0x413230),
        line: rgb(0xf4eadc),
        da: rgb(0xe98f94),
        db: rgb(0xc2cacd),
        dc: rgb(0x9fce9c),
    },
    Theme {
        key: "retro",
        name: "Années 80",
        credit: "D’après The 80s, NextDAW",
        bg: rgb(0x222324),
        pan: rgb(0x353939),
        cap: rgb(0x575a5b),
        trk: rgb(0x5e6163),
        ink: rgb(0xf1f1f6),
        mut_: rgb(0xbbbcc0),
        a: rgb(0xe57bd9),
        b: rgb(0x32c0dc),
        c: rgb(0xf0a24a),
        modulation: rgb(0x6fe394),
        on_mod: rgb(0x111111),
        ctl: rgb(0x484b4c),
        dsp: rgb(0x141516),
        grid: rgb(0x404143),
        line: rgb(0xf1f1f6),
        da: rgb(0xe57bd9),
        db: rgb(0x32c0dc),
        dc: rgb(0xf0a24a),
    },
    Theme {
        key: "lilas",
        name: "Lilas",
        credit: "D’après Midnaut, NextDAW",
        bg: rgb(0x07070f),
        pan: rgb(0x2d2c35),
        cap: rgb(0x504f58),
        trk: rgb(0x575760),
        ink: rgb(0xeeeef7),
        mut_: rgb(0xb0b0b9),
        a: rgb(0xe29be8),
        b: rgb(0x8c8cda),
        c: rgb(0x7fd8c4),
        modulation: rgb(0xeedf86),
        on_mod: rgb(0x111111),
        ctl: rgb(0x403f48),
        dsp: rgb(0x07070f),
        grid: rgb(0x35353d),
        line: rgb(0xeeeef7),
        da: rgb(0xe29be8),
        db: rgb(0x8c8cda),
        dc: rgb(0x7fd8c4),
    },
    Theme {
        key: "cobalt",
        name: "Cobalt",
        credit: "D’après Cobalt Blue, vefffsfsfsffs",
        bg: rgb(0x0a1222),
        pan: rgb(0x1c2d42),
        cap: rgb(0x415063),
        trk: rgb(0x49586a),
        ink: rgb(0xe9f1f8),
        mut_: rgb(0xa7b2be),
        a: rgb(0x5299d1),
        b: rgb(0xa5dccb),
        c: rgb(0xe58fb4),
        modulation: rgb(0xf2cf66),
        on_mod: rgb(0x111111),
        ctl: rgb(0x304154),
        dsp: rgb(0x020616),
        grid: rgb(0x303543),
        line: rgb(0xe9f1f8),
        da: rgb(0x5299d1),
        db: rgb(0xa5dccb),
        dc: rgb(0xe58fb4),
    },
    Theme {
        key: "emeraude",
        name: "Émeraude",
        credit: "D’après Emerald, BigWheelThaGod",
        bg: rgb(0x011601),
        pan: rgb(0x10381a),
        cap: rgb(0x375a3f),
        trk: rgb(0x406248),
        ink: rgb(0xe8f6ea),
        mut_: rgb(0xa3b9a7),
        a: rgb(0x2cc496),
        b: rgb(0x7cc6ee),
        c: rgb(0xf0a070),
        modulation: rgb(0xebe56c),
        on_mod: rgb(0x111111),
        ctl: rgb(0x264b2f),
        dsp: rgb(0x010401),
        grid: rgb(0x2f3430),
        line: rgb(0xe8f6ea),
        da: rgb(0x2cc496),
        db: rgb(0x7cc6ee),
        dc: rgb(0xf0a070),
    },
    Theme {
        key: "nb",
        name: "Noir et blanc",
        credit: "D’après Black & White, NoCensored",
        bg: rgb(0x0c0c0c),
        pan: rgb(0x272727),
        cap: rgb(0x4a4c4a),
        trk: rgb(0x525452),
        ink: rgb(0xeaf3ea),
        mut_: rgb(0xacb2ac),
        a: rgb(0xffffff),
        b: rgb(0xa3aaaa),
        c: rgb(0x848f98),
        modulation: rgb(0xecbc70),
        on_mod: rgb(0x111111),
        ctl: rgb(0x3a3b3a),
        dsp: rgb(0x000000),
        grid: rgb(0x2f312f),
        line: rgb(0xeaf3ea),
        da: rgb(0xffffff),
        db: rgb(0xa3aaaa),
        dc: rgb(0x848f98),
    },
    Theme {
        key: "sepia",
        name: "Sépia",
        credit: "D’après Sepia, NextDAW",
        bg: rgb(0xa39582),
        pan: rgb(0xdecf9d),
        cap: rgb(0xbaad84),
        trk: rgb(0xa89c78),
        ink: rgb(0x151313),
        mut_: rgb(0x312e25),
        a: rgb(0x8a3216),
        b: rgb(0x1f5563),
        c: rgb(0x4d5a1c),
        modulation: rgb(0x5f4a00),
        on_mod: rgb(0xffffff),
        ctl: rgb(0xc8ba8e),
        dsp: rgb(0x29241f),
        grid: rgb(0x4d4638),
        line: rgb(0xdecf9d),
        da: rgb(0xb57e6c),
        db: rgb(0x70929b),
        dc: rgb(0x889067),
    },
    Theme {
        key: "papier",
        name: "Papier",
        credit: "D’après DeKa3r Light IV, DeKa3r",
        bg: rgb(0xd5d6d9),
        pan: rgb(0xfdfdfd),
        cap: rgb(0xd6d7d8),
        trk: rgb(0xc2c3c5),
        ink: rgb(0x23282f),
        mut_: rgb(0x595c60),
        a: rgb(0x5b509a),
        b: rgb(0x1f7488),
        c: rgb(0x3d7a3f),
        modulation: rgb(0x8a5a00),
        on_mod: rgb(0xffffff),
        ctl: rgb(0xe5e6e6),
        dsp: rgb(0xeceef1),
        grid: rgb(0xc8cbcf),
        line: rgb(0x363d46),
        da: rgb(0x5b509a),
        db: rgb(0x1f7488),
        dc: rgb(0x3c793e),
    },
    Theme {
        key: "gris",
        name: "Gris",
        credit: "D’après DeKa3r Gray I, DeKa3r",
        bg: rgb(0x808284),
        pan: rgb(0xb2b3b5),
        cap: rgb(0x969799),
        trk: rgb(0x87888c),
        ink: rgb(0x14151c),
        mut_: rgb(0x171819),
        a: rgb(0x663459),
        b: rgb(0x224678),
        c: rgb(0x284d2e),
        modulation: rgb(0x564300),
        on_mod: rgb(0xffffff),
        ctl: rgb(0xa1a2a4),
        dsp: rgb(0x2a2c39),
        grid: rgb(0x51535e),
        line: rgb(0xeeeef2),
        da: rgb(0xa88ba0),
        db: rgb(0x8196b2),
        dc: rgb(0x849a88),
    },
];

impl Theme {
    /// Logo posé sur `bg`. Il passe en une couleur là où le rouge de la marque ne se verrait pas assez.
    pub fn logo(&self) -> Logo {
        if contrast(BRAND_RED, self.bg) < 3.0 {
            let ink = self.ink;
            return [Color32::TRANSPARENT, ink, ink, ink, ink, ink];
        }
        let top = if luminance(self.bg) < 0.18 {
            Color32::WHITE
        } else {
            BRAND_BLACK
        };
        // Le drapeau noir ne passe jamais en blanc : sur un fond sombre, c'est le disque qui le montre.
        [
            Color32::WHITE,
            BRAND_BLACK,
            BRAND_BLACK,
            BRAND_RED,
            top,
            BRAND_RED,
        ]
    }

    /// Couleurs des widgets standard d'egui.
    pub fn visuals(&self) -> Visuals {
        let mut v = if luminance(self.pan) < 0.18 {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = self.pan;
        v.window_fill = self.pan;
        v.window_stroke = Stroke::new(1.0, self.trk);
        v.extreme_bg_color = self.bg;
        v.faint_bg_color = self.ctl;
        v.code_bg_color = self.ctl;
        v.weak_text_color = Some(self.mut_);
        v.hyperlink_color = self.b;
        v.warn_fg_color = self.modulation;
        v.error_fg_color = self.a;
        // Un élément choisi inverse le fond et le texte : la teinte seule ne suffit pas.
        v.selection.bg_fill = self.ink;
        v.selection.stroke = Stroke::new(2.0, self.bg);
        let w = &mut v.widgets;
        // `active` sert aussi au focus du clavier : son contour doit se voir.
        for (widget, fill, border) in [
            (&mut w.noninteractive, self.pan, Stroke::new(1.0, self.trk)),
            (&mut w.inactive, self.ctl, Stroke::NONE),
            (&mut w.hovered, self.ctl, Stroke::new(1.0, self.ink)),
            (&mut w.active, self.ctl, Stroke::new(2.0, self.ink)),
            (&mut w.open, self.ctl, Stroke::new(1.0, self.ink)),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = border;
            widget.fg_stroke.color = self.ink;
        }
        v
    }
}

/// Luminance relative, selon WCAG 2.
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
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Indice dans `THEMES`, commun à toutes les fenêtres RIP-ost du même hôte.
static CURRENT: LazyLock<AtomicUsize> =
    LazyLock::new(|| AtomicUsize::new(preference().map_or(0, |path| load(&path))));

pub fn current() -> &'static Theme {
    &THEMES[CURRENT.load(Ordering::Relaxed)]
}

/// Applique le thème d'indice `index` tout de suite, puis l'enregistre. En cas d'erreur, il reste appliqué jusqu'à la
/// fermeture de l'hôte.
pub fn select(index: usize) -> Result<(), String> {
    let theme = &THEMES[index];
    CURRENT.store(index, Ordering::Relaxed);
    let path = preference().ok_or("dossier personnel introuvable")?;
    store(&path, theme)
}

/// `$XDG_CONFIG_HOME/rip-ost/theme`, donc `~/.config/rip-ost/theme` par défaut. Il contient la clé du thème.
fn preference() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(config.join("rip-ost").join("theme"))
}

/// Indice du thème enregistré, ou 0 si le fichier est absent, illisible ou inconnu.
fn load(path: &Path) -> usize {
    // Avant l'ouverture : ouvrir un tube nommé bloquerait la fenêtre.
    if !path.is_file() {
        return 0;
    }
    let mut key = String::new();
    let read = File::open(path).and_then(|file| file.take(64).read_to_string(&mut key));
    if read.is_err() {
        return 0;
    }
    THEMES
        .iter()
        .position(|theme| theme.key == key.trim())
        .unwrap_or(0)
}

fn store(path: &Path, theme: &Theme) -> Result<(), String> {
    if path.exists() && !path.is_file() {
        return Err(format!("{} n'est pas un fichier", path.display()));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Pas d'écriture atomique : un fichier coupé redonne seulement le thème par défaut.
    fs::write(path, theme.key).map_err(|e| e.to_string())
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
                (t.ink, &[t.pan, t.bg, t.ctl, t.cap]),
                (t.mut_, &[t.pan, t.bg, t.ctl]),
                (t.a, &[t.pan]),
                (t.b, &[t.pan]),
                (t.c, &[t.pan]),
                (t.modulation, &[t.pan]),
                (t.on_mod, &[t.modulation]),
                (t.line, &[t.dsp]),
                (t.da, &[t.dsp]),
                (t.db, &[t.dsp]),
                (t.dc, &[t.dsp]),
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
    fn le_logo_se_voit_dans_chaque_theme() {
        for t in &THEMES {
            let [disc, _, black, red, top, bottom] = t.logo();
            let ground = if disc.a() == 0 { t.bg } else { disc };
            for (shape, ground) in [(black, ground), (red, ground), (top, t.bg), (bottom, t.bg)] {
                let ratio = contrast(shape, ground);
                assert!(
                    ratio >= 3.0,
                    "{} : {shape:?} sur {ground:?}, {ratio:.2}",
                    t.key
                );
            }
            assert_ne!(black, Color32::WHITE, "{} : drapeau blanc", t.key);
        }
    }

    #[test]
    fn chaque_theme_a_sa_cle_et_son_nom() {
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
        let path = dir.join("rip-ost/theme");
        assert_eq!(load(&path), 0, "fichier absent");
        for (i, theme) in THEMES.iter().enumerate() {
            store(&path, theme).unwrap();
            assert_eq!(load(&path), i);
        }
        let long = [b'a'; 10_000];
        for (bytes, expected) in [
            (&b""[..], 0),
            (b"inconnu", 0),
            (b"../../magma", 0),
            (&[0xff; 8], 0),
            (&long, 0),
            (b" magma\r\n", 2),
        ] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(load(&path), expected, "{bytes:?}");
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(load(&path), 0, "un dossier à la place du fichier");
        assert!(store(&path, &THEMES[1]).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
