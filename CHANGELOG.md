# Notes de version

## 1.0.0 (30 décembre 2026)

Première version de RIP-ost, synthétiseur wavetable en VST3 et CLAP. Elle est libre, sous licence GPLv3.

**Le son**

- Trois oscillateurs wavetable avec déformation (sync, bend, FM) et unisson jusqu'à 8, un sub et deux bruits qui lisent aussi des samples.
- 54 tables d'ondes, import de fichiers WAV et éditeur de tables.
- De un à six filtres, au choix pour chaque source.
- Huit chaînes d'effets en parallèle : distorsion, filtre, chorus, delay calé sur le tempo, réverbération, égaliseur, compresseur.
- Trois enveloppes, quatre LFO à dessiner et quatre macros, reliés aux réglages par 16 liaisons. Modulation par note en CLAP.
- 72 presets, dont la moitié en tekno, hardtek, frenchcore, acidcore, tribe et mentalcore.

**La fenêtre**

- Cinq vues : Voix, Tables, Effets, Modulation, Réglages. 40 thèmes : Antifa, Anarchiste, Écologie, Féministe, Palestine et un par drapeau LGBT. Taille de 1280 × 720 à 2880 × 1620.
- Les réglages modulés bougent avec la note. L'animation se coupe dans les réglages.
- Tout s'utilise au clavier, avec un focus visible et des textes contrastés.

**Les systèmes**

- Linux en x86-64 avec glibc 2.39 ou plus récente (Fedora 40, Ubuntu 24.04), Windows 10 ou 11 en x86-64, macOS sur processeurs Apple et Intel.
- Sous Windows et macOS, le plugin passe les tests et les validateurs, mais n'a pas encore été essayé dans un vrai logiciel de musique.
- Il n'est ni signé sous Windows, ni notarisé par Apple : voir l'installation dans le README.
- Pas de version Audio Unit, donc pas de Logic Pro ni de GarageBand. Pas de version native pour Windows sur ARM.

**Limites connues**

- La source et la destination des liaisons, le mode de déformation, le type des filtres et la forme des LFO ne s'automatisent pas depuis l'hôte. Ils se règlent dans la fenêtre et sont gardés dans les projets et les presets. Ces listes vont s'allonger dans les prochaines versions, et cela aurait décalé l'automation des projets existants.
- En CLAP, une modulation par note que l'hôte envoie sans identifiant de note s'applique à toutes les notes (limite de nice-plug 0.4.2).
- Si l'hôte n'envoie pas de tempo, le delay et les LFO calés dessus suivent 120 BPM.
- Les lecteurs d'écran ne voient pas encore les réglages.
- Le projet garde le nom de tes fichiers WAV, pas leur contenu : copie-les aussi pour l'ouvrir ailleurs.
- Changer seulement une table, un sample ou la taille de la fenêtre ne signale pas à l'hôte que le projet est modifié : pense à enregistrer.

Les projets et les presets enregistrés avec la 1.0 s'ouvriront à l'identique dans les versions suivantes.
