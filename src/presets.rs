//! Presets : lecture, contrôle et enregistrement. Un fichier de preset est une donnée non fiable.
//!
//! Le format est le JSON de l'état nice-plug (`version`, `params`, `fields`), dans un fichier `.ripost`. Accès disque :
//! à appeler depuis l'interface, jamais depuis `process`.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use nice_plug::params::internals::ParamPtr;
use nice_plug::params::{Param, Params};
use nice_plug::plugin::{ParamValue, PluginState};

use crate::dsp::Wavetable;
use crate::params::SynthParams;
use crate::wavetables::{self, FORBIDDEN};

/// Champ du projet qui n'entre pas dans un preset : la taille de la fenêtre.
const WINDOW: &str = "zoom";
const EXTENSION: &str = "ripost";
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_NAME_BYTES: usize = 100;
/// Entrées de dossier examinées au plus, pour qu'un dossier énorme ne bloque pas la fenêtre.
const MAX_ENTRIES: usize = 10_000;

/// Lit un preset. L'état rendu est complet et sûr : un réglage absent ou d'un autre type prend sa valeur par défaut, un
/// réglage inconnu est ignoré, une valeur hors limites est ramenée dans les limites (nice-plug ne le fait pas).
pub fn parse(bytes: &[u8]) -> Result<PluginState, String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("fichier trop gros".into());
    }
    let mut state: PluginState =
        serde_json::from_slice(bytes).map_err(|e| format!("fichier illisible ({e})"))?;
    let defaults = SynthParams::default();
    let mut known = 0;
    let mut params = std::collections::BTreeMap::new();
    for (id, ptr, _) in defaults.param_map() {
        let value = state.params.remove(&id);
        known += usize::from(value.is_some());
        if matches!(value, Some(ParamValue::F32(v)) if !v.is_finite()) {
            return Err(format!("valeur non finie pour « {id} »"));
        }
        // SAFETY: `defaults` vit plus longtemps que ses pointeurs.
        let value = unsafe { checked(ptr, value) };
        params.insert(id, value);
    }
    if known == 0 {
        return Err("ce n'est pas un preset RIP-ost".into());
    }
    // Même règle pour les champs `#[persist]`. nice-plug laisse sa valeur par défaut à un champ illisible.
    defaults.deserialize_fields(&state.fields);
    let mut fields = defaults.serialize_fields();
    // Un champ absent laisse la fenêtre comme elle est.
    fields.remove(WINDOW);
    Ok(PluginState {
        version: state.version,
        params,
        fields,
    })
}

/// Valeur de `value` ramenée dans les limites du paramètre, sinon valeur par défaut.
///
/// # Safety
///
/// `ptr` doit pointer sur un paramètre vivant.
unsafe fn checked(ptr: ParamPtr, value: Option<ParamValue>) -> ParamValue {
    let limits = unsafe { [ptr.preview_plain(0.0), ptr.preview_plain(1.0)] };
    // Certaines plages sont inversées.
    let (min, max) = (limits[0].min(limits[1]), limits[0].max(limits[1]));
    unsafe {
        match (ptr, value) {
            (ParamPtr::FloatParam(_), Some(ParamValue::F32(v))) => {
                ParamValue::F32(v.clamp(min, max))
            }
            (ParamPtr::FloatParam(p), _) => ParamValue::F32((*p).default_plain_value()),
            (ParamPtr::BoolParam(_), Some(ParamValue::Bool(v))) => ParamValue::Bool(v),
            (ParamPtr::BoolParam(p), _) => ParamValue::Bool((*p).default_plain_value()),
            (ParamPtr::IntParam(_) | ParamPtr::EnumParam(_), Some(ParamValue::I32(v))) => {
                ParamValue::I32(v.clamp(min as i32, max as i32))
            }
            (ParamPtr::IntParam(p), _) => ParamValue::I32((*p).default_plain_value()),
            (ParamPtr::EnumParam(p), value) => {
                // Un identifiant inconnu laisse la valeur par défaut en place.
                if let Some(ParamValue::String(id)) = value {
                    (*p).set_from_id(&id);
                }
                ParamValue::I32((*p).unmodulated_plain_value())
            }
        }
    }
}

/// `~/.local/share/rip-ost/presets` sous Linux, à côté du dossier des wavetables.
pub fn user_dir() -> Option<PathBuf> {
    Some(wavetables::user_dir::<Wavetable>()?.with_file_name("presets"))
}

/// Noms des presets du dossier, triés. Les liens symboliques sont ignorés : ils peuvent sortir du dossier.
pub fn list(dir: &Path) -> Result<Vec<String>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut names: Vec<String> = entries
        .take(MAX_ENTRIES)
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let name = file.strip_suffix(EXTENSION)?.strip_suffix('.')?;
            (check_name(name).ok()? == name).then(|| name.to_owned())
        })
        .collect();
    names.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    Ok(names)
}

