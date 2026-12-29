# Feuille de route

Chaque jalon donne un plugin jouable dans Lemon Studio. Vital sert de référence pour les fonctionnalités et l'interface, Surge XT pour le DSP.

## Jalon 0 : squelette (fait)

- [x] Projet Rust avec nice-plug, export VST3 et CLAP
- [x] Deux oscillateurs wavetable limités en bande, 16 voix, ADSR, pitch bend
- [x] Tests unitaires du moteur
- [x] CI : tests, clippy, clap-validator et pluginval
- [x] Essai à l'oreille dans Lemon Studio sur la machine de Julien

## Jalon 1 : un son utilisable

- [x] Filtre par voix (passe-bas, passe-bande, passe-haut) avec résonance et sa propre enveloppe
- [x] Unisson par oscillateur : nombre de voix, désaccord, largeur stéréo
- [x] Panoramique, phase de départ, sub et bruit
- [x] Troisième oscillateur, sub séparé, deux bruits avec samples, délai et enveloppe propres au sub et à chaque bruit
- [x] De un à six filtres partagés, au choix pour chaque source
- [x] Fondu court quand une voix est volée, pour supprimer le clic
- [x] Pédale de maintien, mode mono et glissando
- [x] Essai à l'oreille dans Lemon Studio, avec les 36 premiers presets

Terminé quand une basse, un lead et une nappe se jouent sans clic ni repliement audible.

## Jalon 2 : interface de la V1

La maquette validée par Julien le 29 décembre 2026 sert de modèle. Le moteur couvre déjà ses réglages. Reste l'existence d'une chaîne d'effets vide, à enregistrer.

Première fenêtre, à remplacer :

- [x] Choisir la bibliothèque graphique : egui
- [x] Réglages des sources, des filtres, des enveloppes et du jeu, onde des oscillateurs, tout au clavier

Base commune :

- [x] Fenêtre de 1280 × 820, redimensionnable, ouverte dans Lemon Studio sous KDE avec un écran à 120 %
- [ ] Passage de la fenêtre d'un écran à l'autre
- [ ] Taille de la fenêtre gardée avec le projet (en cours)
- [ ] Police de la maquette (en cours)
- [x] Boutons rotatifs : souris, clavier, saisie de la valeur, retour au défaut, part de la modulation visible
- [x] Couleurs prises dans un thème, jamais écrites en dur
- [x] En-tête : presets, choix de la vue, gain
- [x] Barre du bas : sources de modulation, quatre macros, réglage en cours

Vue Voix :

- [x] Trois oscillateurs : table, déformation, trames en perspective, réglages
- [x] Sub et deux bruits : forme ou sample, réglages, délai et enveloppe de volume
- [x] Filtres : ajout, suppression, courbe, filtre de chaque source

Vue Effets :

- [x] Chaînes : ajout, suppression, volume, chaîne de chaque source
- [x] Effets d'une chaîne : ajout, suppression, ordre, marche ou arrêt
- [x] Réglages et courbe de chaque effet

Vue Modulation :

- [x] Matrice des 16 connexions
- [x] Courbes des enveloppes, dessin des LFO, mode de jeu et glissando
- [x] Glisser une source sur un bouton, ou choisir la source puis tourner le bouton

Vue Tables :

- [x] Navigateur des banques, avec les tables de l'utilisateur, aperçus et licences
- [x] Éditeur : dessin, miniatures des trames, harmoniques, outils ; une table de banque retouchée devient une copie

Vue Réglages :

- [x] 12 thèmes, contraste vérifié pour chacun
- [x] Thème gardé d'une session à l'autre, hors du projet et des presets

Vérification finale :

- [x] Comparaison de chaque vue à la maquette
- [x] Parcours complet au clavier, vérifié par un test, et contraste dans les 12 thèmes
- [x] Coût processeur de la fenêtre ouverte : environ 1 ms de calcul par image, hors carte graphique, et 4 images par seconde au repos
- [ ] Coût de la fenêtre avec une vraie carte graphique
- [x] Essai dans Lemon Studio

Accessibilité, dès le premier écran : tous les réglages au clavier avec un focus visible, valeur saisissable au clavier, contraste d'au moins 4,5:1 pour le texte, aucune information portée par la couleur seule, noms exposés aux lecteurs d'écran si la bibliothèque le permet (AccessKit).

