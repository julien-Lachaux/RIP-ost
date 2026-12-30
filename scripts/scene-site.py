"""Dessine les foules au pochoir (docs/img/scene-*.svg et danse-*.svg). Relancer après une retouche : python3 scripts/scene-site.py"""
import re
from math import cos, sin, pi, hypot, atan2, radians
from pathlib import Path

IMG = Path(__file__).parent.parent / 'docs/img'
NOIR, SANG, BLANC, ROUGE = '#111111', '#8c0813', '#ffffff', '#d90d1e'
SOL = 660


def n(v):
    return f'{v:.1f}'.rstrip('0').rstrip('.')


def poly(pts, c):
    return f'<path fill="{c}" d="M' + 'L'.join(f'{n(x)} {n(y)}' for x, y in pts) + 'z"/>'


def trait(pts, c, w):
    return (f'<path fill="none" stroke="{c}" stroke-width="{n(w)}" stroke-linecap="round" stroke-linejoin="round" d="M'
            + 'L'.join(f'{n(x)} {n(y)}' for x, y in pts) + '"/>')


def rond(x, y, r, c):
    return f'<circle cx="{n(x)}" cy="{n(y)}" r="{n(r)}" fill="{c}"/>'


def membre(p, q, r1, r2, c):
    """Membre effilé : deux disques et le trapèze qui les relie."""
    a = atan2(q[1] - p[1], q[0] - p[0]) + pi / 2
    dx, dy = cos(a), sin(a)
    return rond(*p, r1, c) + rond(*q, r2, c) + poly([(p[0] + dx * r1, p[1] + dy * r1), (q[0] + dx * r2, q[1] + dy * r2),
                                                    (q[0] - dx * r2, q[1] - dy * r2), (p[0] - dx * r1, p[1] - dy * r1)], c)


def bout(p, angle, longueur):
    """Angle en degrés : 0 vers l'avant, 90 vers le haut."""
    a = radians(angle)
    return p[0] + cos(a) * longueur, p[1] - sin(a) * longueur