pub fn load(dir: &Path, name: &str) -> Result<PluginState, String> {
    let path = path(dir, name)?;
    // Avant l'ouverture : ouvrir un tube nommé bloquerait la fenêtre.
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        return Err("fichier introuvable".into());
    }
    let mut bytes = Vec::new();
    File::open(&path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    parse(&bytes)
}

pub fn exists(dir: &Path, name: &str) -> bool {
    path(dir, name).is_ok_and(|path| fs::symlink_metadata(path).is_ok())
}

/// Enregistre sous `name` et rend le nom retenu. Refuse de remplacer un preset si `replace` est faux.
pub fn save(dir: &Path, name: &str, state: &PluginState, replace: bool) -> Result<String, String> {
    let name = check_name(name)?;
    let path = path(dir, name)?;
    if !replace && exists(dir, name) {
        return Err("ce nom est déjà pris".into());
    }
    let mut state = state.clone();
    state.fields.remove(WINDOW);
    let json = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
    // Un preset que la lecture refuserait serait perdu.
    parse(&json)?;
    // Écrit à côté puis renomme : une coupure ne laisse pas de preset à moitié écrit.
    let temporary = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    fs::create_dir_all(dir)
        .and_then(|()| File::create(&temporary))
        .and_then(|mut file| {
            file.write_all(&json)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, &path))
        .map_err(|e| {
            let _ = fs::remove_file(&temporary);
            e.to_string()
        })?;
    Ok(name.to_owned())
}

fn path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(dir.join(format!("{}.{EXTENSION}", check_name(name)?)))
}

