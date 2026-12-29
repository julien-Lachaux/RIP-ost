# RIP-ost

Synthétiseur wavetable polyphonique pour Linux, en VST3 et CLAP. Il vise [Lemon Studio](https://github.com/ItsAlphaNeon/Lemon-Studio) sous Fedora KDE, sans Wine.

État actuel : 16 voix, deux oscillateurs wavetable (sinus, triangle, dent de scie, carré, avec passage continu de l'un à l'autre), une enveloppe ADSR, le pitch bend, six effets (distorsion, chorus, delay, réverbération, égaliseur, compresseur) et une fenêtre de réglages simple. Les effets sont coupés par défaut et ne sont pas encore dans la fenêtre : ils se règlent depuis l'hôte, dans Lemon Studio par le menu « Browse parameters » du canal. La suite est dans [ROADMAP.md](ROADMAP.md).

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

## Tester

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

Les plugins compilés se valident avec [clap-validator](https://github.com/free-audio/clap-validator) et [pluginval](https://github.com/Tracktion/pluginval).

## Code

| Fichier | Rôle |
|---|---|
| `src/dsp.rs` | Moteur audio (wavetable, enveloppe, voix), sans dépendance au framework |
| `src/params.rs` | Paramètres vus par l'hôte |
| `src/effects.rs` | Chaîne d'effets, sans dépendance au framework |
| `src/effects_params.rs` | Paramètres des effets |
| `src/editor.rs` | Fenêtre de réglages (egui) |
| `src/lib.rs` | Lien entre l'hôte et le moteur, export CLAP et VST3 |
| `xtask/` | Commande `cargo xtask bundle` |

Trois règles à garder :

- Dans `process`, ni allocation, ni verrou, ni accès disque.
- Les `id` des paramètres, `CLAP_ID` et `VST3_CLASS_ID` sont enregistrés dans les projets : ils ne changent plus après la première version publiée.
- Le dépôt est sous licence MIT. Vital, Surge XT et Lemon Studio sont sous GPLv3 : on s'en inspire sans copier leur code.
