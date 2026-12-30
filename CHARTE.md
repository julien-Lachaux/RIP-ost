# Charte graphique

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-sombre.svg">
  <img alt="RIP-ost" src="assets/logo-clair.svg" width="480">
</picture>

## Le nom et le logo

On écrit RIP-ost dans un texte. RIP-OST en capitales est réservé au logo. Le nom détourne la loi Ripost du 18 août 2026, qui fait de l'organisation d'une free party non déclarée ou interdite un délit. « OST » vient d'oscillateur.

Le signe reprend le double drapeau antifasciste. Le tissu rouge suit une onde sinus, le noir une dent de scie : on les distingue même sans couleur. Le nom vient de la police Rubik Wet Paint, et une rampe de dent de scie coupe chaque lettre. Il ne se retape pas : on part toujours des fichiers.

| Fichier | Usage |
|---|---|
| `assets/logo-clair.svg` | Logo sur un fond clair |
| `assets/logo-sombre.svg` | Logo sur un fond sombre |
| `assets/logo-slogan-clair.svg`, `assets/logo-slogan-sombre.svg` | Logo avec le slogan, à partir de 100 px de haut |
| `assets/icone.svg`, `assets/icone.png` | Signe seul : icône, avatar |
| `assets/logo-fenetre.svg` | Signe, nom et slogan, pour la fenêtre du plugin |
| `fonts/Logo.ttf` | Les huit formes de ce logo, lues par la fenêtre |

Le slogan est « Libre et mal élevé·e », avec le point médian. Il se dessine en tag sur deux lignes, souligné d'une flèche.

Règles :

- Le drapeau noir ne passe jamais en blanc : un drapeau blanc dit la reddition. Sur un fond sombre, le signe garde son disque blanc.
- Si le rouge a moins de 3:1 de contraste avec le fond, tout le logo passe en une couleur. C'est aussi la version pour la gravure et la sérigraphie.
- Signe seul : 20 px au moins. Logo avec le nom : 38 px au moins, sinon les coulures se bouchent.
- Marge libre autour : un quart de la hauteur du signe.
- Pas de déformation, d'ombre, de dégradé ni d'autre couleur. Seule exception : dans la fenêtre, le drapeau rouge prend les couleurs du drapeau choisi comme thème, avec un filet noir pour que ses bandes blanches se détachent du disque.
- Le disque blanc ne se pose jamais sur un fond rouge : l'ensemble rappelle le drapeau nazi.
- Pas de grand éclair blanc sur du rouge et du noir : il rappelle les runes nazies.

Après un changement de `assets/logo-fenetre.svg`, relance `scripts/police-logo.py` pour refaire `fonts/Logo.ttf`. Ses huit formes gardent leur ordre : disque, cercle, drapeau noir, drapeau rouge, haut du nom, bas du nom, slogan, point médian.

## Couleurs de la marque

| Couleur | Valeur | Usage |
|---|---|---|
| Rouge | `#D90D1E` | Drapeau rouge, bas du nom, titres sur blanc (5,2:1) |
| Noir | `#111111` | Drapeau noir, texte, fonds |
| Blanc | `#FFFFFF` | Disque, fonds, texte sur noir (18,8:1) ou sur rouge (5,2:1) |
| Rouge clair | `#FF4D4D` | Texte rouge sur noir (5,7:1), jamais dans le logo |

Elles servent au logo, au site et aux affiches. Dans la fenêtre, le thème Antifa les reprend.

## Couleurs de la fenêtre

Le fond reste noir. L'interface suit le thème choisi parmi 40 : Antifa, celui de départ, Anarchiste, Écologie, Féministe, Palestine, et un par drapeau LGBT. Une vue ne contient aucune couleur en dur : elle prend celles de `theme::current()`, dans `src/theme.rs`.

| Rôle | Champ | Usage |
|---|---|---|
| Fond, panneau, contrôle | `bg`, `pan`, `ctl` | Fenêtre, panneaux, boutons et menus |
| Contour | `edge`, `bd` | Neutre, ou aux couleurs du thème autour des réglages |
| Bouton rotatif | `cap`, `trk` | Capuchon, rail |
| Texte | `ink`, `mut_` | Texte, texte secondaire |
| Accent | `acc`, `onk`, `dim` | Élément choisi, texte posé dessus, version sombre |
| Néon | `lit` | Arcs, boutons de marche |
| Afficheur | `dsp`, `grid`, `line` | Fond, grille, trait |
| Bandes | `stripes`, `stripe(i, n)` | Tranches d'onde, barres de bruit |
| Drapeau | `shapes`, `flag()`, `flag_color()` | Carte du thème, drapeau du logo |

Un drapeau montré seul, dans le choix de thème ou sur le site, se pose sur un bordeaux très foncé (`#4A0914`) avec un filet clair : ses bandes noires restent visibles. Le signe du logo, lui, garde un fond noir.

Les bandes sont éclaircies quand le contraste l'exige ; le drapeau, lui, garde ses couleurs. Un nouveau thème doit passer les tests de `src/theme.rs`.

Le néon est fait de quatre traits superposés, sans flou : `controls::neon`. Son intensité suit la valeur du réglage. Il s'arrête exactement à la valeur, sans segments. Un bouton en marche a le contour et le symbole en néon, jamais un fond rempli.

## Typographie

Barlow Semi Condensed partout, sous [OFL 1.1](fonts/OFL.txt).

| Texte | Graisse | Taille |
|---|---|---|
| Titre | ExtraBold italique | 21 à 32 |
| Titre d'une partie | SemiBold | 15 |
| Texte, boutons, valeurs | Medium | 14 à 17 |
| Étiquette de bouton rotatif, aide | Medium | 13 |

## Mise en page

- La fenêtre se dessine pour 1440 × 810 et change de taille d'un bloc, de 1280 × 720 à 2880 × 1620.
- Logo de 226 × 80 en haut à gauche, macros à sa droite. Colonne « Général » de 124 à gauche, réglage en cours et sources de modulation en bas.
- Panneau : contour de 2, angles de 4.
- Bouton, onglet, menu : 32 de haut.

## Accessibilité

- La couleur ne porte jamais seule une information : un élément choisi inverse le fond et le texte, une erreur s'écrit en toutes lettres.
- Rien ne clignote plus de trois fois par seconde : une modulation rapide est lissée à l'écran. L'animation se coupe dans les réglages.
- Tout s'atteint à la touche Tab, avec un nom et un contour de focus de 2 points, à 3:1 au moins. Un test parcourt chaque vue.
- Un bouton sans texte a un nom accessible.

## Textes de l'interface

- En français, au tutoiement, sans jargon quand un mot courant existe.
- Toujours en écriture inclusive, dans l'interface comme dans les autres textes. D'abord un mot qui ne genre personne (« les gens », « tes tables ») ; sinon le point médian (« Bisexuel·le ») ou un mot qui réunit les deux formes (« teufereuses »). Les noms de réglages et d'objets ne changent pas.
- Un bouton dit ce qu'il fait : « Enregistrer… », « Importer un WAV ». Les points de suspension annoncent une étape de plus.
- Une erreur dit ce qui s'est passé et ce qu'on peut faire.
- Nombres à la française : virgule décimale, signe « − », espace avant l'unité (« −14,0 dB »).