## Jalon 3 : modulation

- [x] Moteur : trois enveloppes, quatre LFO dessinables et synchronisables au tempo
- [x] Moteur : matrice de 16 connexions vers la position, le niveau et la hauteur des sources, la coupure et la résonance des filtres
- [x] Vélocité, aftertouch, molette et quatre macros comme sources
- [x] Modulation par note en CLAP : position, niveau, accord et macros
- [ ] Essai de la modulation par note dans un hôte CLAP qui la gère

## Jalon 4 : wavetables et presets

- [x] Import de wavetables WAV, dont le découpage en trames de 2048 échantillons utilisé par Serum
- [x] Banques de tables existantes, sous CC0 : AKWF-FREE et WaveEdit Online
- [x] Fuzzing des lecteurs de WAV et de presets avec `cargo-fuzz`
- [x] Modes de déformation : sync, bend, FM entre oscillateurs
- [x] Navigateur de presets : lecture, enregistrement, passage au suivant
- [x] Navigateur complet : recherche, filtres par origine et catégorie, sous-menus dans l'en-tête
- [x] Banque de presets d'origine : 36 sons, joués par un test
- [x] Écoute de la banque d'origine
- [x] Deuxième série : 36 sons de techno, hard tech, frenchcore, acidcore, tribe et mentalcore, joués par un test
- [x] Écoute de la deuxième série
- [ ] Retouche des kicks et des screeches avec l'effet Filtre
- [ ] Écoute des kicks et des screeches retouchés
- [x] Éditeur de wavetables : dessin, trames, normaliser, lisser, annulation, enregistrement en WAV
- [x] Outils de l'éditeur : 16 harmoniques réglables, Fondre de la première à la dernière trame, nouvelle table, annulation sur 50 étapes, écoute avant enregistrement

Sécurité : un preset ou un WAV téléchargé est une donnée non fiable. Taille et nombre de trames bornés avant toute allocation, valeurs non finies refusées, chemins limités au dossier de l'utilisateur, fuzzing des lecteurs avec `cargo-fuzz`. Lecture hors du thread audio.

## Jalon 5 : effets et version 1.0

- [x] Distorsion, chorus, delay, réverbération, égaliseur, compresseur
- [x] Filtre dans les chaînes d'effets, à placer après une distorsion, coupure modulable
- [x] Huit chaînes d'effets parallèles avec leur volume, huit exemplaires de chaque effet, ordre libre
- [x] Chaîne d'effets au choix pour chaque source
- [x] Delay synchronisé au tempo
- [x] Coût processeur mesuré à 16 voix, trois oscillateurs et unisson de 8 : 18 % d'un cœur de serveur à 2,3 GHz, sans SIMD
- [x] `cargo audit` en CI, archive Linux préparée avec ses sommes de contrôle
- [ ] Archive Linux publiée

## Après la V1

- [ ] Envoi d'une chaîne d'effets dans une autre
- [ ] Lecteurs d'écran : egui-baseview 0.9 ne leur transmet rien, il faut le modifier. Les noms des réglages sont prêts

Idées, rien n'est décidé :

- Saturations plus dures
- LFO aléatoire
- Séquenceur acide
- Déformation d'onde modulable

## Machine physique

- [ ] Spécification, en cours : deux exemplaires, un Raspberry Pi et 64 commandes, choisis par Julien. Le modèle Pi 5 est une proposition

## Décisions prises

| Sujet | Choix | Raison |
|---|---|---|
| Framework | nice-plug 0.4 | nih-plug, utilisé par Lemon Trio, n'est plus qu'en maintenance. nice-plug en est la suite et garde une API proche, mais se dit encore expérimental |
| Structure | `lib.rs`, `params.rs`, `dsp.rs` comme Lemon Trio | Même découpage, code réécrit : Lemon Trio est sous GPLv3, ce dépôt sous MIT |
| Interface | egui, par nice-plug-egui | Adaptateur officiel de nice-plug, curseurs utilisables au clavier. Une première fenêtre simple passe avant le jalon 1, à la demande de Julien |

## À trancher

- Rester en MIT, ou passer en GPLv3 pour pouvoir reprendre du code de Vital ou de Surge XT.