/// Un nom de preset devient un nom de fichier : il ne doit pas pouvoir sortir du dossier.
fn check_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        Err("donne un nom au preset".into())
    } else if name.len() > MAX_NAME_BYTES {
        Err("nom trop long".into())
    } else if name.starts_with('.')
        || name.contains(|c: char| c.is_control() || FORBIDDEN.contains(c))
    {
        Err(format!(
            "un nom ne commence pas par un point et ne contient aucun de ces caractères : {FORBIDDEN}"
        ))
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(test: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("rip-ost-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
        fn write(&self, file: &str, bytes: &[u8]) {
            fs::create_dir_all(&self.0).unwrap();
            fs::write(self.0.join(file), bytes).unwrap();
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn preset(params: &str) -> Result<PluginState, String> {
        parse(format!(r#"{{"params":{{{params}}},"fields":{{}}}}"#).as_bytes())
    }

    fn f32_of(state: &PluginState, id: &str) -> f32 {
        match state.params[id] {
            ParamValue::F32(v) => v,
            ref other => panic!("{id} : {other:?}"),
        }
    }

    #[test]
    fn un_preset_ancien_ou_plus_recent_donne_un_etat_complet() {
        let state =
            preset(r#""attack":{"f32":0.5},"decay":{"bool":true},"reglage_futur":{"f32":3.0}"#)
                .unwrap();
        let defaults = SynthParams::default();
        assert_eq!(state.params.len(), defaults.param_map().len());
        assert_eq!(f32_of(&state, "attack"), 0.5);
        assert_eq!(
            f32_of(&state, "decay"),
            defaults.env.decay.default_plain_value()
        );
        assert_eq!(f32_of(&state, "gain"), defaults.gain.default_plain_value());
        assert!(!state.params.contains_key("reglage_futur"));
    }

    #[test]
    fn la_wavetable_du_preset_est_reprise_ou_remise_par_defaut() {
        let slot = |fields: &str| {
            let json = format!(r#"{{"params":{{"gain":{{"f32":0.5}}}},"fields":{{{fields}}}}}"#);
            parse(json.as_bytes()).unwrap().fields
        };
        let fields = slot(r#""wavetable_1":"\"pack/a.wav\"","futur":"1""#);
        assert_eq!(fields["wavetable_1"], r#""pack/a.wav""#);
        assert_eq!(fields["wavetable_2"], "null");
        assert_eq!(
            slot("")["wavetable_1"],
            "null",
            "pas celle du son précédent"
        );
        assert!(!fields.contains_key("futur"));
    }

    #[test]
    fn la_taille_de_la_fenetre_suit_le_projet_mais_jamais_un_preset() {
        let project = SynthParams::default();
        project.zoom.store(Some(1.5));
        let mut state = preset(r#""gain":{"f32":0.5}"#).unwrap();
        state.fields = project.serialize_fields();
        let reopened = SynthParams::default();
        reopened.deserialize_fields(&state.fields);
        assert_eq!(reopened.zoom.load(), Some(1.5));

        let dir = Dir::new("fenetre");
        save(&dir.0, "Son", &state, false).unwrap();
        let file = fs::read_to_string(path(&dir.0, "Son").unwrap()).unwrap();
        assert!(!file.contains(WINDOW));
        // Même un preset modifié à la main ne change pas la fenêtre ouverte.
        let json = serde_json::to_vec(&state).unwrap();
        reopened.zoom.store(Some(0.8));
        reopened.deserialize_fields(&parse(&json).unwrap().fields);
        assert_eq!(reopened.zoom.load(), Some(0.8));
    }

    #[test]
    fn un_type_de_filtre_inconnu_donne_la_valeur_par_defaut() {
        let kind = |value: &str| {
            let state = preset(&format!(r#""filter_type_1":{value}"#)).unwrap();
            match state.params["filter_type_1"] {
                ParamValue::I32(v) => v,
                ref other => panic!("{other:?}"),
            }
        };
        assert_eq!(kind(r#"{"string":"inconnu"}"#), 0);
        assert_eq!(kind(r#"{"i32":-5}"#), 0);
        assert_eq!(
            kind(r#"{"i32":99}"#),
            crate::filter::FilterType::High as i32
        );
    }

    #[test]
    fn les_valeurs_hors_limites_sont_ramenees_dans_les_limites() {
        let state =
            preset(r#""gain":{"f32":1e9},"sustain":{"f32":-4.0},"semis_1":{"i32":2000000000}"#)
                .unwrap();
        assert_eq!(
            f32_of(&state, "gain"),
            SynthParams::default().gain.preview_plain(1.0)
        );
        assert_eq!(f32_of(&state, "sustain"), 0.0);
        assert!(matches!(state.params["semis_1"], ParamValue::I32(24)));
    }

    #[test]
    fn les_fichiers_invalides_sont_refuses() {
        for params in [
            r#""gain":{"f32":1e300}"#,
            r#""gain":{"f32":1e999}"#,
            r#""gain":{"f32":NaN}"#,
            r#""gain":{"f32":null}"#,
            r#""autre":{"f32":1.0}"#,
            "",
        ] {
            assert!(preset(params).is_err(), "{params}");
        }
        assert!(parse(b"").is_err());
        assert!(parse(&[0xff; 64]).is_err());
        assert!(parse("[".repeat(100_000).as_bytes()).is_err());
        assert!(parse(&vec![b' '; MAX_FILE_BYTES as usize + 1]).is_err());
    }

    #[test]
    fn enregistrer_puis_relire() {
        let dir = Dir::new("relire");
        assert!(list(&dir.0).unwrap().is_empty(), "dossier absent");
        let first = preset(r#""attack":{"f32":0.123}"#).unwrap();
        let second = preset(r#""attack":{"f32":0.456}"#).unwrap();
        assert_eq!(save(&dir.0, " Été 1.5 ", &first, false).unwrap(), "Été 1.5");
        assert_eq!(list(&dir.0).unwrap(), ["Été 1.5"]);

        assert!(save(&dir.0, "Été 1.5", &second, false).is_err());
        assert_eq!(f32_of(&load(&dir.0, "Été 1.5").unwrap(), "attack"), 0.123);
        save(&dir.0, "Été 1.5", &second, true).unwrap();
        assert_eq!(f32_of(&load(&dir.0, "Été 1.5").unwrap(), "attack"), 0.456);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1, "pas de reste");
    }

    #[test]
    fn un_nom_ne_sort_pas_du_dossier() {
        let dir = Dir::new("noms");
        let state = preset(r#""gain":{"f32":0.5}"#).unwrap();
        let long = "a".repeat(MAX_NAME_BYTES + 1);
        for name in [
            "", "  ", "..", "../x", "/tmp/x", "a/b", "a\\b", ".x", "a\0b", "a\nb", &long,
        ]
        .into_iter()
        .chain(cfg!(windows).then_some("C:x"))
        {
            assert!(save(&dir.0, name, &state, true).is_err(), "{name:?}");
            assert!(load(&dir.0, name).is_err(), "{name:?}");
        }
        assert!(!dir.0.exists());
    }

    #[test]
    #[cfg(unix)]
    fn seuls_les_vrais_fichiers_de_preset_sont_proposes() {
        let dir = Dir::new("liste");
        let json = include_bytes!("../presets/Init.ripost");
        dir.write("b.ripost", json);
        dir.write("A.ripost", json);
        dir.write("notes.txt", json);
        dir.write(".cache.ripost", json);
        dir.write("sansripost", json);
        fs::create_dir(dir.0.join("dossier.ripost")).unwrap();
        std::os::unix::fs::symlink(dir.0.join("notes.txt"), dir.0.join("lien.ripost")).unwrap();
        assert_eq!(list(&dir.0).unwrap(), ["A", "b"]);
        assert!(load(&dir.0, "lien").is_err());
        assert!(load(&dir.0, "dossier").is_err());
    }

    #[test]
    fn un_fichier_trop_gros_est_refuse() {
        let dir = Dir::new("gros");
        dir.write("gros.ripost", &vec![b' '; MAX_FILE_BYTES as usize + 1]);
        assert_eq!(load(&dir.0, "gros").unwrap_err(), "fichier trop gros");
    }
}
