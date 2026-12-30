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
| `assets/icone.svg`, `assets/icone.png` | Signe seul : icône, avatar |
| `fonts/Logo.ttf` | Les six formes du logo, pour la fenêtre du plugin |

Règles :

- Le drapeau noir ne passe jamais en blanc : un drapeau blanc dit la reddition. Sur un fond sombre, le signe garde son disque blanc.
- Si le rouge a moins de 3:1 de contraste avec le fond, tout le logo passe en une couleur. C'est aussi la version pour la gravure et la sérigraphie.
- Signe seul : 20 px au moins. Logo avec le nom : 38 px au moins, sinon les coulures se bouchent.
- Marge libre autour : un quart de la hauteur du signe.
- Pas de déformation, d'ombre, de dégradé ni d'autre couleur.
- Pas de grand éclair blanc sur du rouge et du noir : il rappelle les runes nazies.

Après un changement de `assets/logo-clair.svg`, relance `scripts/police-logo.py` pour refaire `fonts/Logo.ttf`. Ses six formes gardent leur ordre : disque, cercle, drapeau noir, drapeau rouge, haut du nom, bas du nom.

## Couleurs de la marque

| Couleur | Valeur | Usage |
|---|---|---|
| Rouge | `#D90D1E` | Drapeau rouge, bas du nom, titres sur blanc (5,2:1) |
| Noir | `#111111` | Drapeau noir, texte, fonds |
| Blanc | `#FFFFFF` | Disque, fonds, texte sur noir (18,8:1) ou sur rouge (5,2:1) |
| Rouge clair | `#FF4D4D` | Texte rouge sur noir (5,7:1), jamais dans le logo |

Elles servent au logo, au site et aux affiches. Dans la fenêtre, le rouge de la marque reste dans le logo : ailleurs, il se confondrait avec l'oscillateur 1.

## Couleurs de la fenêtre

L'interface suit le thème choisi parmi les douze. Une vue ne contient aucune couleur en dur : elle prend celles de `theme::current()`, dans `src/theme.rs`.

| Rôle | Champ | Usage |
|---|---|---|
| Fond | `bg` | Fenêtre, champs de saisie |
| Panneau | `pan` | Panneaux, barre du bas |
| Contrôle | `ctl` | Boutons, menus |
| Bouton rotatif | `cap`, `trk` | Capuchon, piste vide |
| Texte | `ink`, `mut_` | Texte, texte secondaire |
| Oscillateurs | `a`, `b`, `c` | Titre, arcs et courbes des oscillateurs 1, 2 et 3 |
| Modulation | `modulation`, `on_mod` | Arc extérieur, liaisons, et le texte posé dessus |
| Afficheur | `dsp`, `grid`, `line`, `da`, `db`, `dc` | Fond, grille, trait, courbes des oscillateurs |
| Logo | `logo()` | Les six formes du logo |

Une couleur garde le même rôle dans toutes les vues. Un nouveau thème doit passer les tests de `src/theme.rs` : 4,5:1 pour chaque texte, 3:1 pour le logo.

## Typographie

Barlow Semi Condensed partout, sous [OFL 1.1](fonts/OFL.txt).

| Texte | Graisse | Taille |
|---|---|---|
| Titre de panneau | SemiBold | 19 |
| Titre d'une partie | SemiBold | 15 |
| Texte, boutons, valeurs | Medium | 14 |
| Étiquette de bouton rotatif, aide | Medium | 13 |

## Mise en page

- La fenêtre se dessine pour 1280 × 820 et grandit d'un bloc, de 60 à 200 %.
- En-tête de 56, barre du bas de 154, marge de 16 sur les côtés, 12 entre les panneaux.
- Panneau : rayon de 8, marge intérieure de 12.
- Bouton, onglet, menu : 32 de haut.
- Logo : 38 de haut, à gauche de l'en-tête.

## Accessibilité

- La couleur ne porte jamais seule une information : un élément choisi inverse le fond et le texte, une erreur s'écrit en toutes lettres.
- Tout s'atteint à la touche Tab, avec un nom et un contour de focus de 2 points, à 3:1 au moins. Un test parcourt chaque vue.
- Un bouton sans texte a un nom accessible.

## Textes de l'interface

- En français, au tutoiement, sans jargon quand un mot courant existe.
- Un bouton dit ce qu'il fait : « Enregistrer… », « Importer un WAV ». Les points de suspension annoncent une étape de plus.
- Une erreur dit ce qui s'est passé et ce qu'on peut faire.
- Nombres à la française : virgule décimale, signe « − », espace avant l'unité (« −14,0 dB »).