def perso(x, s=1.0, penche=8, bras=((60, 80), (-60, 10)), jambes=((-70, -95), (-115, -100)), tete='capuche', c=NOIR, tient=None, y=SOL, foulard=False):
    """Silhouette tournée vers la droite, sans visage. Coordonnées locales : pieds à 0, 230 de haut."""
    hanche = (0, -112)
    cou = bout(hanche, 90 - penche, 74)
    crane = bout(cou, 90 - penche * 1.4, 27)
    epaule = bout(hanche, 90 - penche, 64)
    o = []
    clair = c == NOIR
    # bras arrière
    def bras_(angles, dec):
        e = (epaule[0] + dec, epaule[1])
        coude = bout(e, angles[0], 36)
        main = bout(coude, angles[1], 36)
        o.append(membre(e, coude, 12, 9.5, c) + membre(coude, main, 9.5, 7, c) + rond(*main, 9, c))
        return e, coude, main
    _, _, main2 = bras_(bras[1], -6)
    for a, b in jambes:
        genou = bout(hanche, a, 56)
        pied = bout(genou, b, 54)
        o.append(membre(hanche, genou, 17, 12, c) + membre(genou, pied, 12, 8.5, c))
        o.append(poly([(pied[0] - 10, pied[1] - 8), (pied[0] + 9, pied[1] - 8), (pied[0] + 24, pied[1] + 3), (pied[0] + 24, pied[1] + 9), (pied[0] - 11, pied[1] + 9)], c))
        if clair:
            o.append(trait([(pied[0] - 8, pied[1] + 5), (pied[0] + 21, pied[1] + 5)], BLANC, 2))
            o.append(trait([(genou[0] + 5, genou[1] - 5), (genou[0] + 8, genou[1] + 9)], BLANC, 2.2))
    # buste
    o.append(membre(hanche, epaule, 19, 23, c))
    o.append(poly([(hanche[0] - 23, hanche[1] + 14), (hanche[0] + 20, hanche[1] + 14), (epaule[0] + 24, epaule[1]), (epaule[0] - 23, epaule[1])], c))
    # tête
    hx, hy = crane
    o.append(membre(cou, crane, 11, 13, c) + f'<ellipse cx="{n(hx)}" cy="{n(hy)}" rx="16" ry="19" fill="{c}"/>')
    if tete == 'capuche':
        o.append(f'<path fill="{c}" d="M{n(hx+13)} {n(hy-21)}C{n(hx-14)} {n(hy-34)} {n(hx-30)} {n(hy-8)} {n(hx-27)} {n(hy+22)}L{n(hx+8)} {n(hy+26)}z"/>')
        if clair:
            o.append(f'<path fill="none" stroke="{BLANC}" stroke-width="2.4" stroke-linecap="round" d="M{n(hx+10)} {n(hy-19)}C{n(hx-4)} {n(hy-8)} {n(hx-3)} {n(hy+10)} {n(hx+5)} {n(hy+21)}"/>')
    elif tete == 'bob':
        o.append(poly([(hx - 15, hy - 22), (hx + 14, hy - 22), (hx + 18, hy - 8), (hx + 28, hy + 1), (hx - 27, hy + 1), (hx - 18, hy - 8)], c))
        if clair:
            o.append(trait([(hx - 16, hy - 8), (hx + 17, hy - 8)], BLANC, 2.6))
    elif tete == 'casquette':
        o.append(poly([(hx - 18, hy - 6), (hx - 14, hy - 20), (hx + 4, hy - 24), (hx + 17, hy - 15), (hx + 19, hy - 9), (hx + 36, hy - 6), (hx + 36, hy - 2)], c))
        if clair:
            o.append(trait([(hx - 14, hy - 5), (hx + 33, hy - 4)], BLANC, 2.2))
    elif tete == 'locks':
        for i, (dx, dy) in enumerate([(-34, -14), (-40, 2), (-38, 18), (-33, 34), (-24, 44)]):
            o.append(membre((hx - 8, hy - 8 + i * 3), (hx + dx, hy + dy), 6, 4, c))
        if clair:
            o.append(trait([(hx - 13, hy - 14), (hx + 13, hy - 12)], BLANC, 2.6))
    elif tete == 'crete':
        o.append(poly([(hx - 20, hy + 2), (hx - 34, hy - 12), (hx - 20, hy - 14), (hx - 26, hy - 32), (hx - 8, hy - 24), (hx - 6, hy - 44), (hx + 6, hy - 26), (hx + 17, hy - 38), (hx + 13, hy - 8)], c))
    elif tete == 'chignon':
        o.append(rond(hx - 14, hy - 22, 10, c))
        if clair:
            o.append(trait([(hx - 14, hy - 10), (hx - 5, hy - 17)], BLANC, 2.4))
    if tete == 'keffieh':
        # Tissu sur la tête, noué par deux cordons, qui retombe dans le dos
        o.append(tissu(f'M{n(hx+15)} {n(hy-14)}C{n(hx+8)} {n(hy-30)} {n(hx-14)} {n(hy-30)} {n(hx-22)} {n(hy-12)}C{n(hx-30)} {n(hy+8)} {n(hx-34)} {n(hy+30)} {n(hx-42)} {n(hy+56)}L{n(hx-14)} {n(hy+62)}L{n(hx+8)} {n(hy+38)}C{n(hx-2)} {n(hy+22)} {n(hx-1)} {n(hy+2)} {n(hx+15)} {n(hy-14)}z'))
        o.append(trait([(hx - 22, hy - 9), (hx - 6, hy - 17), (hx + 14, hy - 17)], NOIR, 5))
    if foulard:
        cx, y0 = cou
        o.append(tissu(f'M{n(cx-22)} {n(y0+2)}L{n(cx+20)} {n(y0-6)}Q{n(cx+30)} {n(y0+4)} {n(cx+25)} {n(y0+14)}L{n(cx+12)} {n(y0+62)}L{n(cx-20)} {n(y0+22)}Q{n(cx-28)} {n(y0+12)} {n(cx-22)} {n(y0+2)}z'))
        o.append(trait([(cx - 20, y0 + 15), (cx + 4, y0 + 16), (cx + 25, y0 + 7)], NOIR, 2.4))
    if clair:
        o.append(trait([(epaule[0] - 15, epaule[1] + 6), (hanche[0] - 15, hanche[1] - 2)], BLANC, 2.4))
        o.append(trait([(hanche[0] - 12, hanche[1] + 8), (hanche[0] + 14, hanche[1] + 8)], ROUGE, 2.4))
    e, coude, main = bras_(bras[0], 6)
    if clair:
        o.append(trait([(e[0] + 1, e[1] + 5), (coude[0] + 1, coude[1] + 3)], BLANC, 2))
    if tient:
        o.append(tient(main, main2))
    return f'<g transform="translate({n(x)} {n(y)}) scale({round(s, 3)})">{"".join(o)}</g>'


