"""Rebuild GOST Type B oSPDS from opengostfont-ttf-0.3.tar.xz with fontTools 4.67.

Source https://api.opensuse.org/public/source/openSUSE:Factory/opengost-fonts/opengostfont-ttf-0.3.tar.xz
Usage: python assets/fonts/build.py path/to/opengostfont-ttf-0.3.tar.xz
"""
import hashlib
from io import BytesIO
from math import cos, pi, radians, sin, tan
from pathlib import Path
import sys
import tarfile

from fontTools.pens.transformPen import TransformPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.ttLib.scaleUpem import scale_upem

HERE = Path(__file__).resolve().parent
DIGEST = "78e3030d7fe656a61fdf0354966205d99c8a116ea6d478f3c1b44819a7479f09"


# Spacing measured on upright SPDS.NET dimension blocks, grid bubbles and
# plotted labels. OpenGost uses a cap height of 1000.
# Unlisted glyphs retain their original spacing.
ADVANCES = {
    300: ".:′",
    350: ",'",
    400: "()",
    500: "1",
    550: "³",
    600: "с°²",
    650: "з",
    700: "02356789+-/±FГЕСбвгдейиклнопрухчьэяp",
    750: "З",
    800: "4BPQБВИЙКЛНОПРТУЬЭЯамцы",
    850: "ъю",
    900: "AVАДМХЫжтфш",
    1000: "Ø⌀ФШщ",
    1100: "%‰",
    1200: "№",
}

# Round glyphs in OpenGost overshoot the baseline and cap height. CAD uses
# their actual bounds when constructing MTEXT rectangles and label frames.
VERTICAL = {
    (0, 1000): "0123456789QОЗвбд/",
    (0, 700): "аогезю±",
    (700, 1300): "²³",
    (-150, 1000): "Д",
    (0, 150): ".",
    (50, 600): ":",
    (250, 350): "-",
    (800, 1100): "′",
    (-100, 1000): "‰",
}

# Horizontal ink extents measured on italic SPDS.NET labels, in units of
# 1/1320 of the cap height. A trailing overhang affects the next sheet number.
ITALIC_INK = {
    "0": (263, 1047), "1": (401, 880), "2": (157, 1094), "3": (157, 1093),
    "4": (228, 1043), "5": (157, 1085), "6": (218, 1016), "7": (425, 1153),
    "+": (263, 941), "-": (246, 924), ".": (157, 306), ",": (86, 358),
    "(": (245, 779), ")": (122, 656), "°": (437, 899), "±": (157, 976),
    "Ø": (176, 1546), "²": (405, 1081), "№": (155, 1784),
    "A": (157, 1109), "V": (476, 1428), "А": (157, 1109), "Б": (152, 1152),
    "В": (152, 1162), "Д": (103, 1299), "О": (235, 1214), "П": (156, 1290),
    "Ф": (306, 1434), "а": (201, 1058), "ж": (157, 1322), "л": (157, 1049),
    "м": (156, 1183), "н": (155, 1047), "р": (50, 1004), "т": (156, 1277),
    "у": (118, 1047), "э": (157, 1004),
}


def adjust_spacing(font):
    cmap = font.getBestCmap()
    advances = {cmap[ord(c)]: width for width, chars in ADVANCES.items() for c in chars}
    vertical = {cmap[ord(c)]: limits for limits, chars in VERTICAL.items() for c in chars}
    glyphs = font.getGlyphSet()
    outlines = {}
    for name in font.getGlyphOrder():
        # Read all composites before moving any of their components.
        original = font["glyf"][name]
        if name not in advances and not original.isComposite():
            continue
        sx, sy, dx, dy = 1, 1, 0, 0
        if name in advances:
            # Keep one stroke of side bearing on each side.
            sx = (advances[name] - 200) / (original.xMax - original.xMin)
            dx = 100 - sx * original.xMin
            if name in vertical:
                bottom, top = vertical[name]
                sy = (top - bottom) / (original.yMax - original.yMin)
                dy = bottom - sy * original.yMin
        recording = DecomposingRecordingPen(glyphs)
        glyphs[name].draw(recording)
        pen = TTGlyphPen(glyphs)
        recording.replay(TransformPen(pen, (sx, 0, 0, sy, dx, dy)))
        outlines[name] = pen.glyph()
    for name, glyph in outlines.items():
        font["glyf"][name] = glyph
        glyph.recalcBounds(font["glyf"])
        width = advances.get(name, font["hmtx"][name][0])
        font["hmtx"][name] = width, glyph.xMin


