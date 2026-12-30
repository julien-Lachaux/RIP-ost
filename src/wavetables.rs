//! Wavetables et samples : recherche dans les banques et le dossier de l'utilisateur, préparation pour le moteur, passage
//! au thread audio.

use std::f32::consts::TAU;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use crossbeam_utils::atomic::AtomicCell;
use nice_plug::params::persist::PersistentField;

use crate::dsp::{MIP_LEVELS, TABLE_LEN, Wavetable};
use crate::noise::Sample;
use crate::{banks, curves, wav};

const _: () = assert!(TABLE_LEN == wav::FRAME_LEN);

/// Bornes du parcours du dossier, pour que le menu reste rapide.
const MAX_LISTED: usize = 2000;
const MAX_DEPTH: usize = 4;

/// Contenu d'un fichier WAV de l'utilisateur. La valeur par défaut est jouée quand aucun fichier n'est choisi.
pub trait UserFile: Default + Send + Sync {
    /// Sous-dossier de `rip-ost`.
    const FOLDER: &str;
    const MAX_LEN: u64;
    const TOO_BIG: &str;

    fn read(bytes: &[u8]) -> Result<Self, &'static str>;

    /// Contenu livré avec le plugin sous cet identifiant.
    fn built_in(_id: &str) -> Option<Self> {
        None
    }

    /// Copie à montrer dans l'interface.
    fn preview(&self) -> Option<Self> {
        None
    }
}

impl UserFile for Wavetable {
    const FOLDER: &str = "wavetables";
    const MAX_LEN: u64 = wav::MAX_FILE_LEN;
    const TOO_BIG: &str = "fichier de plus de 8 Mio";

    fn read(bytes: &[u8]) -> Result<Self, &'static str> {
        Ok(analyse(&wav::parse(bytes)?, TABLE_LEN))
    }

    fn built_in(id: &str) -> Option<Self> {
        let (table, frame_len) = banks::find(id)?;
        Some(analyse(&table.samples(), frame_len))
    }

    fn preview(&self) -> Option<Self> {
        Some(richest(self))
    }
}

impl UserFile for Sample {
    const FOLDER: &str = "samples";
    const MAX_LEN: u64 = wav::MAX_SAMPLE_FILE_LEN;
    const TOO_BIG: &str = "fichier de plus de 20 Mo";

    fn read(bytes: &[u8]) -> Result<Self, &'static str> {
        let (frames, rate) = wav::parse_sample(bytes)?;
        Ok(Self { frames, rate })
    }

    /// Une valeur par barre à dessiner, pour la même durée.
    fn preview(&self) -> Option<Self> {
        let frames: Vec<_> = curves::bars(&self.frames).map(|b| [b; 2]).into();
        let rate = self.rate * frames.len() as f32 / self.frames.len().max(1) as f32;
        (!self.frames.is_empty()).then_some(Self { frames, rate })
    }
}

/// Aperçu d'une table dans une liste, sans la préparer pour le moteur.
#[derive(Debug, PartialEq)]
pub struct Thumbnail {
    /// Trame du milieu.
    pub wave: [f32; 64],
    pub frames: usize,
}

impl Thumbnail {
    pub fn new(samples: &[f32], frame_len: usize) -> Self {
        let frames = samples.len() / frame_len;
        let middle = &samples[frames / 2 * frame_len..][..frame_len];
        Self {
            wave: std::array::from_fn(|i| middle[i * frame_len / 64]),
            frames,
        }
    }
}

impl Default for Thumbnail {
    fn default() -> Self {
        let table = Wavetable::new();
        let frames: Vec<f32> = table
            .frames
            .iter()
            .flat_map(|levels| &levels[MIP_LEVELS - 1][..TABLE_LEN])
            .copied()
            .collect();
        Self::new(&frames, TABLE_LEN)
    }
}

impl UserFile for Thumbnail {
    const FOLDER: &str = Wavetable::FOLDER;
    const MAX_LEN: u64 = Wavetable::MAX_LEN;
    const TOO_BIG: &str = Wavetable::TOO_BIG;

    fn read(bytes: &[u8]) -> Result<Self, &'static str> {
        Ok(Self::new(&wav::parse(bytes)?, TABLE_LEN))
    }

    fn built_in(id: &str) -> Option<Self> {
        let (table, frame_len) = banks::find(id)?;
        Some(Self::new(&table.samples(), frame_len))
    }
}

