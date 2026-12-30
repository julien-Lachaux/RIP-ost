<div align="center">
<h1>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-slogan-sombre.svg">
  <img alt="RIP-ost, Libre et mal élevé·e" src="assets/logo-slogan-clair.svg" width="640">
</picture>
</h1>

**Le synthé qui riposte.**<br>
Synthé wavetable polyphonique, gratuit et libre, en VST3 et CLAP, pour Linux, Windows et macOS.

[Télécharger](https://github.com/julien-Lachaux/RIP-ost/releases) · [Installer](#installer) · [Site](https://rip-ost.fr) · [Nouveautés](CHANGELOG.md) · [Feuille de route](ROADMAP.md)

<img src="assets/captures/voix.webp" width="100%" alt="Vue Voix : l'onde de l'oscillateur en rouge sur fond noir, ses boutons rotatifs, le filtre et l'enveloppe">
</div>

## Trois oscillateurs, zéro patron·ne

- Trois oscillateurs wavetable, un sub et deux bruits, 16 voix, unisson jusqu'à 8.
- 54 tables d'ondes fournies, import de fichiers WAV et éditeur.
- De un à six filtres, trois enveloppes, quatre LFO et 16 liaisons de modulation.
- Huit chaînes d'effets en parallèle : distorsion, filtre, chorus, delay, réverbération, égaliseur, compresseur.
- 72 presets, dont 36 pour la tekno, la hardtek, la frenchcore, l'acidcore, la tribe et la mentalcore.

Il vise d'abord [Lemon Studio](https://github.com/ItsAlphaNeon/Lemon-Studio) sous Fedora KDE, sans Wine.

| Tables | Effets |
|:---:|:---:|
| <img src="assets/captures/tables.webp" alt="Vue Tables : les banques à gauche, les tables au milieu, l'éditeur d'onde à droite"> | <img src="assets/captures/effets.webp" alt="Vue Effets : une chaîne de sept effets, de la distorsion à la réverbération, et les réglages de la distorsion en grand"> |
| **Modulation** | **Presets** |
| <img src="assets/captures/modulation.webp" alt="Vue Modulation : la liste des liaisons, l'enveloppe et le LFO"> | <img src="assets/captures/presets.webp" alt="Navigateur de presets : recherche, catégories et liste des sons"> |

## 42 Hz de wokisme

40 thèmes : Antifa au départ, Anarchiste, Écologie, Féministe, Palestine, et un par drapeau d'orientation, de genre ou de lutte LGBT.

| Anarchiste | Palestine |
|:---:|:---:|
| <img src="assets/captures/theme-anarchie.webp" alt="La fenêtre dans le thème Anarchiste, en noir et blanc"> | <img src="assets/captures/theme-palestine.webp" alt="La fenêtre dans le thème Palestine, en rouge, vert et blanc"> |
| **Transgenre** | **Féministe** |
| <img src="assets/captures/theme-trans.webp" alt="La fenêtre dans le thème Transgenre, en bleu, rose et blanc"> | <img src="assets/captures/theme-feministe.webp" alt="La fenêtre dans le thème Féministe, en violet"> |

## Installer

### Linux

Il faut un système x86-64 avec glibc 2.39 ou plus récente : Fedora 40, Ubuntu 24.04, Debian 13 ou une version suivante. Sur un système plus ancien, [compile le plugin](#compiler).

Télécharge `rip-ost-1.0.0-linux-x86_64.tar.gz` et `SHA256SUMS` sur la [page des versions](https://github.com/julien-Lachaux/RIP-ost/releases), puis, dans le même dossier :

```sh
sha256sum -c --ignore-missing SHA256SUMS
tar xf rip-ost-1.0.0-linux-x86_64.tar.gz
cd rip-ost-1.0.0-linux-x86_64
mkdir -p ~/.clap ~/.vst3
cp --remove-destination RIP-ost.clap ~/.clap/
cp -r --remove-destination RIP-ost.vst3 ~/.vst3/
```

La première commande doit répondre `OK`. Redémarre ensuite ton logiciel de musique et relance la recherche de plugins. Un seul des deux formats suffit : prends le CLAP si ton logiciel l'accepte. Pour mettre à jour, refais les mêmes commandes. `--remove-destination` évite de faire planter un hôte ouvert qui utilise encore l'ancienne version.

Pour désinstaller :

```sh
rm -r ~/.clap/RIP-ost.clap ~/.vst3/RIP-ost.vst3
```

Tes presets, tes tables et tes samples restent dans `~/.local/share/rip-ost`, et le thème choisi dans `~/.config/rip-ost`. Supprime ces dossiers seulement si tu n'en veux plus.

### Windows

Windows 10 ou 11, 64 bits. Le plugin est compilé pour x86-64 : sur un PC ARM, il lui faut un hôte x86-64, que Windows émule.

Télécharge `rip-ost-1.0.0-windows-x86_64.zip` sur la [page des versions](https://github.com/julien-Lachaux/RIP-ost/releases) et décompresse-le, puis copie :

- `RIP-ost.clap` dans `C:\Program Files\Common Files\CLAP` ;
- le dossier `RIP-ost.vst3` entier, sans l'ouvrir, dans `C:\Program Files\Common Files\VST3`.

Crée ces dossiers s'ils n'existent pas. Windows demande un accès administrateur, et peut afficher `Program Files` sous le nom « Programmes » et `Common Files` sous le nom « Fichiers communs ». N'utilise pas `Program Files (x86)` : il est réservé aux plugins 32 bits, et RIP-ost est en 64 bits.

Dans FL Studio (2024.1 ou plus récent pour le CLAP), ouvre Options > Manage plugins, coche « Verify plugins » et « Rescan previously verified plugins », puis lance « Find installed plugins ». Sans cette vérification, FL Studio peut ranger RIP-ost dans les effets. C'est un instrument : ajoute-le dans le Channel Rack.

L'archive n'est pas signée. Si Windows bloque le plugin, fais un clic droit sur le `.zip` avant de le décompresser, puis Propriétés, « Débloquer ».

Si Windows affiche que le plugin « n'est pas conçu pour s'exécuter sous Windows ou contient une erreur », supprime toutes les copies de RIP-ost, y compris dans `Program Files (x86)`, copie-les à nouveau depuis le `.zip` et relance la recherche. Avec le code `0xc0e90002`, c'est plutôt le [Contrôle intelligent des applications](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003) de Windows 11 qui refuse un plugin non signé.

Pour désinstaller, supprime `RIP-ost.clap` et `RIP-ost.vst3` de ces deux dossiers.

### macOS

Un seul plugin pour les processeurs Apple et Intel. Télécharge `rip-ost-1.0.0-macos-universel.zip` et `SHA256SUMS` sur la [page des versions](https://github.com/julien-Lachaux/RIP-ost/releases), ouvre le Terminal dans le même dossier, puis :

```sh
shasum -a 256 --ignore-missing -c SHA256SUMS
unzip rip-ost-1.0.0-macos-universel.zip
cd rip-ost-1.0.0-macos-universel
mkdir -p ~/Library/Audio/Plug-Ins/CLAP ~/Library/Audio/Plug-Ins/VST3
cp -R RIP-ost.clap ~/Library/Audio/Plug-Ins/CLAP/
cp -R RIP-ost.vst3 ~/Library/Audio/Plug-Ins/VST3/
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/RIP-ost.clap ~/Library/Audio/Plug-Ins/VST3/RIP-ost.vst3
```

La dernière commande est nécessaire : le plugin n'est pas notarisé par Apple, et macOS refuse de le charger tant qu'il est marqué comme téléchargé. La première doit répondre `OK`. Si Safari a déjà décompressé le fichier, commence à la ligne `cd`.

Pour désinstaller :

```sh
rm -r ~/Library/Audio/Plug-Ins/CLAP/RIP-ost.clap ~/Library/Audio/Plug-Ins/VST3/RIP-ost.vst3
```

Logic Pro et GarageBand ne lisent que le format Audio Unit, que RIP-ost ne propose pas.

### Où sont tes fichiers

| Système | Presets, wavetables, samples et thème |
|---|---|
| Linux | `~/.local/share/rip-ost`, et `~/.config/rip-ost` pour le thème |
| Windows | `%APPDATA%\rip-ost` |
| macOS | `~/Library/Application Support/rip-ost` |

Désinstaller le plugin ne les efface pas. Pour repartir de zéro, supprime ces dossiers. La suite de ce document donne les chemins de Linux.

## Compiler

Il faut Rust 1.95 ou plus récent ([rustup](https://rustup.rs)) et un compilateur C pour l'édition de liens (`sudo dnf install gcc`).

```sh
cargo xtask bundle rip-ost --release
mkdir -p ~/.clap ~/.vst3
cp --remove-destination target/bundled/RIP-ost.clap ~/.clap/
cp -r --remove-destination target/bundled/RIP-ost.vst3 ~/.vst3/
```

## Wavetables

Le menu « Table » de chaque oscillateur propose la table intégrée, tes fichiers, puis deux banques livrées avec le plugin : Adventure Kid (34 tables) et WaveEdit (20 tables). Sources et licences : [wavetables/README.md](wavetables/README.md).

Pour ajouter les tiennes, clique sur « Importer un WAV » dans la vue « Tables » : le fichier est copié dans ton dossier et chargé dans l'oscillateur choisi. Tu peux aussi déposer tes fichiers WAV dans `~/.local/share/rip-ost/wavetables` (ou `$XDG_DATA_HOME/rip-ost/wavetables`), sous-dossiers compris, puis les choisir dans le même menu.

- Trames de 2048 échantillons bout à bout, comme dans Serum, 256 au plus.
- PCM 16, 24 ou 32 bits, ou flottant 32 bits. D'un fichier stéréo, seul le canal gauche est lu.
- Un fichier dont la longueur n'est pas un multiple de 2048, de plus de 8 Mio, avec des valeurs non finies ou situé hors du dossier (liens symboliques compris) est refusé, et la raison s'affiche.

Le projet enregistre le nom du fichier, pas son contenu : pour ouvrir le projet ailleurs, copie aussi la wavetable. Changer de wavetable ne signale pas à l'hôte que le projet est modifié (limite de nice-plug) : pense à enregistrer.

### Éditeur

La vue « Tables » montre à gauche les trois oscillateurs et les banques, au milieu les tables de la banque et à droite l'éditeur, pour l'oscillateur choisi. Dans la vue « Voix », « Modifier la table » y mène. Un clic sur une table la charge.

- La première retouche d'une table de banque en crée une copie dans « Les tiennes ». La banque ne change pas.
- L'onde se dessine à la souris, ou au clavier : flèches gauche et droite pour choisir une colonne, haut et bas pour la déplacer.
- Les 16 premières harmoniques de la trame se règlent une par une.
- Une trame peut être normalisée, lissée, dupliquée ou supprimée. « Fondre de la première à la dernière » recalcule toutes les trames entre les deux.
- Chaque table garde 50 annulations.
- « Enregistrer » écrit un WAV flottant 32 bits dans le dossier ci-dessus et le choisit pour l'oscillateur. Un autre fichier du même nom n'est remplacé qu'après confirmation.

Les retouches s'entendent tout de suite, mais ni le projet ni les presets ne les gardent avant l'enregistrement : la vue rappelle combien de tables ne sont pas enregistrées. Le moteur retire la composante continue et l'harmonique 1024 : l'onde affichée ensuite peut différer un peu du dessin. L'onde affichée ne tient pas compte des modulations ni de la déformation.

## Samples

Chaque bruit peut jouer un fichier WAV : le bouton « Charger un WAV » de la vue « Voix » ouvre le sélecteur du bureau et copie le fichier dans `~/.local/share/rip-ost/samples`. Tu peux aussi l'y déposer toi-même, puis le choisir dans le menu du bruit.

- Mêmes formats que les wavetables, mais en mono ou en stéréo, de 1 à 768 kHz et de 20 Mo au plus.
- Avec le suivi du clavier, le sample garde sa hauteur d'origine sur la touche MIDI 60.
- Le projet enregistre le nom du fichier, pas son contenu, avec les mêmes limites que pour les wavetables.

## Jeu

- Mono : la dernière touche enfoncée sonne. En jeu lié, la hauteur change sans relancer les enveloppes ; au relâchement, la touche encore enfoncée la plus récente reprend.
- Glissando : il part de la note précédente, en mono comme en poly. À 0, il est coupé.
- FM : chaque oscillateur est modulé par le suivant, et le troisième par le premier, même si le modulateur est désactivé ou muet.
- Les oscillateurs 1 et 2 sont actifs par défaut ; l'oscillateur 3, le sub, les bruits et le filtre 1 sont désactivés. Toutes les sources passent par le filtre 1.
- Le délai du sub et des bruits part de la note. Une touche relâchée avant la fin du délai ne les fait pas sonner.

## Interface

En haut : les macros. À gauche : gain, presets et choix de la vue. En bas : réglage en cours et sources de modulation. Pour relier une source, glisse-la sur un bouton rotatif, ou choisis-la puis tourne le bouton ; Échap termine.

Le coin en bas à droite change la taille de la fenêtre, de 1280 × 720 à 2880 × 1620, à la souris ou avec les flèches. Le contenu grandit avec elle. Le projet garde cette taille, pas les presets. Sur un écran à une autre échelle, la fenêtre garde sa taille apparente.

Au clavier : Tab pour changer de réglage. La quantité des liaisons et le volume des chaînes d'effets ont un curseur : flèches gauche et droite pour le bouger, ou saisie d'une valeur puis Entrée.

La vue « Voix » règle une source à la fois, choisie à gauche : trois oscillateurs, un sub et deux bruits.

La vue « Effets » montre une chaîne en haut, dans l'ordre du son, et règle dessous l'effet choisi. À gauche, chaque source choisit sa chaîne. Une carte se glisse pour changer de place, ou se déplace avec ses boutons « Avancer » et « Reculer ».

Les réglages du son ont des boutons rotatifs. À la souris : glisser vers le haut ou le bas (Maj pour affiner), double-cliquer pour la valeur par défaut, cliquer sur la valeur pour la saisir. Au clavier : flèches, Page préc. et Page suiv., Début, Fin, Suppr pour la valeur par défaut, Entrée pour saisir, Échap pour annuler. L'arc extérieur montre la somme des modulations.

La vue « Réglages » propose 40 thèmes : Antifa, celui de départ, Anarchiste, Écologie, Féministe, Palestine, et un par drapeau d'orientation, de genre ou de lutte LGBT. Le petit drapeau du logo prend les couleurs choisies. Un bouton coupe l'animation des réglages modulés. Le choix vaut pour toutes les fenêtres RIP-ost du même hôte et reste d'une session à l'autre. C'est une préférence, enregistrée dans `~/.config/rip-ost/drapeau` (ou `$XDG_CONFIG_HOME/rip-ost/drapeau`), jamais dans un preset ni dans le projet. Si ce fichier est absent ou abîmé, le thème Antifa revient.

Limites connues :

- La source et la destination des liaisons, le mode de déformation, le type des filtres et la forme des LFO ne s'automatisent pas depuis l'hôte. Ils se règlent dans la fenêtre et sont gardés dans les projets et les presets.
- En CLAP, une modulation par note que l'hôte envoie sans identifiant de note s'applique à toutes les notes (limite de nice-plug 0.4.2).
- Changer la taille de la fenêtre ne signale pas à l'hôte que le projet est modifié (limite de nice-plug) : pense à enregistrer.
- Une grande fenêtre, enregistrée sur un grand écran, peut dépasser d'un écran plus petit.
- Les lecteurs d'écran ne voient pas les réglages : egui-baseview ne transmet pas encore les noms à AccessKit.
- Si l'hôte est lancé avec `EGL_PLATFORM=wayland`, l'ouverture de la fenêtre le fait planter ([baseview 386](https://github.com/RustAudio/baseview/issues/386)). Lance-le avec `env -u EGL_PLATFORM`.

## Modulation

Seize connexions relient chacune une source à un réglage, avec une quantité de -100 à 100 %. Elles se règlent dans la vue Modulation, depuis la barre du bas, ou dans la liste des paramètres de l'hôte (« Mod 1 Source », « Mod 1 Destination », « Mod 1 Quantité »). Seule la quantité s'automatise.

- Sources : enveloppes 1 à 3 (la première est le volume des oscillateurs), LFO 1 à 4, vélocité, aftertouch, molette, macros 1 à 4.
- Destinations : position de chaque oscillateur ; niveau, hauteur, coupure et résonance de chaque source. À 100 %, la hauteur bouge de 24 demi-tons et la coupure de 96.
- Un LFO repart à chaque note, ou suit la position du morceau si « Relance par note » est désactivé. La forme « Dessin » se trace dans les vues Voix et Modulation.

## Presets

La colonne « Général » choisit un preset, avec un sous-menu par catégorie, passe au précédent ou au suivant, et enregistre le son actuel (bouton « Enregistrer… »). Pour remplacer un preset du même nom, enregistre une seconde fois.

« Parcourir… » ouvre le navigateur : une recherche par nom ou catégorie, sans tenir compte des accents, et un filtre par origine ou par catégorie. Il reste ouvert quand tu charges un preset. Au clavier : flèches pour se déplacer, Entrée pour charger, Échap pour fermer.

La banque d'origine contient 72 sons : 36 rangés en basses, leads, nappes, plucks, percussions et effets, et 36 rangés par style (tekno, hardtek, frenchcore, acidcore, tribe et mentalcore). Les kicks se jouent dans le grave, vers le do 1 ou le do 2. Les lignes acides glissent d'une note à l'autre. La macro 1 change le timbre de chacun, et la molette, la vélocité ou la pression agissent sur certains.

Tes presets sont des fichiers `.ripost` dans `~/.local/share/rip-ost/presets` (ou `$XDG_DATA_HOME/rip-ost/presets`). Pour en ajouter un, copie-le dans ce dossier puis rouvre la liste. Pour en supprimer un, efface son fichier.

Un preset retient le nom de ses wavetables, pas leur contenu : pour partager un preset qui utilise tes propres fichiers WAV, joins-les.

Un preset téléchargé n'est pas digne de confiance : taille limitée à 8 Mio, valeurs non finies refusées, valeurs hors limites ramenées dans les limites, liens symboliques ignorés.

## Tester

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

La CI valide aussi les plugins compilés avec [clap-validator](https://github.com/free-audio/clap-validator) et [pluginval](https://github.com/Tracktion/pluginval), et cherche les failles connues des dépendances avec `cargo audit`.

Coût processeur du moteur à 16 voix, sans l'hôte ni l'interface :

```sh
cargo test --release cout -- --ignored --nocapture
```

Fuzzing des lecteurs de fichiers, une minute chacun, avec [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz). `RUSTC_BOOTSTRAP=1` évite d'installer Rust nightly :

```sh
mkdir -p fuzz/corpus/wav fuzz/corpus/preset
RUSTC_BOOTSTRAP=1 cargo fuzz run --target x86_64-unknown-linux-gnu wav fuzz/corpus/wav fuzz/seeds/wav -- -max_total_time=60 -max_len=16384
RUSTC_BOOTSTRAP=1 cargo fuzz run --target x86_64-unknown-linux-gnu preset fuzz/corpus/preset presets -- -max_total_time=60
```

## Préparer une archive

`scripts/archive.sh` compile les plugins pour le système courant et range l'archive et `SHA256SUMS` dans `target/dist/`, avec les licences des dépendances. Sous Windows, lance-le depuis Git Bash. Il faut [cargo-about](https://github.com/EmbarkStudios/cargo-about). La CI le lance à chaque passage et garde le résultat 14 jours (`archive-linux`, `archive-windows`, `archive-macos`). Rien n'est publié automatiquement.

Pour publier : change la version dans `Cargo.toml`, ajoute ses notes à `CHANGELOG.md`, fusionne `develop` dans `main`, puis pose le tag `v1.2.3` sur `main`. Si tous les contrôles passent, la CI prépare une release en brouillon avec les archives. Il reste à la relire et à la publier sur GitHub.

## Branches

Le développement se fait sur `develop` : chaque branche en part et y revient par une pull request. `main` ne reçoit que les releases.

## Code

| Fichier | Rôle |
|---|---|
| `src/dsp.rs` | Moteur audio (wavetable, voix, jeu des notes), sans dépendance directe au framework |
| `src/noise.rs` | Bruits et lecture des samples |
| `src/envelope.rs` | Enveloppe ADSR |
| `src/curves.rs` | Tracés de la vue Voix : filtre, sub, bruits |
| `src/file_dialog.rs` | Choix d'un fichier WAV avec le sélecteur du bureau, puis import |
| `src/filter.rs` | Filtre d'état variable stéréo |
| `src/wav.rs` | Lecture, contrôle et écriture des fichiers WAV, sans dépendance |
| `src/modulation/` | Sources, LFO, matrice et leurs paramètres |
| `src/banks.rs` | Banques de tables livrées avec le plugin, lues dans `wavetables/` |
| `src/wavetables.rs` | Dossiers personnels, préparation des tables et des samples, passage au thread audio |
| `src/wave_edit.rs` | Modèle de l'éditeur de wavetables, sans interface |
| `src/warp.rs` | Déformation des oscillateurs : sync, bend, FM |
| `src/params.rs` | Paramètres vus par l'hôte |
| `src/effects.rs` | Chaîne d'effets, sans dépendance au framework |
| `src/effects_params.rs` | Paramètres des effets |
| `src/ui/` | Fenêtre (egui) : un fichier par vue, contrôles communs et bouton rotatif |
| `src/browser.rs` | Barre de presets dans la fenêtre |
| `src/theme.rs` | Couleurs, thème courant et choix gardé dans `~/.config/rip-ost/drapeau` |
| `src/theme/flags.rs` | Les 40 thèmes. Couleurs des drapeaux LGBT reprises de [HyFetch](https://github.com/hykilpikonna/hyfetch), sous [MIT](src/theme/HYFETCH-LICENSE.md) |
| `src/factory.rs` | Liste des presets d'origine, et test qui les joue tous |
| `src/presets.rs` | Lecture, contrôle et enregistrement des presets |
| `fonts/` | Barlow Semi Condensed, de The Barlow Project Authors, sous [OFL 1.1](fonts/OFL.txt), et les formes du logo, dont le nom vient de Rubik Wet Paint, de The Rubik Filtered Project Authors, sous [OFL 1.1](fonts/OFL-Logo.txt) |
| `assets/` | Logo et icône. Règles d'usage : [CHARTE.md](CHARTE.md) |
| `presets/` | Presets d'origine, compilés dans le plugin |
| `src/lib.rs` | Lien entre l'hôte et le moteur, export CLAP et VST3 |
| `xtask/` | Commande `cargo xtask bundle` |
| `fuzz/` | Fuzzing des lecteurs de fichiers |

Quatre règles à garder :

- Dans `process`, ni allocation, ni verrou, ni accès disque.
- Ce que les projets enregistrent ne change plus : `id`, plages, `CLAP_ID` et `VST3_CLASS_ID`. Un test compare le code à `compat/1.0.txt`. Un réglage ajouté doit, par défaut, ne rien changer au son, et une liste s'allonge par la fin. En VST3, l'allonger décale son automation : une liste qui va grandir reste `non_automatable`.
- Un champ `#[persist]` vient d'un projet ou d'un preset : le code qui le lit doit borner et valider ce qu'il reçoit.
- Vital, Surge XT et Lemon Studio sont sous GPLv3 ou ultérieure, comme RIP-ost : reprendre leur code est permis, avec l'accord de Julien, en gardant le copyright et l'origine en tête du fichier.

## Licence

RIP-ost est un logiciel libre, sous [licence GNU GPL](LICENSE), version 3 ou, à ton choix, toute version ultérieure (`GPL-3.0-or-later`). Copyright (C) 2026 Julien Lachaux. Il est fourni sans aucune garantie.

- Tu peux l'utiliser, le modifier, le partager et le vendre. Si tu en distribues une version, modifiée ou non, donne aussi son code source sous la même licence.
- La musique que tu fais avec RIP-ost est à toi : la licence ne s'y applique pas.
- Le code publié ici sous licence MIT, avant le 30 décembre 2026, reste utilisable sous MIT.

Ce qui vient d'ailleurs garde sa licence : la police Barlow et celle du nom dans le logo sont sous OFL 1.1 ([Barlow](fonts/OFL.txt), [Rubik Wet Paint](fonts/OFL-Logo.txt)), les tables d'ondes sont [sous CC0](wavetables/README.md), les couleurs des drapeaux viennent de HyFetch, [sous MIT](src/theme/HYFETCH-LICENSE.md), et l'archive contient les licences des bibliothèques dans `LICENCES-TIERCES.txt`.