def engineering_symbols(font):
    # A cap height of 1320 represents the space and symbol advances exactly.
    scale_upem(font, 2244)
    font["hmtx"][font.getBestCmap()[32]] = 452, 0

    def add(code, width, *contours):
        name = f"uni{code:04X}"
        pen = TTGlyphPen(None)
        for points in contours:
            pen.moveTo(points[0])
            for point in points[1:]:
                if len(point) == 4:
                    pen.qCurveTo(point[:2], point[2:])
                else:
                    pen.lineTo(point)
            pen.closePath()
        glyph = pen.glyph()
        font["glyf"][name] = glyph
        glyph.recalcBounds(font["glyf"])
        font["hmtx"][name] = width, glyph.xMin
        for table in font["cmap"].tables:
            if table.isUnicode():
                table.cmap[code] = name

    # Original linework for the private codes used by slope and weld labels.
    # Quadratic arcs in 45 degree steps. Reverse the winding for counters.
    def arc(x, y, radius, start, steps):
        def at(i, r):
            angle = (start + i) * pi / 4
            return round(x + r * cos(angle)), round(y + r * sin(angle))

        direction = 1 if steps > 0 else -1
        path = [at(0, radius)]
        for i in range(0, steps, direction):
            control = at(i + direction / 2, radius / cos(pi / 8))
            path.append((*control, *at(i + direction, radius)))
        return path

    def bar(left, right, y):
        return [(left, y), (left, y + 120), (right, y + 120), (right, y)]

    def scallop(x, y, start):
        return arc(x, y, 758, start, -4) + arc(x, y, 638, start - 4, 4)

    # Weld reinforcement removed, smooth transition, and open seam.
    add(0xE940, 1800, bar(100, 1699, -2),
        arc(900, 728, 626, 0, -8), arc(900, 728, 506, 0, 8))
    add(0xE941, 3136, bar(116, 3021, -1), scallop(874, 884, 0), scallop(2263, 884, 0))
    add(0xE942, 2504, [(111, 1308), (2374, 1308), (2374, 29), (111, 29),
                       (111, 149), (2254, 149), (2254, 1188), (111, 1188)])
    add(0xE943, 1848, bar(130, 1729, 1200),
        arc(930, 590, 620, 0, -8), arc(930, 590, 500, 0, 8))
    add(0xE944, 3152, bar(127, 3032, 1190), scallop(885, 425, 4), scallop(2274, 425, 4))

    slope = [(120, 0), (120, 120), (2050, 1320), (2110, 1210), (380, 125), (2110, 125), (2110, 0)]
    cone = [(110, 600), (110, 720), (1710, 1320), (1710, 0)]
    hole = [(320, 660), (1580, 180), (1580, 1140)]
    mirror = lambda points, width: [(width - x, y) for x, y in reversed(points)]
    add(0xE949, 2242, slope)
    add(0xE94A, 2250, mirror(slope, 2250))
    add(0xE94B, 1826, cone, hole)
    add(0xE94C, 1848, mirror(cone, 1848), mirror(hole, 1848))
    add(0xE951, 1548, [(123, -1), (123, 1324), (220, 1324), (1442, 100), (1442, -1)],
        [(252, 132), (1230, 132), (252, 1110)])
    add(0xE952, 1060, [(80, 0), (860, 1320), (990, 1320), (210, 0)])
    add(0xE953, 1136, [(110, 0), (110, 120), (850, 1190), (110, 1190), (110, 1320),
                       (1026, 1320), (1026, 1200), (286, 130), (1026, 130), (1026, 0)])