/// Lit un contenu livré avec le plugin ou un fichier de l'utilisateur. Accès disque : jamais sur le thread audio.
pub fn open<T: UserFile>(name: &str) -> Result<T, String> {
    if let Some(content) = T::built_in(name) {
        return Ok(content);
    }
    let dir = user_dir::<T>().ok_or("dossier personnel introuvable")?;
    load_from(&dir, name)
}

pub type WavetableSlot = FileSlot<Wavetable>;
pub type SampleSlot = FileSlot<Sample>;

/// Fichier choisi pour une source. Son nom est enregistré dans le projet : l'identifiant d'une table
/// des banques, ou un chemin relatif au dossier de l'utilisateur.
#[derive(Default)]
pub struct FileSlot<T> {
    /// `None` pour la valeur par défaut.
    name: RwLock<Option<String>>,
    /// Raison du dernier échec, à montrer à l'utilisateur.
    error: RwLock<Option<String>>,
    /// Version de l'interface du dernier fichier préparé, `None` avant le premier chargement ou s'il n'y a rien à dessiner.
    shown: RwLock<Option<Arc<T>>>,
    requested: AtomicBool,
    ready: AtomicCell<Option<Box<T>>>,
}

impl FileSlot<Wavetable> {
    /// Table à dessiner : un seul niveau par trame, le plus riche. Peut attendre : jamais sur le thread audio.
    pub fn shown(&self) -> Arc<Wavetable> {
        let mut shown = self.shown.write().unwrap();
        shown
            .get_or_insert_with(|| Arc::new(richest(&Wavetable::new())))
            .clone()
    }

    /// Joue et montre une table en cours d'édition, sans changer le nom enregistré dans le projet.
    pub fn preview(&self, samples: &[f32]) {
        let table = analyse(samples, TABLE_LEN);
        // Un chargement demandé avant la retouche remplacerait la table éditée.
        self.requested.store(false, Ordering::Release);
        *self.shown.write().unwrap() = table.preview().map(Arc::new);
        self.ready.store(Some(Box::new(table)));
    }
}

impl FileSlot<Sample> {
    /// Barres du sample, `None` tant qu'aucun n'est chargé. Peut attendre : jamais sur le thread audio.
    pub fn bars(&self) -> Option<Arc<Sample>> {
        self.shown.read().unwrap().clone()
    }
}

impl<T: UserFile> FileSlot<T> {
    pub fn name(&self) -> Option<String> {
        self.name.read().unwrap().clone()
    }

    pub fn error(&self) -> Option<String> {
        self.error.read().unwrap().clone()
    }

    /// Le fichier est chargé au prochain passage du thread audio, qui en fait la demande.
    pub fn select(&self, name: Option<String>) {
        *self.name.write().unwrap() = name;
        self.requested.store(true, Ordering::Release);
    }

    /// Vrai une seule fois après chaque changement de nom. Sans attente : utilisable sur le thread audio.
    pub fn take_request(&self) -> bool {
        self.requested.swap(false, Ordering::AcqRel)
    }

    /// Contenu prêt à jouer, s'il y en a un nouveau. Sans attente : utilisable sur le thread audio.
    pub fn take_ready(&self) -> Option<Box<T>> {
        self.ready.take()
    }

    /// Lit et prépare le fichier demandé. Lent, avec accès disque : jamais sur le thread audio. En cas d'échec, la valeur
    /// par défaut est jouée et le nom est gardé, pour que le projet retrouve son fichier quand il revient.
    pub fn load(&self) {
        let result = self.name().map(|name| open::<T>(&name));
        let (content, error) = match result {
            None => (T::default(), None),
            Some(Ok(content)) => (content, None),
            Some(Err(e)) => (T::default(), Some(e)),
        };
        *self.error.write().unwrap() = error;
        *self.shown.write().unwrap() = content.preview().map(Arc::new);
        self.ready.store(Some(Box::new(content)));
    }
}

impl<T: UserFile> PersistentField<'_, Option<String>> for FileSlot<T> {
    fn set(&self, name: Option<String>) {
        self.select(name);
    }

    fn map<F: Fn(&Option<String>) -> R, R>(&self, f: F) -> R {
        f(&self.name.read().unwrap())
    }
}

