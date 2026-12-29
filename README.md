# RIP-ost

Synthétiseur wavetable polyphonique pour Linux, en VST3 et CLAP. Il vise [Lemon Studio](https://github.com/ItsAlphaNeon/Lemon-Studio) sous Fedora KDE, sans Wine.

État actuel : 16 voix, deux oscillateurs wavetable (sinus, triangle, dent de scie, carré, avec passage continu de l'un à l'autre), une enveloppe ADSR et le pitch bend. Le plugin n'a pas encore d'interface graphique : dans Lemon Studio, ses réglages se trouvent dans le navigateur, par le menu « Browse parameters » du canal. La suite est dans [ROADMAP.md](ROADMAP.md).

## Compiler et installer

Il faut Rust 1.88 ou plus récent ([rustup](https://rustup.rs)) et un compilateur C pour l'édition de liens (`sudo dnf install gcc`).

```sh
cargo xtask bundle rip-ost --release
mkdir -p ~/.clap ~/.vst3
cp target/bundled/RIP-ost.clap ~/.clap/
cp -r target/bundled/RIP-ost.vst3 ~/.vst3/
```

Relance ensuite la recherche de plugins dans Lemon Studio.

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
| `src/lib.rs` | Lien entre l'hôte et le moteur, export CLAP et VST3 |
| `xtask/` | Commande `cargo xtask bundle` |

Trois règles à garder :

- Dans `process`, ni allocation, ni verrou, ni accès disque.
- Les `id` des paramètres, `CLAP_ID` et `VST3_CLASS_ID` sont enregistrés dans les projets : ils ne changent plus après la première version publiée.
- Le dépôt est sous licence MIT. Vital, Surge XT et Lemon Studio sont sous GPLv3 : on s'en inspire sans copier leur code.