# Keffieh : filet noir sur blanc
MOTIF = (f'<defs><pattern id="k" width="9" height="9" patternUnits="userSpaceOnUse" patternTransform="rotate(38)"><path fill="{BLANC}" d="M0 0h9v9H0z"/>'
         f'<path stroke="{NOIR}" stroke-width="1.7" d="M0 0H9M0 0V9"/><path fill="{NOIR}" d="M0 0h3v3H0z"/></pattern></defs>')


def tissu(d):
    return f'<path fill="url(#k)" stroke="{NOIR}" stroke-width="3.4" stroke-linejoin="round" d="{d}"/>'


def vinyle(x, y, r):
    return rond(x, y, r, NOIR) + f'<circle cx="{n(x)}" cy="{n(y)}" r="{n(r*.72)}" fill="none" stroke="{BLANC}" stroke-width="1.6" stroke-dasharray="{n(r)} {n(r*1.3)}"/>' + rond(x, y, r * .34, ROUGE) + rond(x, y, r * .07, BLANC)


def enceinte(x, y, l, h, cones, c=NOIR):
    o = [f'<rect x="{n(x)}" y="{n(y)}" width="{n(l)}" height="{n(h)}" rx="4" fill="{c}"/>',
         f'<rect x="{n(x+5)}" y="{n(y+5)}" width="{n(l-10)}" height="{n(h-10)}" rx="2" fill="none" stroke="{BLANC}" stroke-width="2"/>']
    for cx, cy, r in cones:
        X, Y = x + l * cx, y + h * cy
        o.append(f'<circle cx="{n(X)}" cy="{n(Y)}" r="{n(r)}" fill="none" stroke="{BLANC}" stroke-width="3"/>' + rond(X, Y, r * .68, ROUGE) + rond(X, Y, r * .3, NOIR))
    return ''.join(o)


def drapeau(main, _):
    x, y = main
    return (trait([(x - 8, y + 60), (x + 16, y - 120)], NOIR, 6)
            + f'<path fill="{NOIR}" d="M{n(x+16)} {n(y-122)}c-30 -16 -52 14 -84 -2c-14 -7 -24 -6 -34 -2l-9 66c12 -6 24 -6 36 0c30 14 52 -14 82 0z"/>')


