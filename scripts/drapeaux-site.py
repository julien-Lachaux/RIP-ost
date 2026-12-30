#!/usr/bin/env python3
"""Réécrit la liste des drapeaux du site, dans docs/index.html, depuis les thèmes du plugin (src/theme/flags.rs, ou le
fichier donné en argument)."""
import re
import sys

source = open(sys.argv[1] if len(sys.argv) > 1 else 'src/theme/flags.rs').read()
signe = re.findall(r'<path[^>]*/>', open('docs/img/signe.svg').read())
signe = ''.join(re.sub('fill="#d90d1e"', 'fill="currentColor"', p) for p in signe)
nombre = lambda v: f'{float(v):g}'
lignes = []
for bloc in re.split(r'\n    theme\(\n', source)[1:]:
    cle, nom = re.findall(r'"([^"]+)"', bloc)[:2]
    formes = re.findall(r'(Band|Ring|Cut)\((.*?),\s*0x(\w+),?\s*\)', bloc, re.S)
    dessin = ''
    for genre, valeurs, couleur in formes:
        n = [nombre(v) for v in re.findall(r'[\d.]+', valeurs)]
        if genre == 'Band':
            dessin += f'<path fill="#{couleur}" d="M0 {n[0]}H96V{n[1]}H0z"/>'
        elif genre == 'Ring':
            dessin += f'<circle cx="{n[0]}" cy="{n[1]}" r="{n[2]}" fill="none" stroke="#{couleur}" stroke-width="{n[3]}"/>'
        else:
            dessin += f'<path fill="#{couleur}" d="M' + 'L'.join(' '.join(p) for p in zip(n[::2], n[1::2])) + 'z"/>'
    # Comme dans le plugin : une seule couleur, c'est le signe du logo avec son drapeau dans cette couleur.
    if len(formes) < 2:
        defs = '' if lignes else f'<defs><g id="signe">{signe}</g></defs>'
        dessin = f'{defs}<path fill="#111" d="M0 0H96V60H0z"/><use href="#signe" transform="translate(21 3) scale(.10547)" color="#{formes[0][2] if formes else "d90d1e"}"/>'
    choisi = ' checked' if cle == 'trans' else ''
    lignes.append(f'          <label title="{nom}"><input type="radio" name="theme" value="{cle}"{choisi}><svg viewBox="0 0 96 60" aria-hidden="true">{dessin}</svg><span class="cache">{nom}</span></label>')
assert len(lignes) == 40, len(lignes)
page, n = re.subn(r'(<!-- drapeaux -->\n).*?( *<!-- /drapeaux -->)', lambda m: m[1] + '\n'.join(lignes) + '\n' + m[2], open('docs/index.html').read(), flags=re.S)
assert n == 1
open('docs/index.html', 'w').write(page)
print(' '.join(re.findall(r'value="([^"]+)"', '\n'.join(lignes))))
