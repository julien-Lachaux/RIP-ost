//! Choix d'un fichier WAV avec le sélecteur du bureau, puis import dans le dossier de l'utilisateur.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::wavetables::{self, UserFile};

/// `rfd` rend la même réponse pour une annulation et pour un sélecteur absent. Personne n'annule aussi vite.
const TOO_FAST: Duration = Duration::from_millis(200);

/// Nom du fichier importé, à donner à `FileSlot::select`, `None` si l'utilisateur annule, ou message à montrer.
type Answer = Result<Option<String>, String>;

/// Une demande de fichier à la fois. La boîte et l'import tournent sur un thread à part : ni l'interface ni le son
/// n'attendent. Si la fenêtre du plugin se ferme avant, le fichier choisi est importé mais pas sélectionné.
#[derive(Default)]
pub struct FileDialog(Option<Receiver<Answer>>);

impl FileDialog {
    /// Sans effet si une boîte est déjà ouverte.
    pub fn open<T: UserFile>(&mut self) {
        self.start(|| {
            answer::<T>(TOO_FAST, || {
                rfd::FileDialog::new()
                    .set_title("Choisir un fichier WAV")
                    // Le filtre du portail distingue les majuscules.
                    .add_filter("Fichiers WAV", &["wav", "WAV"])
                    .pick_file()
            })
        });
    }

    fn start(&mut self, work: impl FnOnce() -> Answer + Send + 'static) {
        if self.is_open() {
            return;
        }
        let (tx, rx) = channel();
        // Si le thread ne démarre pas, `tx` disparaît et `poll` rend une erreur.
        let _ = thread::Builder::new()
            .name("rip-ost-fichier".into())
            .spawn(move || tx.send(work()));
        self.0 = Some(rx);
    }

    /// Vrai jusqu'à ce que `poll` rende la réponse : la vue doit alors se redessiner régulièrement.
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    /// Réponse, une seule fois. À appeler à chaque image.
    pub fn poll(&mut self) -> Option<Answer> {
        let answer = match self.0.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("le sélecteur de fichiers a échoué".into()),
        };
        self.0 = None;
        Some(answer)
    }
}

fn answer<T: UserFile>(too_fast: Duration, pick: impl FnOnce() -> Option<PathBuf>) -> Answer {
    let start = Instant::now();
    match pick() {
        Some(path) => wavetables::import::<T>(&path).map(Some),
        None if start.elapsed() < too_fast => {
            let dir = wavetables::user_dir::<T>().unwrap_or_default();
            Err(format!(
                "sélecteur de fichiers indisponible : copie le fichier dans {}",
                dir.display()
            ))
        }
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise::Sample;

    fn wait(dialog: &mut FileDialog) -> Answer {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Some(answer) = dialog.poll() {
                return answer;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("pas de réponse");
    }

    #[test]
    fn une_seule_boite_a_la_fois_et_une_seule_reponse() {
        let mut dialog = FileDialog::default();
        assert!(dialog.poll().is_none());
        let (go, gate) = channel::<()>();
        dialog.start(move || {
            let _ = gate.recv();
            Ok(Some("vent.wav".into()))
        });
        assert!(dialog.is_open() && dialog.poll().is_none());
        dialog.start(|| panic!("seconde boîte"));
        go.send(()).unwrap();
        assert_eq!(wait(&mut dialog), Ok(Some("vent.wav".into())));
        assert!(!dialog.is_open() && dialog.poll().is_none());
    }

    #[test]
    fn un_thread_qui_echoue_rend_une_erreur() {
        let mut dialog = FileDialog::default();
        dialog.start(|| panic!("échec voulu"));
        assert!(wait(&mut dialog).is_err());
        assert!(!dialog.is_open());
    }

    #[test]
    fn un_selecteur_absent_n_est_pas_une_annulation() {
        let hour = Duration::from_secs(3600);
        let absent = answer::<Sample>(hour, || None);
        let folder = PathBuf::from("rip-ost").join("samples");
        assert!(absent.is_err_and(|e| e.contains(folder.to_str().unwrap())));
        assert_eq!(answer::<Sample>(Duration::ZERO, || None), Ok(None));
        let missing = answer::<Sample>(hour, || Some("/absent/vent.wav".into()));
        assert!(missing.is_err());
    }
}