def crs(x, s=1.0, y=SOL, baisse=0, recule=0):
    """Casque, bouclier, protections. Aucun insigne, numéro ni visage. Tourné vers la gauche."""
    o = []
    for a, b in (((-6, -112), (-30, -58)), ((8, -112), (26, -58))):
        pied = (b[0] - 6 + recule, 0)
        o.append(membre(a, b, 21, 16, NOIR) + membre(b, pied, 15, 12, NOIR))
        o.append(poly([(pied[0] + 13, -10), (pied[0] - 13, -10), (pied[0] - 28, 2), (pied[0] - 28, 9), (pied[0] + 14, 9)], NOIR))
        o.append(f'<ellipse cx="{b[0]-4}" cy="{b[1]}" rx="11" ry="15" fill="none" stroke="{BLANC}" stroke-width="2.2"/>')
    h = baisse
    o.append(membre((2, -112), (2, -178 + h), 30, 34, NOIR))
    o.append(membre((24, -186 + h), (38, -146 + h), 17, 12, NOIR) + membre((38, -146 + h), (4, -128 + h), 12, 10, NOIR))
    o.append(membre((-22, -186 + h), (-46, -158 + h), 17, 12, NOIR))
    o.append(trait([(14, -204 + h), (34, -194 + h), (42, -176 + h)], BLANC, 2.4))
    # casque : calotte, couvre-nuque, visière et deux bandes
    c = -232 + h
    o.append(f'<path fill="{NOIR}" d="M-24 {c+22}C-32 {c-14} -14 {c-34} 6 {c-34}C30 {c-34} 38 {c-12} 36 {c+8}L44 {c+32}L16 {c+30}L-10 {c+34}z"/>')
    o.append(f'<path fill="{SANG}" stroke="{BLANC}" stroke-width="2.4" stroke-linejoin="round" d="M-25 {c-8}L4 {c-8}L0 {c+22}L-22 {c+26}Q-32 {c+8} -25 {c-8}z"/>')
    o.append(trait([(14, c - 28), (20, c + 2)], BLANC, 3) + trait([(22, c - 26), (28, c + 2)], BLANC, 3))
    # bouclier : bord blanc, reflet, corps vu au travers
    bx, by = -92, -198 + h
    o.append(f'<path fill="{NOIR}" stroke="{BLANC}" stroke-width="4" stroke-linejoin="round" d="M{bx} {by+16}Q{bx+2} {by} {bx+16} {by-2}Q{bx+36} {by-8} {bx+56} {by-2}Q{bx+68} {by} {bx+70} {by+16}L{bx+68} {by+158}Q{bx+66} {by+172} {bx+52} {by+174}Q{bx+34} {by+179} {bx+16} {by+174}Q{bx+3} {by+172} {bx+2} {by+158}z"/>')
    o.append(poly([(bx + 12, by + 62), (bx + 38, by + 10), (bx + 54, by + 10), (bx + 12, by + 96)], BLANC))
    o.append(trait([(bx + 14, by + 118), (bx + 24, by + 98)], BLANC, 4))
    o.append(trait([(bx + 14, by + 146), (bx + 55, by + 146)], ROUGE, 3))
    return f'<g transform="translate({n(x)} {n(y)}) scale({round(s, 3)})">{"".join(o)}</g>'


def svg(nom, larg, corps, haut=720):
    (IMG / nom).write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {larg} {haut}">{"".join(corps)}</svg>\n')


def fourgon(x, y, s):
    return (f'<g transform="translate({x} {y}) scale({s})"><path fill="{SANG}" d="M0 0V-86L34 -150H300V0z"/>'
            f'<path fill="{ROUGE}" d="M22 -90L46 -134H86V-90zM100 -134H160V-90H100zM176 -134H282V-90H176z"/>'
            f'<rect x="96" y="-166" width="70" height="16" rx="5" fill="{SANG}"/>{rond(62, 0, 28, NOIR)}{rond(240, 0, 28, NOIR)}{rond(62, 0, 11, SANG)}{rond(240, 0, 11, SANG)}</g>')


# La teuf, à gauche
fond = [perso(x, s, p, b, tete=t, c=SANG, y=SOL - 26) for x, s, p, b, t in [
    (250, 1.02, 2, ((80, 95), (110, 85)), 'bob'), (350, .96, 6, ((70, 100), (-50, 20)), 'crete'), (446, 1.05, 4, ((95, 80), (60, 100)), 'capuche'),
    (560, .98, 0, ((75, 90), (105, 95)), 'locks'), (668, 1.0, 8, ((60, 85), (-60, 0)), 'casquette'), (770, .94, 6, ((85, 70), (100, 90)), 'chignon')]]
