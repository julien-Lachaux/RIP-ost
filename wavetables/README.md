# Banques de tables livrées

Les 54 tables de ce dossier sont compilées dans le plugin. Elles sont sous [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/deed.fr), donc dans le domaine public et compatibles avec la licence GPLv3 du dépôt.

| Dossier | Source | Contenu | Licence |
|---|---|---|---|
| `akwf/` | [AKWF-FREE](https://github.com/KristofferKarlAxelEkstrand/AKWF-FREE), de Kristoffer Ekstrand, commit `8de90bf94376670947369e69de0af6b9fbd19286` | 34 familles, 1843 ondes de 600 échantillons. Un fichier `x.wav` met bout à bout les fichiers de `AKWF/AKWF_x/`, par ordre de nom, sans autre modification. | `LICENSE.md` de la source |
| `waveedit/` | [WaveEdit Online](https://waveeditonline.com/), par la copie [smpldsnds/wavedit-online](https://github.com/smpldsnds/wavedit-online), commit `1a8d80f7a062f36eca212f92f24f2ca6329b88ff` | 20 banques de 64 trames de 256 échantillons, renommées, octets inchangés. | Le [manuel de WaveEdit](https://github.com/AndrewBelt/WaveEdit/blob/31d5fb27a5035a4dd8a810a357b9759993f5cdf0/doc/manual.html) dit que tout envoi place la banque sous CC0. |

Limite : les banques WaveEdit Online viennent de contributions en ligne, et rien ne prouve que chaque personne avait les droits sur ce qu'elle a envoyé. Les tables dont le nom évoque un synthé ou un produit du commerce (PPG, Fairlight, Prophet, Virus...) sont donc écartées.

Pour ajouter une table : un WAV PCM 16 bits mono avec un en-tête de 44 octets, 256 trames au plus, et une ligne dans `src/banks.rs`.