def build(source, italic):
    font = TTFont(BytesIO(source), recalcTimestamp=False)
    style = "Italic" if italic else "Regular"
    family = "GOST Type B oSPDS"
    ps = f"GOSTTypeB-oSPDS-{style}"
    names = {1: family, 2: style, 3: f"{ps}:1.002", 4: f"{family} {style}",
             5: "Version 1.002", 6: ps}
    for record in list(font["name"].names):
        if record.nameID in names:
            font["name"].setName(names[record.nameID], record.nameID,
                                 record.platformID, record.platEncID, record.langID)
    font["head"].fontRevision = 1.002
    # In a drawing %%c and Unicode U+2300 both denote a diameter.
    for table in font["cmap"].tables:
        if table.isUnicode():
            table.cmap[ord("Ø")] = table.cmap[ord("⌀")]
    # Drawing text is placed by summing advances, without pair kerning.
    for key in ("FFTM", "PfEd", "kern", "GPOS"):
        if key in font:
            del font[key]
    adjust_spacing(font)
    engineering_symbols(font)
    if italic:
        # Spacing is measured perpendicular to the slanted strokes.
        # Flatten composites before shearing to move each component once.
        glyphs = font.getGlyphSet()
        shear = tan(radians(15))
        stretch = 1 / cos(radians(15))
        cmap = font.getBestCmap()
        ink = {cmap[ord(c)]: limits for c, limits in ITALIC_INK.items()}
        vertical = {cmap[ord("7")]: (-17, 1320), cmap[ord("°")]: (858, 1320)}
        outlines = {}
        for name in font.getGlyphOrder():
            pen = TTGlyphPen(glyphs)
            recording = DecomposingRecordingPen(glyphs)
            glyphs[name].draw(recording)
            recording.replay(TransformPen(pen, (stretch, 0, shear, 1, 0, 0)))
            outlines[name] = pen.glyph()
        for name, glyph in outlines.items():
            font["glyf"][name] = glyph
            glyph.recalcBounds(font["glyf"])
            if name in ink:
                left, right = ink[name]
                bottom, top = vertical.get(name, (glyph.yMin, glyph.yMax))
                sx = (right - left) / (glyph.xMax - glyph.xMin)
                sy = (top - bottom) / (glyph.yMax - glyph.yMin)
                for i, (x, y) in enumerate(glyph.coordinates):
                    glyph.coordinates[i] = (round(left + sx * (x - glyph.xMin)),
                                            round(bottom + sy * (y - glyph.yMin)))
                glyph.recalcBounds(font["glyf"])
            width, _ = font["hmtx"][name]
            advance = 754 if name == cmap[ord("°")] else round(width * stretch)
            font["hmtx"][name] = advance, glyph.xMin
        font["OS/2"].fsSelection = (font["OS/2"].fsSelection & ~64) | 1
        font["head"].macStyle |= 2
        font["post"].italicAngle = -15
        font["hhea"].caretSlopeRise = 1000
        font["hhea"].caretSlopeRun = round(1000 * shear)
    font.save(HERE / f"{ps}.ttf")


if __name__ == "__main__":
    data = Path(sys.argv[1]).read_bytes()
    if hashlib.sha256(data).hexdigest() != DIGEST:
        raise ValueError("Unexpected OpenGost archive")
    with tarfile.open(fileobj=BytesIO(data), mode="r:xz") as archive:
        root = "./opengostfont-ttf-0.3/"
        source = archive.extractfile(root + "OpenGostTypeB-Regular.ttf").read()
        license_text = archive.extractfile(root + "LICENSE").read().decode("utf-8")
    (HERE / "GOSTTypeB-oSPDS-OFL.txt").write_text(
        "\n".join(line.rstrip() for line in license_text.splitlines()).strip() + "\n",
        encoding="utf-8", newline="\n")
    for italic in (False, True):
        build(source, italic)
