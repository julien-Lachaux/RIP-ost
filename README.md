# RIP-ost

Synthétiseur wavetable polyphonique pour Linux, en VST3 et CLAP. Il vise [Lemon Studio](https://github.com/ItsAlphaNeon/Lemon-Studio) sous Fedora KDE, sans Wine.

État actuel : 16 voix, deux oscillateurs wavetable (sinus, triangle, dent de scie, carré, avec passage continu de l'un à l'autre), 54 tables d'ondes sous CC0 en deux banques, l'import de wavetables WAV, unisson jusqu'à 8 voix, sub et bruit, un filtre par voix (passe-bas, passe-bande, passe-haut) avec sa propre enveloppe, une enveloppe de volume, le pitch bend, la pédale de maintien, un mode mono, le glissando, une matrice de modulation, six effets (distorsion, chorus, delay, réverbération, égaliseur, compresseur) et une fenêtre de réglages simple. Les effets sont coupés par défaut et ne sont pas encore dans la fenêtre : ils se règlent depuis l'hôte, dans Lemon Studio par le menu « Browse parameters » du canal. La suite est dans [ROADMAP.md](ROADMAP.md).

## Compiler et installer

Il faut Rust 1.95 ou plus récent ([rustup](https://rustup.rs)) et un compilateur C pour l'édition de liens (`sudo dnf install gcc`).

```sh
cargo xtask bundle rip-ost --release
mkdir -p ~/.clap ~/.vst3
cp --remove-destination target/bundled/RIP-ost.clap ~/.clap/
cp -r --remove-destination target/bundled/RIP-ost.vst3 ~/.vst3/
```

Redémarre ensuite Lemon Studio et relance la recherche de plugins. `--remove-destination` évite de faire planter un hôte ouvert qui utilise encore l'ancienne version.

## Wavetables

Le menu « Wavetable » de chaque oscillateur propose la table intégrée, tes fichiers, puis deux banques livrées avec le plugin : AKWF-FREE (34 tables) et WaveEdit Online (20 tables). Sources et licences : [wavetables/README.md](wavetables/README.md).

Pour ajouter les tiennes, dépose tes fichiers WAV dans `~/.local/share/rip-ost/wavetables` (ou `$XDG_DATA_HOME/rip-ost/wavetables`), sous-dossiers compris, puis choisis-les dans le même menu.

- Trames de 2048 échantillons bout à bout, comme dans Serum, 256 au plus.
- PCM 16, 24 ou 32 bits, ou flottant 32 bits. D'un fichier stéréo, seul le canal gauche est lu.
- Un fichier dont la longueur n'est pas un multiple de 2048, de plus de 8 Mio, avec des valeurs non finies ou situé hors du dossier (liens symboliques compris) est refusé, et la raison s'affiche.

Le projet enregistre le nom du fichier, pas son contenu : pour ouvrir le projet ailleurs, copie aussi la wavetable. Changer de wavetable ne signale pas à l'hôte que le projet est modifié (limite de nice-plug) : pense à enregistrer.

## Jeu

- Mono : la dernière touche enfoncée sonne. En jeu lié, la hauteur change sans relancer les enveloppes ; au relâchement, la touche encore enfoncée la plus récente reprend.
- Glissando : il part de la note précédente, en mono comme en poly. À 0, il est coupé.
- Le filtre est désactivé par défaut.

## Interface

Chaque réglage a un curseur et un champ de saisie. Au clavier : Tab pour changer de réglage, flèches gauche et droite pour bouger le curseur, ou saisie d'une valeur puis Entrée.

Limites connues :

- La fenêtre a une taille fixe.
- Les lecteurs d'écran ne voient pas les réglages : egui-baseview ne transmet pas encore les noms à AccessKit.
- Si l'hôte est lancé avec `EGL_PLATFORM=wayland`, l'ouverture de la fenêtre le fait planter ([baseview 386](https://github.com/RustAudio/baseview/issues/386)). Lance-le avec `env -u EGL_PLATFORM`.

## Modulation

Seize connexions relient chacune une source à un réglage, avec une quantité de -100 à 100 %. Elles n'ont pas encore d'écran : elles se règlent dans la liste des paramètres de l'hôte (« Mod 1 Source », « Mod 1 Destination », « Mod 1 Quantité »).

- Sources : enveloppes 1 à 3 (la première est celle de l'amplitude), LFO 1 à 4, vélocité, aftertouch, molette, macros 1 à 4.
- Destinations : position, niveau et hauteur de chaque oscillateur, coupure et résonance du filtre. À 100 %, la hauteur bouge de 24 demi-tons et la coupure de 96.
- Un LFO repart à chaque note, ou suit la position du morceau si « Relance par note » est désactivé. La forme « Dessin » reste un triangle tant que l'interface ne permet pas de la dessiner.

## Presets

La barre du haut choisit un preset, passe au précédent ou au suivant, et enregistre le son actuel sous le nom saisi. Remplacer un preset demande une confirmation.

Tes presets sont des fichiers `.ripost` dans `~/.local/share/rip-ost/presets` (ou `$XDG_DATA_HOME/rip-ost/presets`). Pour en ajouter un, copie-le dans ce dossier puis rouvre la liste. Pour en supprimer un, efface son fichier.

Un preset retient le nom de ses wavetables, pas leur contenu : pour partager un preset qui utilise tes propres fichiers WAV, joins-les.

Un preset téléchargé n'est pas digne de confiance : taille limitée à 8 Mio, valeurs non finies refusées, valeurs hors limites ramenées dans les limites, liens symboliques ignorés.

## Tester

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

Le lecteur de presets se teste aussi avec des fichiers aléatoires ([cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz), Rust nightly) :

```sh
mkdir -p fuzz/corpus/preset
cargo +nightly fuzz run preset fuzz/corpus/preset presets -- -max_total_time=60
```

La CI valide aussi les plugins compilés avec [clap-validator](https://github.com/free-audio/clap-validator) et [pluginval](https://github.com/Tracktion/pluginval).

## Branches

Le développement se fait sur `develop` : chaque branche en part et y revient par une pull request. `main` ne reçoit que les releases.

## Code

| Fichier | Rôle |
|---|---|
| `src/dsp.rs` | Moteur audio (wavetable, voix, jeu des notes), sans dépendance directe au framework |
| `src/envelope.rs` | Enveloppe ADSR |
| `src/filter.rs` | Filtre d'état variable stéréo |
| `src/modulation/` | Sources, LFO, matrice et leurs paramètres |
| `src/wav.rs` | Lecture et contrôle des fichiers WAV, sans dépendance |
| `src/banks.rs` | Banques de tables livrées avec le plugin, lues dans `wavetables/` |
| `src/wavetables.rs` | Dossier de l'utilisateur, préparation des tables, passage au thread audio |
| `src/params.rs` | Paramètres vus par l'hôte |
| `src/effects.rs` | Chaîne d'effets, sans dépendance au framework |
| `src/effects_params.rs` | Paramètres des effets |
| `src/editor.rs` | Fenêtre de réglages (egui) |
| `src/browser.rs` | Barre de presets dans la fenêtre |
| `src/presets.rs` | Lecture, contrôle et enregistrement des presets |
| `presets/` | Presets d'origine, compilés dans le plugin |
| `fuzz/` | Test du lecteur de presets avec des fichiers aléatoires |
| `src/lib.rs` | Lien entre l'hôte et le moteur, export CLAP et VST3 |
| `xtask/` | Commande `cargo xtask bundle` |

Quatre règles à garder :

- Dans `process`, ni allocation, ni verrou, ni accès disque.
- Les `id` des paramètres, `CLAP_ID` et `VST3_CLASS_ID` sont enregistrés dans les projets : ils ne changent plus après la première version publiée.
- Un champ `#[persist]` vient d'un projet ou d'un preset : le code qui le lit doit borner et valider ce qu'il reçoit.
- Le dépôt est sous licence MIT. Vital, Surge XT et Lemon Studio sont sous GPLv3 : on s'en inspire sans copier leur code.
