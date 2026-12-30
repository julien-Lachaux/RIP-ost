#!/usr/bin/env python3
"""Redessine la façade de sono du site, dans docs/index.html : quatre compounds 21 pouces couchés, évents au centre,
un punch lorrain en deux moitiés et deux Turbosound THL-811. Une unité vaut 5 mm. Cotes de la THL-811 : 574 x 574 mm,
fiche du fabricant. Les dessins du compound et du punch lorrain sont une interprétation, sans plan sous les yeux."""
import re

NOIR, BLANC, ROUGE = '#111', '#fff', '#d90d1e'


def poly(points, fill, trait=None, e=2):
    bord = f' stroke="{trait}" stroke-width="{e}" stroke-linejoin="round"' if trait else ''
    return f'<path fill="{fill}"{bord} d="M' + 'L'.join(f'{x:g} {y:g}' for x, y in points) + 'z"/>'


def rect(x, y, l, h, fill, trait=None, e=2, r=0):
    bord = f' stroke="{trait}" stroke-width="{e}"' if trait else ''
    return f'<rect x="{x:g}" y="{y:g}" width="{l:g}" height="{h:g}"' + (f' rx="{r}"' if r else '') + f' fill="{fill}"{bord}/>'


def cone(x, y, r):
    """Haut-parleur : la membrane rouge bouge quand le son part."""
    return (f'<circle cx="{x}" cy="{y}" r="{r}" fill="{NOIR}" stroke="{BLANC}" stroke-width="2.5"/>'
            f'<g class="cone"><circle cx="{x}" cy="{y}" r="{r*.84:.1f}" fill="{ROUGE}"/>'
            f'<circle cx="{x}" cy="{y}" r="{r*.66:.1f}" fill="none" stroke="{NOIR}" stroke-width="1.5"/>'
            f'<circle cx="{x}" cy="{y}" r="{r*.34:.1f}" fill="{NOIR}"/>'
            f'<path d="M{x-r*.2:.1f} {y-r*.08:.1f}A{r*.22:.1f} {r*.22:.1f} 0 0 1 {x:.1f} {y-r*.22:.1f}" fill="none" stroke="{BLANC}" stroke-width="2" stroke-linecap="round"/></g>')


def caisse(l, h):
    o = rect(1, 1, l - 2, h - 2, NOIR, BLANC, 2, 3)
    for x, y in ((6, 6), (l - 6, 6), (6, h - 6), (l - 6, h - 6)):
        o += f'<circle cx="{x}" cy="{y}" r="1.6" fill="{BLANC}"/>'
    return o


def compound():
    """Couché : bouche à gauche, évent à droite. Renforts en crocs, pointés vers le 21 pouces."""
    o = caisse(220, 120) + rect(11, 11, 146, 98, '#000', BLANC, 2)
    o += ''.join(f'<path stroke="{BLANC}" stroke-width="1.5" d="M{a} {b}L{c} {d}"/>' for a, b, c, d in ((11, 11, 34, 26), (157, 11, 134, 26), (11, 109, 34, 94), (157, 109, 134, 94)))
    o += cone(84, 60, 46)
    for m in (1, -1):
        y = lambda v: 60 - m * (60 - v)
        o += poly([(36, y(11)), (62, y(11)), (71, y(40)), (52, y(24))], NOIR, BLANC)
        o += poly([(132, y(11)), (106, y(11)), (97, y(40)), (116, y(24))], NOIR, BLANC)
        o += poly([(72, y(11)), (96, y(11)), (84, y(33))], NOIR, BLANC)
    o += poly([(11, 50), (45, 60), (11, 70)], NOIR, BLANC) + poly([(157, 50), (123, 60), (157, 70)], NOIR, BLANC)
    # Évent, avec sa profondeur et deux renforts en lame.
    o += rect(165, 11, 44, 98, '#000', BLANC, 2) + rect(173, 21, 28, 78, 'none', '#777', 1.5)
    o += ''.join(f'<path stroke="#777" stroke-width="1.5" d="M{a} {b}L{c} {d}"/>' for a, b, c, d in ((165, 11, 173, 21), (209, 11, 201, 21), (165, 109, 173, 99), (209, 109, 201, 99)))
    return o + poly([(165, 34), (187, 40), (209, 34), (209, 41), (187, 50), (165, 41)], ROUGE, BLANC, 1.5)