mur = [enceinte(0, SOL - 130, 150, 130, [(.5, .5, 48)]), enceinte(0, SOL - 262, 150, 128, [(.5, .5, 48)]), enceinte(4, SOL - 366, 142, 100, [(.28, .5, 28), (.72, .5, 28)]),
       enceinte(14, SOL - 446, 120, 76, [(.3, .5, 18), (.7, .5, 18)]), enceinte(156, SOL - 104, 112, 104, [(.5, .5, 38)])]
devant = [
    perso(330, 1.12, -14, ((150, 120), (30, 20)), ((-62, -84), (-128, -112)), 'capuche', tient=lambda m, _: vinyle(m[0] - 4, m[1] - 20, 26)),
    perso(470, 1.08, 2, ((82, 88), (98, 92)), ((-78, -90), (-102, -92)), 'locks', tient=lambda m, k: enceinte((m[0] + k[0]) / 2 - 44, min(m[1], k[1]) - 72, 88, 74, [(.29, .5, 15), (.71, .5, 15)])),
    perso(596, 1.14, 16, ((70, 78), (-150, -100)), ((-50, -88), (-140, -120)), 'casquette', tient=drapeau),
    perso(742, 1.1, 24, ((14, 6), (-140, -160)), ((-40, -86), (-146, -128)), 'chignon'),
    perso(880, 1.16, -10, ((140, 100), (24, 30)), ((-58, -80), (-124, -108)), 'bob', tient=lambda m, _: vinyle(m[0] - 6, m[1] - 20, 26)),
]
svg('scene-teuf.svg', 1000, fond + mur + devant)

# La ligne de CRS, à droite
loin = [fourgon(560, SOL - 30, 1.7)] + [crs(x, .9, SOL - 26, b).replace(NOIR, SANG).replace(BLANC, '#b30a18') for x, b in ((450, 6), (566, 0), (690, 8), (806, 0), (910, 4))]
ligne = [crs(x, 1.1, SOL, b, r) for x, b, r in ((930, 0, 0), (820, 6, 0), (710, 0, 6), (600, 8, 0), (490, 2, 0), (370, 12, 12))]
svg('scene-crs.svg', 1000, loin + ligne)


# Bas de page : la foule danse sous un drapeau palestinien, noir, blanc, vert, triangle rouge côté mât
def palestine(x, y, larg, haut):
    """Tissu, et point du bord entre le rouge et le noir où la page zoome : x, y, pente en degrés."""
    def p(u, v):
        """u le long du drapeau, v de haut en bas. Le tissu ondule de plus en plus loin du mât."""
        return x + larg * u - 10 * v, y + haut * v + 26 * u ** .6 * sin(7.5 * u + .4) - 34 * u

    def bande(a, b, c):
        us = [i / 60 for i in range(61)]
        return poly([p(u, a) for u in us] + [p(u, b) for u in reversed(us)], c)

    def bord(t):
        return p(t / 3, t / 2)
    tour = [p(i / 60, 0) for i in range(61)] + [p(1 - i / 60, 1) for i in range(61)]
    triangle = [bord(i / 60) for i in range(61)] + [p(i / 180, 1 - i / 120) for i in range(59, -1, -1)]
    (x0, y0), (x1, y1) = bord(.33), bord(.37)
    return (bande(0, 1 / 3, NOIR) + bande(1 / 3, 2 / 3, BLANC) + bande(2 / 3, 1, '#009736') + poly(triangle, ROUGE) + trait(tour + tour[:1], NOIR, 5),
            ((x0 + x1) / 2, (y0 + y1) / 2, atan2(y1 - y0, x1 - x0) * 180 / pi))