/// Dossier `rip-ost` de l'utilisateur : dans `%APPDATA%` sous Windows, dans `~/Library/Application Support` sous macOS,
/// ailleurs dans `$xdg` ou, par défaut, dans `~/default`.
pub(crate) fn home_dir(xdg: &str, default: &str) -> Option<PathBuf> {
    let (variable, default) = if cfg!(windows) {
        (Some("APPDATA"), r"AppData\Roaming")
    } else if cfg!(target_os = "macos") {
        (None, "Library/Application Support")
    } else {
        (Some(xdg), default)
    };
    let base = variable
        .and_then(std::env::var_os)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(default)))?;
    Some(base.join("rip-ost"))
}

/// Par exemple `~/.local/share/rip-ost/wavetables` sous Linux.
pub fn user_dir<T: UserFile>() -> Option<PathBuf> {
    Some(home_dir("XDG_DATA_HOME", ".local/share")?.join(T::FOLDER))
}

/// Caractères refusés dans un nom de fichier. Sous Windows, `C:x` désignerait un autre disque.
pub(crate) const FORBIDDEN: &str = if cfg!(windows) { r#"/\<>:"|?*"# } else { r"/\" };

/// Fichiers WAV du dossier de l'utilisateur, créé au besoin, par chemin relatif trié.
pub fn list<T: UserFile>() -> Vec<String> {
    let Some(dir) = user_dir::<T>() else {
        return Vec::new();
    };
    let _ = std::fs::create_dir_all(&dir);
    list_in(&dir)
}

fn list_in(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![(String::new(), 1)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(dir.join(&folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                continue;
            };
            let is_wav = Path::new(&name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
            let path = format!("{folder}{name}");
            // Un lien symbolique n'est ni un dossier ni un fichier ici : il n'est pas suivi.
            if kind.is_dir() && depth < MAX_DEPTH {
                folders.push((path + "/", depth + 1));
            } else if kind.is_file() && is_wav {
                found.push(path);
            }
            if found.len() == MAX_LISTED {
                folders.clear();
                break;
            }
        }
    }
    found.sort_unstable();
    found
}

/// `name` vient du projet, donc d'une source non fiable : le fichier doit se trouver sous `dir`, liens suivis.
pub(crate) fn load_from<T: UserFile>(dir: &Path, name: &str) -> Result<T, String> {
    let name = Path::new(name);
    if !name.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("chemin hors du dossier de l'utilisateur".into());
    }
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let path = dir.join(name).canonicalize().map_err(|e| e.to_string())?;
    if !path.starts_with(&dir) {
        return Err("chemin hors du dossier de l'utilisateur".into());
    }
    Ok(T::read(&read_bounded::<T>(&path)?)?)
}

fn read_bounded<T: UserFile>(path: &Path) -> Result<Vec<u8>, String> {
    // Avant d'ouvrir : l'ouverture d'un tube nommé attendrait sans fin.
    if !path.is_file() {
        return Err("ce n'est pas un fichier".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(T::MAX_LEN + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > T::MAX_LEN {
        return Err(T::TOO_BIG.into());
    }
    Ok(bytes)
}

/// Copie un fichier choisi par l'utilisateur dans son dossier, après l'avoir vérifié, et rend le nom à sélectionner.
/// Un projet ne retient que des fichiers de ce dossier. Lent, avec accès disque : jamais sur le thread audio.
pub fn import<T: UserFile>(path: &Path) -> Result<String, String> {
    let dir = user_dir::<T>().ok_or("dossier personnel introuvable")?;
    import_in::<T>(&dir, path)
}

fn import_in<T: UserFile>(dir: &Path, path: &Path) -> Result<String, String> {
    let bytes = read_bounded::<T>(path)?;
    T::read(&bytes)?;
    let stem = path.file_stem().and_then(|s| s.to_str());
    let stem = stem.ok_or("nom de fichier illisible")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Un autre fichier du même nom n'est jamais remplacé.
    for n in 1..100 {
        let name = match n {
            1 => format!("{stem}.wav"),
            n => format!("{stem} ({n}).wav"),
        };
        let target = dir.join(&name);
        match File::create_new(&target) {
            Ok(mut file) => {
                return file.write_all(&bytes).map(|()| name).map_err(|e| {
                    let _ = std::fs::remove_file(&target);
                    e.to_string()
                });
            }
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.to_string()),
            Err(_) if read_bounded::<T>(&target).is_ok_and(|b| b == bytes) => return Ok(name),
            Err(_) => {}
        }
    }
    Err("trop de fichiers portent ce nom".into())
}

pub(crate) fn richest(table: &Wavetable) -> Wavetable {
    let frames = table.frames.iter();
    Wavetable {
        frames: frames
            .map(|levels| levels[levels.len() - 1..].to_vec())
            .collect(),
    }
}

#[derive(Debug, PartialEq)]
pub enum SaveError {
    /// Le nom est pris, et `replace` était faux.
    Exists,
    Failed(String),
}

/// Écrit des trames bout à bout dans le dossier de l'utilisateur, et rend le nom du fichier à choisir.
pub fn save(name: &str, samples: &[f32], replace: bool) -> Result<String, SaveError> {
    let dir = user_dir::<Wavetable>()
        .ok_or_else(|| SaveError::Failed("dossier personnel introuvable".into()))?;
    save_in(&dir, name, samples, replace)
}

fn save_in(dir: &Path, name: &str, samples: &[f32], replace: bool) -> Result<String, SaveError> {
    let name = name.trim();
    let name = name.strip_suffix(".wav").unwrap_or(name);
    let forbidden = |c: char| FORBIDDEN.contains(c) || c.is_control();
    // 255 octets au plus pour un nom de fichier sous Linux, extensions comprises.
    if name.is_empty() || name.starts_with('.') || name.len() > 240 || name.contains(forbidden) {
        return Err(SaveError::Failed(format!(
            "nom vide, trop long, commençant par un point ou contenant un de ces caractères : {FORBIDDEN}"
        )));
    }
    let file = format!("{name}.wav");
    let path = dir.join(&file);
    if !replace && path.symlink_metadata().is_ok() {
        return Err(SaveError::Exists);
    }
    // Écrit à côté puis renommé : un disque plein n'abîme pas le fichier déjà là.
    let partial = dir.join(format!(".{file}.tmp"));
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&partial, wav::encode(samples)))
        .and_then(|()| std::fs::rename(&partial, &path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&partial);
            SaveError::Failed(e.to_string())
        })?;
    Ok(file)
}

