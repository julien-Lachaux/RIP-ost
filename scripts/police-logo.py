#!/usr/bin/env python3
"""Tire fonts/Logo.ttf de assets/logo-fenetre.svg : un glyphe par forme, de « a » à « h ».

La fenêtre dessine le logo avec cette police : egui sait lisser un glyphe à toute taille, pas un tracé creux.
À relancer après un changement du logo. Demande fonttools.
"""
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.misc.roundTools import otRound
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib import SVGPath

ROOT = Path(__file__).resolve().parent.parent
EM = 2048  # hauteur du logo dans la police

svg = SVGPath(str(ROOT / "assets/logo-fenetre.svg"))
box = [float(n) for n in svg.root.get("viewBox").split()]
SCALE = EM / box[3]
width = otRound(box[2] * SCALE)
shapes = RecordingPen()
svg.draw(shapes)

# SVGPath met toutes les formes bout à bout : on les sépare par le nombre de contours de chaque <path>.
counts = [p.get("d").count("M") for p in svg.root.iter("{http://www.w3.org/2000/svg}path")]
assert len(counts) == 8, "disque, cercle, drapeau noir, drapeau rouge, haut et bas du nom, slogan, son point"
contours, current = [], []
for step in shapes.value:
    current.append(step)
    if step[0] in ("closePath", "endPath"):
        contours.append(current)
        current = []
assert len(contours) == sum(counts)

names = [chr(ord("a") + i) for i in range(8)]
glyphs = {".notdef": TTGlyphPen(None).glyph()}
for name, count in zip(names, counts):
    pen = TTGlyphPen(None)
    flipped = TransformPen(pen, (SCALE, 0, 0, -SCALE, 0, EM))
    for contour in contours[:count]:
        for operator, points in contour:
            getattr(flipped, operator)(*points)
    contours = contours[count:]
    glyphs[name] = pen.glyph()

font = FontBuilder(EM, isTTF=True)
font.setupGlyphOrder([".notdef", *names])
font.setupCharacterMap({ord(n): n for n in names})
font.setupGlyf(glyphs)
font.setupHorizontalMetrics({n: (width, font.font["glyf"][n].xMin if n in names else 0) for n in glyphs})
font.setupHorizontalHeader(ascent=EM, descent=0)
font.setupNameTable({
    "copyright": "Nom du logo tiré de Rubik Wet Paint, Copyright 2020 The Rubik Filtered Project Authors",
    "familyName": "RIP-ost Logo",
    "styleName": "Regular",
    "licenseDescription": "SIL Open Font License, Version 1.1",
    "licenseInfoURL": "https://openfontlicense.org",
})
font.setupOS2(sTypoAscender=EM, sTypoDescender=0, usWinAscent=EM, usWinDescent=0)
font.setupPost()
font.font["head"].created = font.font["head"].modified = 0
font.font.recalcTimestamp = False
font.save(ROOT / "fonts/Logo.ttf")
print("largeur / hauteur :", width / EM)
