# Feuille de route

Chaque jalon donne un plugin jouable dans Lemon Studio. Vital sert de référence pour les fonctionnalités et l'interface, Surge XT pour le DSP.

## Jalon 0 : squelette (fait)

- [x] Projet Rust avec nice-plug, export VST3 et CLAP
- [x] Deux oscillateurs wavetable limités en bande, 16 voix, ADSR, pitch bend
- [x] Tests unitaires du moteur
- [x] CI : tests, clippy, clap-validator et pluginval
- [ ] Essai à l'oreille dans Lemon Studio sur la machine de Julien

## Jalon 1 : un son utilisable

- [x] Filtre par voix (passe-bas, passe-bande, passe-haut) avec résonance et sa propre enveloppe
- [x] Unisson par oscillateur : nombre de voix, désaccord, largeur stéréo
- [x] Panoramique, phase de départ, sub et bruit
- [x] Troisième oscillateur, sub séparé, deux bruits avec samples, un filtre par source, délai et enveloppe du sub et des bruits
- [x] De un à six filtres partagés, au choix pour chaque source
- [x] Fondu court quand une voix est volée, pour supprimer le clic
- [x] Pédale de maintien, mode mono et glissando
- [ ] Essai à l'oreille d'une basse, d'un lead et d'une nappe dans Lemon Studio

Terminé quand une basse, un lead et une nappe se jouent sans clic ni repliement audible.

## Jalon 2 : interface

- [x] Choisir la bibliothèque graphique : egui
- [x] Première fenêtre : réglages des deux oscillateurs, de l'enveloppe et du gain
- [x] Affichage de l'onde des oscillateurs
- [ ] Affichage de la courbe d'enveloppe et du filtre
- [ ] Fenêtre redimensionnable, testée sous KDE Wayland (via XWayland) et X11

Accessibilité, dès le premier écran : tous les réglages au clavier avec un focus visible, valeur saisissable au clavier, contraste d'au moins 4,5:1 pour le texte, aucune information portée par la couleur seule, noms exposés aux lecteurs d'écran si la bibliothèque le permet (AccessKit).

## Jalon 3 : modulation

- [x] Moteur : trois enveloppes, quatre LFO dessinables et synchronisables au tempo
- [x] Moteur : matrice de 16 connexions vers la position, le niveau et la hauteur, la coupure et la résonance de chaque source
- [x] Vélocité, aftertouch, molette et quatre macros comme sources
- [x] Modulation par note en CLAP : position, niveau, accord et macros
- [ ] Essai de la modulation par note dans un hôte CLAP qui la gère
- [ ] Interface : dessin des LFO, matrice, glisser-déposer d'une source sur un réglage comme dans Vital

## Jalon 4 : wavetables et presets

- [x] Import de wavetables WAV, dont le découpage en trames de 2048 échantillons utilisé par Serum
- [x] Banques de tables existantes, sous CC0 : AKWF-FREE et WaveEdit Online
- [x] Fuzzing du lecteur WAV avec `cargo-fuzz`
- [x] Modes de déformation (sync, bend, FM entre oscillateurs)
- [x] Navigateur de presets : lecture, enregistrement, passage au suivant
- [ ] Banque d'origine, une fois le routage des effets fusionné
- [x] Éditeur de wavetables : dessin, trames, annulation, enregistrement en WAV
- [ ] Éditeur de wavetables : harmoniques, écoute avant enregistrement

Sécurité : un preset ou un WAV téléchargé est une donnée non fiable. Taille et nombre de trames bornés avant toute allocation, valeurs non finies refusées, chemins limités au dossier de l'utilisateur, fuzzing des lecteurs avec `cargo-fuzz`. Lecture hors du thread audio.

## Jalon 5 : effets et version 1.0

- [x] Distorsion, chorus, delay, réverbération, égaliseur, compresseur
- [ ] Réglages des effets dans la fenêtre du plugin
- [ ] Delay synchronisé au tempo
- [ ] Mesure du coût processeur à 16 voix avec unisson, SIMD si la mesure le justifie
- [x] `cargo audit` en CI, archive Linux préparée avec ses sommes de contrôle
- [ ] Archive Linux publiée

## Décisions prises

| Sujet | Choix | Raison |
|---|---|---|
| Framework | nice-plug 0.4 | nih-plug, utilisé par Lemon Trio, n'est plus qu'en maintenance. nice-plug en est la suite et garde une API proche, mais se dit encore expérimental |
| Structure | `lib.rs`, `params.rs`, `dsp.rs` comme Lemon Trio | Même découpage, code réécrit : Lemon Trio est sous GPLv3, ce dépôt sous MIT |
| Interface | egui, par nice-plug-egui | Adaptateur officiel de nice-plug, curseurs utilisables au clavier. Une première fenêtre simple passe avant le jalon 1, à la demande de Julien |

## À trancher

- Rester en MIT, ou passer en GPLv3 pour pouvoir reprendre du code de Vital ou de Surge XT.