/// Décline chaque trame de `frame_len` échantillons, `TABLE_LEN` au plus, en versions limitées en bande. La composante
/// continue et l'harmonique de rang `frame_len / 2` sont retirées.
fn analyse(samples: &[f32], frame_len: usize) -> Wavetable {
    let twiddles = roots(TABLE_LEN);
    let frame_roots = roots(frame_len);
    let frames = samples
        .chunks_exact(frame_len)
        .map(|frame| {
            let spectrum = if frame_len == TABLE_LEN {
                let mut x: Vec<Complex> = frame.iter().map(|&s| (s, 0.0)).collect();
                fft(&mut x, &twiddles);
                x
            } else {
                dft(frame, &frame_roots)
            };
            (0..MIP_LEVELS)
                .map(|level| {
                    // Synthèse par la même transformée : la partie réelle est inchangée si on conjugue le spectre.
                    let mut x = vec![(0.0, 0.0); TABLE_LEN];
                    for h in 1..=(1 << level).min((frame_len - 1) / 2) {
                        x[h] = (spectrum[h].0, -spectrum[h].1);
                    }
                    fft(&mut x, &twiddles);
                    let mut wave = [0.0; TABLE_LEN + 1];
                    for (s, x) in wave.iter_mut().zip(&x) {
                        *s = x.0 * 2.0 / frame_len as f32;
                    }
                    wave[TABLE_LEN] = wave[0];
                    wave
                })
                .collect()
        })
        .collect();
    Wavetable { frames }
}

type Complex = (f32, f32);

/// Les `n` racines de l'unité `exp(-2iπk/n)`.
fn roots(n: usize) -> Vec<Complex> {
    (0..n)
        .map(|k| {
            let (sin, cos) = (-TAU * k as f32 / n as f32).sin_cos();
            (cos, sin)
        })
        .collect()
}

/// Première moitié du spectre d'une trame de longueur quelconque, par la définition : assez rapide pour les trames
/// courtes des banques.
fn dft(frame: &[f32], roots: &[Complex]) -> Vec<Complex> {
    let n = frame.len();
    (0..=n / 2)
        .map(|h| {
            frame.iter().enumerate().fold((0.0, 0.0), |sum, (i, s)| {
                let w = roots[h * i % n];
                (sum.0 + s * w.0, sum.1 + s * w.1)
            })
        })
        .collect()
}