HAUT = ((82, 95), (102, 84))
derriere = [perso(x, s, p, b, j, t, c='#b9b9b9', y=SOL - 22 - saut) for x, s, p, b, j, t, saut in [
    (90, 1, 4, HAUT, ((-75, -95), (-110, -95)), 'bob', 0), (250, .97, -4, ((70, 100), (120, 90)), ((-60, -110), (-115, -120)), 'crete', 20),
    (430, 1.02, 6, ((95, 80), (60, 100)), ((-78, -92), (-104, -96)), 'capuche', 0), (590, .96, 0, HAUT, ((-70, -100), (-120, -110)), 'locks', 14),
    (850, 1, -6, ((60, 110), (110, 80)), ((-76, -90), (-100, -94)), 'chignon', 0), (1010, .98, 4, HAUT, ((-55, -120), (-112, -130)), 'casquette', 24),
    (1180, 1.03, 0, ((80, 70), (110, 100)), ((-78, -90), (-104, -92)), 'capuche', 0), (1350, .97, 6, HAUT, ((-70, -96), (-115, -105)), 'bob', 10), (1510, 1, -4, ((75, 95), (120, 100)), ((-76, -92), (-108, -96)), 'crete', 0)]]


MAT = []


def porte(main, k):
    """Le mât seul : le tissu est dans la page, où le zoom le garde net."""
    mx, my = (main[0] + k[0]) / 2, (main[1] + k[1]) / 2
    MAT[:] = [mx + 12, my - 264]
    return trait([(mx - 8, my + 70), (mx + 12, my - 268)], NOIR, 8)


un = [perso(180, 1.12, -6, ((75, 100), (115, 80)), ((-72, -98), (-118, -104)), 'locks'),
      perso(700, 1.14, 2, ((38, 84), (52, 70)), ((-68, -88), (-116, -100)), 'keffieh', tient=porte),
      perso(1090, 1.1, 8, ((40, 80), (150, 100)), ((-52, -118), (-116, -136)), 'keffieh', y=SOL - 26),
      perso(1470, 1.13, -8, ((35, 95), (145, 85)), ((-74, -92), (-112, -98)), 'chignon', foulard=True)]
deux = [perso(20, 1.1, 6, HAUT, ((-70, -92), (-112, -100)), 'casquette'),
        perso(360, 1.13, 4, ((84, 100), (30, 60)), ((-50, -116), (-120, -140)), 'crete', y=SOL - 6),
        perso(520, 1.08, -4, ((40, 110), (118, 88)), ((-74, -94), (-108, -96)), 'bob', foulard=True),
        perso(890, 1.12, 0, ((35, 85), (140, 95)), ((-72, -96), (-110, -98)), 'casquette', y=SOL - 8, foulard=True),
        perso(1280, 1.14, -4, ((70, 92), (108, 104)), ((-62, -100), (-120, -118)), 'locks')]
svg('danse-fond.svg', 1600, derriere)
svg('danse-1.svg', 1600, [MOTIF] + un)
svg('danse-2.svg', 1600, [MOTIF] + deux)
svg('danseur.svg', 200, [MOTIF, perso(92, 1.1, 4, ((40, 85), (145, 95)), ((-52, -112), (-116, -128)), 'casquette', y=270, foulard=True)], 290)

PORTE_X, ECHELLE = 700, 1.14  # comme dans « un »
tissu_, (px, py, pente) = palestine(PORTE_X + MAT[0] * ECHELLE, SOL + MAT[1] * ECHELLE, 500 * ECHELLE, 228 * ECHELLE)
page = IMG.parent / 'index.html'
page.write_text(re.sub(r'<g id="tissu".*?</g>', f'<g id="tissu" data-x="{px:.1f}" data-y="{py:.1f}" data-pente="{pente:.1f}">{tissu_}</g>', page.read_text(), flags=re.S))
