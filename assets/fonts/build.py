"""Rebuild GOST Type B oSPDS from opengostfont-ttf-0.3.tar.xz with fontTools 4.67.

Source https://api.opensuse.org/public/source/openSUSE:Factory/opengost-fonts/opengostfont-ttf-0.3.tar.xz
Usage: python assets/fonts/build.py path/to/opengostfont-ttf-0.3.tar.xz
"""
import hashlib
from io import BytesIO
from math import radians, tan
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
    1100: "%",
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
    slope = [(120, 0), (120, 120), (2050, 1320), (2110, 1210), (380, 125), (2110, 125), (2110, 0)]
    cone = [(110, 600), (110, 720), (1710, 1320), (1710, 0)]
    hole = [(320, 660), (1580, 180), (1580, 1140)]
    mirror = lambda points, width: [(width - x, y) for x, y in reversed(points)]
    add(0xE949, 2242, slope)
    add(0xE94A, 2250, mirror(slope, 2250))
    add(0xE94B, 1826, cone, hole)
    add(0xE94C, 1848, mirror(cone, 1848), mirror(hole, 1848))
    add(0xE951, 1548, [(120, 0), (120, 1320), (220, 1320), (1440, 100), (1440, 0)],
        [(252, 132), (1230, 132), (252, 1110)])
    add(0xE952, 1060, [(80, 0), (860, 1320), (990, 1320), (210, 0)])
    add(0xE953, 1136, [(110, 0), (110, 120), (850, 1190), (110, 1190), (110, 1320),
                       (1026, 1320), (1026, 1200), (286, 130), (1026, 130), (1026, 0)])


def build(source, italic):
    font = TTFont(BytesIO(source), recalcTimestamp=False)
    style = "Italic" if italic else "Regular"
    family = "GOST Type B oSPDS"
    ps = f"GOSTTypeB-oSPDS-{style}"
    names = {1: family, 2: style, 3: f"{ps}:1.001", 4: f"{family} {style}",
             5: "Version 1.001", 6: ps}
    for record in list(font["name"].names):
        if record.nameID in names:
            font["name"].setName(names[record.nameID], record.nameID,
                                 record.platformID, record.platEncID, record.langID)
    font["head"].fontRevision = 1.001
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
        # Keep advances unchanged. Flatten composites before shearing so each
        # component, including the accents and their offsets, moves only once.
        glyphs = font.getGlyphSet()
        shear = tan(radians(15))
        outlines = {}
        for name in font.getGlyphOrder():
            pen = TTGlyphPen(glyphs)
            recording = DecomposingRecordingPen(glyphs)
            glyphs[name].draw(recording)
            recording.replay(TransformPen(pen, (1, 0, shear, 1, 0, 0)))
            outlines[name] = pen.glyph()
        for name, glyph in outlines.items():
            font["glyf"][name] = glyph
            glyph.recalcBounds(font["glyf"])
            width, _ = font["hmtx"][name]
            font["hmtx"][name] = width, glyph.xMin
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