/// Transformée de Fourier rapide (Cooley-Tukey, base 2) sur place, pour `TABLE_LEN` points.
fn fft(x: &mut [Complex], twiddles: &[Complex]) {
    let n = x.len();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - n.trailing_zeros());
        if i < j {
            x.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for block in x.chunks_exact_mut(2 * half) {
            let (low, high) = block.split_at_mut(half);
            let steps = twiddles.iter().step_by(n / (2 * half));
            for ((a, b), w) in low.iter_mut().zip(high).zip(steps) {
                let t = (b.0 * w.0 - b.1 * w.1, b.0 * w.1 + b.1 * w.0);
                *b = (a.0 - t.0, a.1 - t.1);
                *a = (a.0 + t.0, a.1 + t.1);
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Dossier temporaire propre à un test, effacé à la fin.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("rip-ost-{}-{name}", std::process::id()));
            fs::create_dir_all(dir.join("tables/pack")).unwrap();
            Self(dir)
        }

        fn tables(&self) -> PathBuf {
            self.0.join("tables")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn harmonic(h: usize) -> impl Iterator<Item = f32> {
        (0..TABLE_LEN).map(move |i| (TAU * (h * i % TABLE_LEN) as f32 / TABLE_LEN as f32).sin())
    }

    #[test]
    fn un_sample_importe_est_verifie_puis_copie_sans_rien_remplacer() {
        let dir = TempDir::new("import");
        let (from, to) = (dir.0.join("tables"), dir.0.join("samples"));
        let import = |name: &str| import_in::<Sample>(&to, &from.join(name));
        fs::write(from.join("vent.WAV"), wav::encode(&[0.5; TABLE_LEN])).unwrap();
        fs::write(from.join("pack/vent.wav"), wav::encode(&[0.1; TABLE_LEN])).unwrap();
        fs::write(from.join("faux.wav"), b"RIFF").unwrap();
        assert!(import("faux.wav").is_err() && import("absent.wav").is_err());
        assert!(import("pack").is_err());
        assert!(!to.exists(), "un fichier refusé ne crée rien");

        assert_eq!(import("vent.WAV").as_deref(), Ok("vent.wav"));
        assert_eq!(import("pack/vent.wav").as_deref(), Ok("vent (2).wav"));
        // Déjà importé : le même fichier est repris.
        assert_eq!(import("vent.WAV").as_deref(), Ok("vent.wav"));
        assert_eq!(list_in(&to), ["vent (2).wav", "vent.wav"]);

        let sample: Sample = load_from(&to, "vent.wav").unwrap();
        let seconds = |s: &Sample| s.frames.len() as f32 / s.rate;
        let preview = sample.preview().unwrap();
        assert_eq!(preview.frames, [[1.0; 2]; curves::BARS]);
        assert!((seconds(&preview) - seconds(&sample)).abs() < 1e-6);
        assert!(Sample::default().preview().is_none());
    }

    #[test]
    fn chaque_niveau_ne_garde_que_ses_harmoniques() {
        // Fondamentale, harmonique 3 et composante continue, puis une seconde trame.
        let mut samples: Vec<f32> = harmonic(1)
            .zip(harmonic(3))
            .map(|(a, b)| 0.5 * a + 0.25 * b + 0.2)
            .collect();
        samples.extend(harmonic(1000));
        let table = analyse(&samples, TABLE_LEN);
        assert_eq!(table.frames.len(), 2);
        let close = |wave: &[f32; TABLE_LEN + 1], expected: &dyn Fn(usize) -> f32| {
            wave.iter()
                .enumerate()
                .all(|(i, s)| (s - expected(i % TABLE_LEN)).abs() < 1e-4)
        };
        let one: Vec<f32> = harmonic(1).collect();
        let three: Vec<f32> = harmonic(3).collect();
        let high: Vec<f32> = harmonic(1000).collect();
        assert!(close(&table.frames[0][0], &|i| 0.5 * one[i]));
        assert!(close(&table.frames[0][1], &|i| 0.5 * one[i]));
        assert_eq!(table.frames[0].len(), MIP_LEVELS);
        for wave in &table.frames[0][2..] {
            let full = |i: usize| 0.5 * one[i] + 0.25 * three[i];
            assert!(close(wave, &full));
        }
        assert!(close(&table.frames[1][9], &|_| 0.0));
        assert!(close(&table.frames[1][10], &|i| high[i]));
    }

    #[test]
    fn une_trame_courte_garde_sa_forme() {
        for n in [256, 600] {
            let wave = |x: f32| 0.5 * (TAU * x).sin() + 0.25 * (TAU * 100.0 * x).cos();
            let samples: Vec<f32> = (0..n).map(|i| wave(i as f32 / n as f32)).collect();
            let table = analyse(&samples, n);
            assert_eq!(table.frames.len(), 1);
            for (i, s) in table.frames[0][MIP_LEVELS - 1].iter().enumerate() {
                assert!(
                    (s - wave(i as f32 / TABLE_LEN as f32)).abs() < 1e-3,
                    "{n} {i}"
                );
            }
        }
    }

    #[test]
    fn toutes_les_tables_des_banques_se_chargent() {
        let slot = WavetableSlot::default();
        for table in banks::BANKS.iter().flat_map(|b| b.tables) {
            slot.select(Some(table.id.into()));
            slot.load();
            assert_eq!(slot.error(), None, "{}", table.id);
            let loaded = slot.take_ready().unwrap();
            let samples = || loaded.frames.iter().flatten().flatten();
            assert!(samples().all(|s| s.is_finite()), "{}", table.id);
            assert!(samples().any(|s| s.abs() > 0.3), "{}", table.id);
        }
    }

    #[test]
    fn ne_sort_pas_du_dossier_de_l_utilisateur() {
        let tmp = TempDir::new("chemins");
        let bytes = wav::tests::float_wav(&harmonic(1).collect::<Vec<_>>());
        fs::write(tmp.tables().join("pack/ok.wav"), &bytes).unwrap();
        let outside = tmp.0.join("dehors.wav");
        fs::write(&outside, &bytes).unwrap();

        assert!(load_from::<Wavetable>(&tmp.tables(), "pack/ok.wav").is_ok());
        assert!(load_from::<Sample>(&tmp.tables(), "pack/ok.wav").is_ok());
        for name in [
            "../dehors.wav",
            "pack/../../dehors.wav",
            outside.to_str().unwrap(),
            "",
            "pack",
            "absent.wav",
        ] {
            assert!(
                load_from::<Wavetable>(&tmp.tables(), name).is_err(),
                "{name}"
            );
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, tmp.tables().join("lien.wav")).unwrap();
            assert!(load_from::<Wavetable>(&tmp.tables(), "lien.wav").is_err());
        }
    }

    #[test]
    fn enregistre_puis_relit_sans_ecraser_par_surprise() {
        let tmp = TempDir::new("enregistrer");
        let dir = tmp.tables();
        let sine: Vec<f32> = harmonic(1).collect();
        for c in FORBIDDEN.chars() {
            let refused = save_in(&dir, &format!("C{c}été"), &sine, true);
            assert!(matches!(refused, Err(SaveError::Failed(_))), "{c}");
        }
        assert_eq!(save_in(&dir, " été ", &sine, false).unwrap(), "été.wav");
        let peak = |name: &str| {
            let table = richest(&load_from(&dir, name).unwrap());
            assert_eq!((table.frames.len(), table.frames[0].len()), (1, 1));
            table.sample(0.0, 0, 0.25)
        };
        assert!((peak("été.wav") - 1.0).abs() < 1e-3);

        let half: Vec<f32> = sine.iter().map(|s| s / 2.0).collect();
        let again = save_in(&dir, "été.wav", &half, false);
        assert_eq!(again, Err(SaveError::Exists));
        assert!((peak("été.wav") - 1.0).abs() < 1e-3);
        save_in(&dir, "été", &half, true).unwrap();
        assert!((peak("été.wav") - 0.5).abs() < 1e-3);

        for name in [
            "",
            " ",
            ".wav",
            "..",
            "../x",
            "pack/x",
            "a\\b",
            "a\0",
            &"x".repeat(241),
        ] {
            let refused = save_in(&dir, name, &sine, true);
            assert!(matches!(refused, Err(SaveError::Failed(_))), "{name:?}");
        }
        assert_eq!(list_in(&dir), ["été.wav"]);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "aucun reste");
    }

    #[test]
    fn l_interface_voit_la_table_chargee() {
        let slot = WavetableSlot::default();
        assert_eq!(slot.shown().frames.len(), 4);
        assert!((slot.shown().sample(0.0, 0, 0.25) - 1.0).abs() < 1e-3);
        slot.load();
        assert_eq!(slot.shown().frames[2].len(), 1);
    }

    #[test]
    fn la_miniature_montre_la_trame_du_milieu() {
        let built_in = Thumbnail::default();
        assert_eq!(built_in.frames, 4);
        // Dent de scie : troisième trame sur quatre.
        assert!(built_in.wave[8] > 0.6 && built_in.wave[56] < -0.6);

        let flute: Thumbnail = open("akwf:flute").unwrap();
        assert_eq!(flute.frames, 17);
        assert!(flute.wave.iter().any(|s| s.abs() > 0.1));

        let tmp = TempDir::new("miniature");
        let mut samples = vec![0.0; TABLE_LEN];
        samples.extend(harmonic(1));
        save_in(&tmp.tables(), "deux", &samples, false).unwrap();
        let two: Thumbnail = load_from(&tmp.tables(), "deux.wav").unwrap();
        assert_eq!(two.frames, 2);
        assert!((two.wave[16] - 1.0).abs() < 1e-3);
        assert!(load_from::<Thumbnail>(&tmp.tables(), "../deux.wav").is_err());
    }

    #[test]
    fn la_table_en_cours_d_edition_se_joue_sans_changer_de_nom() {
        let slot = WavetableSlot::default();
        slot.select(Some("akwf:flute".into()));
        slot.preview(&harmonic(1).collect::<Vec<_>>());
        assert!(!slot.take_request());
        assert_eq!(slot.take_ready().unwrap().frames.len(), 1);
        assert_eq!(slot.shown().frames.len(), 1);
        assert_eq!(slot.name().as_deref(), Some("akwf:flute"));
    }

    #[test]
    fn liste_les_wav_des_sous_dossiers() {
        let tmp = TempDir::new("liste");
        let dir = tmp.tables();
        fs::create_dir_all(dir.join("a/b/c/d")).unwrap();
        for name in [
            "z.wav",
            "pack/B.WAV",
            "notes.txt",
            "a/b/c/ok.wav",
            "a/b/c/d/trop.wav",
        ] {
            fs::write(dir.join(name), b"").unwrap();
        }
        assert_eq!(list_in(&dir), ["a/b/c/ok.wav", "pack/B.WAV", "z.wav"]);
        assert!(list_in(&tmp.0.join("absent")).is_empty());
    }

    #[test]
    fn refuse_un_fichier_trop_gros() {
        let tmp = TempDir::new("taille");
        let file = File::create(tmp.tables().join("gros.wav")).unwrap();
        file.set_len(wav::MAX_FILE_LEN + 1).unwrap();
        let error = load_from::<Wavetable>(&tmp.tables(), "gros.wav").err();
        assert_eq!(error.as_deref(), Some(Wavetable::TOO_BIG));
        file.set_len(wav::MAX_SAMPLE_FILE_LEN + 1).unwrap();
        let error = load_from::<Sample>(&tmp.tables(), "gros.wav").err();
        assert_eq!(error.as_deref(), Some(Sample::TOO_BIG));
    }

    #[test]
    fn un_echec_garde_le_nom_et_rend_la_table_integree() {
        let slot = WavetableSlot::default();
        assert!(!slot.take_request());
        slot.set(Some("../absent.wav".into()));
        assert!(slot.take_request());
        assert!(!slot.take_request());
        assert!(slot.take_ready().is_none());
        slot.load();
        assert_eq!(slot.take_ready().unwrap().frames.len(), 4);
        assert!(slot.take_ready().is_none());
        assert_eq!(slot.map(Clone::clone).as_deref(), Some("../absent.wav"));
        assert!(slot.error().unwrap().contains("hors du dossier"));
        slot.select(None);
        slot.load();
        assert_eq!(slot.error(), None);
    }

    #[test]
    fn le_passage_au_thread_audio_est_sans_verrou() {
        assert!(AtomicCell::<Option<Box<Wavetable>>>::is_lock_free());
        assert!(AtomicCell::<Option<Box<Sample>>>::is_lock_free());
    }
}
