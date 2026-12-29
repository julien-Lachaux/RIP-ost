# RIP-ost

Synthétiseur wavetable polyphonique pour Linux, en VST3 et CLAP. Il vise [Lemon Studio](https://github.com/ItsAlphaNeon/Lemon-Studio) sous Fedora KDE, sans Wine.

État actuel : 16 voix, deux oscillateurs wavetable (sinus, triangle, dent de scie, carré, avec passage continu de l'un à l'autre), une enveloppe ADSR, le pitch bend, une matrice de modulation et une fenêtre de réglages simple. La suite est dans [ROADMAP.md](ROADMAP.md).

## Compiler et installer

Il faut Rust 1.95 ou plus récent ([rustup](https://rustup.rs)) et un compilateur C pour l'édition de liens (`sudo dnf install gcc`).

```sh
cargo xtask bundle rip-ost --release
mkdir -p ~/.clap ~/.vst3
cp --remove-destination target/bundled/RIP-ost.clap ~/.clap/
cp -r --remove-destination target/bundled/RIP-ost.vst3 ~/.vst3/
```

Redémarre ensuite Lemon Studio et relance la recherche de plugins. `--remove-destination` évite de faire planter un hôte ouvert qui utilise encore l'ancienne version.

## Interface

Chaque réglage a un curseur et un champ de saisie. Au clavier : Tab pour changer de réglage, flèches gauche et droite pour bouger le curseur, ou saisie d'une valeur puis Entrée.

Limites connues :

- La fenêtre a une taille fixe.
- Les lecteurs d'écran ne voient pas les réglages : egui-baseview ne transmet pas encore les noms à AccessKit.
- Si l'hôte est lancé avec `EGL_PLATFORM=wayland`, l'ouverture de la fenêtre le fait planter ([baseview 386](https://github.com/RustAudio/baseview/issues/386)). Lance-le avec `env -u EGL_PLATFORM`.

## Modulation

Seize connexions relient chacune une source à un réglage, avec une quantité de -100 à 100 %. Elles n'ont pas encore d'écran : elles se règlent dans la liste des paramètres de l'hôte (« Mod 1 Source », « Mod 1 Destination », « Mod 1 Quantité »).

- Sources : enveloppes 1 à 3 (la première est celle de l'amplitude), LFO 1 à 4, vélocité, aftertouch, molette, macros 1 à 4.
- Destinations : position, niveau et hauteur de chaque oscillateur. À 100 %, la hauteur bouge de 24 demi-tons.
- Un LFO repart à chaque note, ou suit la position du morceau si « Relance par note » est désactivé. La forme « Dessin » reste un triangle tant que l'interface ne permet pas de la dessiner.

## Tester

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

Les plugins compilés se valident avec [clap-validator](https://github.com/free-audio/clap-validator) et [pluginval](https://github.com/Tracktion/pluginval).

## Code

| Fichier | Rôle |
|---|---|
| `src/dsp.rs` | Moteur audio (wavetable, voix) |
| `src/envelope.rs` | Enveloppe ADSR |
| `src/modulation/` | Sources, LFO, matrice et leurs paramètres |
| `src/params.rs` | Paramètres vus par l'hôte |
| `src/editor.rs` | Fenêtre de réglages (egui) |
| `src/lib.rs` | Lien entre l'hôte et le moteur, export CLAP et VST3 |
| `xtask/` | Commande `cargo xtask bundle` |

Trois règles à garder :

- Dans `process`, ni allocation, ni verrou, ni accès disque.
- Les `id` des paramètres, `CLAP_ID` et `VST3_CLASS_ID` sont enregistrés dans les projets : ils ne changent plus après la première version publiée.
- Le dépôt est sous licence MIT. Vital, Surge XT et Lemon Studio sont sous GPLv3 : on s'en inspire sans copier leur code.