def punch():
    """Une moitié : pavillon évasé, 15 pouces au fond, ogive au milieu."""
    o = caisse(114, 120) + rect(10, 11, 94, 98, '#000', BLANC, 2)
    for i, (a, b) in enumerate(((7, 5), (13, 9.5))):
        o += rect(10 + a, 11 + b, 94 - 2 * a, 98 - 2 * b, 'none', ('#777', '#aaa')[i], 1.5)
    o += cone(57, 60, 37)
    o += poly([(57, 11), (66, 34), (61, 60), (66, 86), (57, 109), (48, 86), (53, 60), (48, 34)], NOIR, BLANC)
    for m in (1, -1):
        x = lambda v: 57 - m * (57 - v)
        o += poly([(x(10), 11), (x(32), 11), (x(23), 26), (x(10), 34)], NOIR, BLANC) + poly([(x(10), 109), (x(32), 109), (x(23), 94), (x(10), 86)], NOIR, BLANC)
    return o


def aigu():
    o = rect(1, 1, 112, 42, NOIR, BLANC, 2, 3) + poly([(9, 7), (105, 7), (105, 37), (9, 37)], '#000', BLANC)
    return o + ''.join(f'<path stroke="{BLANC}" stroke-width="1.5" d="M{a} {b}L{c} {d}"/>' for a, b, c, d in ((9, 7, 48, 17), (105, 7, 66, 17), (9, 37, 48, 27), (105, 37, 66, 27))) + f'<g class="cone">{rect(48, 17, 18, 10, ROUGE, BLANC, 1.5)}</g>'


def medium():
    """TurboMid : pavillon carré, ogive au centre."""
    o = rect(1, 1, 112, 68, NOIR, BLANC, 2, 3) + rect(9, 7, 96, 56, '#000', BLANC, 2)
    o += ''.join(f'<path stroke="{BLANC}" stroke-width="1.5" d="M{a} {b}L{c} {d}"/>' for a, b, c, d in ((9, 7, 34, 17), (105, 7, 80, 17), (9, 63, 34, 53), (105, 63, 80, 53)))
    o += f'<circle cx="57" cy="35" r="25" fill="{NOIR}" stroke="{BLANC}" stroke-width="2.5"/><g class="cone"><circle cx="57" cy="35" r="20.5" fill="{ROUGE}"/><circle cx="57" cy="35" r="11" fill="{NOIR}" stroke="{BLANC}" stroke-width="2"/><circle cx="57" cy="35" r="3" fill="{BLANC}"/></g>'
    return o


# Son, nom, dessin, retourné, x, y, largeur, hauteur : de haut en bas, dans l'ordre du clavier.
PIECES = [
    ('charley', 'Charley', aigu, 0, 104, 0, 114, 44), ('sirene', 'Sirène', aigu, 0, 222, 0, 114, 44),
    ('lead', 'Lead', medium, 0, 104, 44, 114, 70), ('accord', 'Accord', medium, 0, 222, 44, 114, 70),
    ('kick', 'Kick', punch, 0, 106, 117, 114, 120), ('caisse', 'Caisse', punch, 0, 220, 117, 114, 120),
    ('acid', 'Acid', compound, 0, 0, 240, 220, 120), ('impact', 'Impact', compound, 1, 220, 240, 220, 120),
    ('basse', 'Basse', compound, 0, 0, 360, 220, 120), ('grondement', 'Sub', compound, 1, 220, 360, 220, 120),
]
L, H = 440, 480

lignes = []
for son, nom, dessin, retourne, x, y, l, h in PIECES:
    corps = dessin()
    if retourne:
        corps = f'<g transform="matrix(-1 0 0 1 {l} 0)">{corps}</g>'
    lignes.append(f'          <button type="button" class="hp hp-{son}" data-son="{son}"><svg viewBox="0 0 {l} {h}" aria-hidden="true">{corps}</svg><span>{nom}</span></button>')
css = '\n'.join(f'.hp-{s} {{ left: {x/L*100:.2f}%; top: {y/H*100:.2f}%; width: {l/L*100:.2f}% }}' for s, _, _, _, x, y, l, h in PIECES)

page = open('docs/index.html').read()
page, n = re.subn(r'(<!-- facade -->\n).*?( *<!-- /facade -->)', lambda m: m[1] + '\n'.join(lignes) + '\n' + m[2], page, flags=re.S)
assert n == 1
open('docs/index.html', 'w').write(page)
style = open('docs/site.css').read()
style, n = re.subn(r'(/\* facade \*/\n).*?(/\* fin facade \*/)', lambda m: m[1] + css + '\n' + m[2], style, flags=re.S)
assert n == 1
open('docs/site.css', 'w').write(style)
