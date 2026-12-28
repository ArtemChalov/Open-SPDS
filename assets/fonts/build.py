"""Rebuild Open SPDS Type B from opengostfont-ttf-0.3.tar.xz with fontTools 4.67.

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

HERE = Path(__file__).resolve().parent
DIGEST = "78e3030d7fe656a61fdf0354966205d99c8a116ea6d478f3c1b44819a7479f09"


def build(source, italic):
    font = TTFont(BytesIO(source), recalcTimestamp=False)
    style = "Italic" if italic else "Regular"
    family = "Open SPDS Type B"
    ps = f"OpenSPDSTypeB-{style}"
    names = {1: family, 2: style, 3: f"{ps}:1.000", 4: f"{family} {style}",
             5: "Version 1.000", 6: ps}
    for record in list(font["name"].names):
        if record.nameID in names:
            font["name"].setName(names[record.nameID], record.nameID,
                                 record.platformID, record.platEncID, record.langID)
    font["head"].fontRevision = 1.0
    # In a drawing %%c and Unicode U+2300 both denote a diameter.
    for table in font["cmap"].tables:
        if table.isUnicode():
            table.cmap[ord("Ø")] = table.cmap[ord("⌀")]
    for key in ("FFTM", "PfEd"):
        if key in font:
            del font[key]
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
    (HERE / "OpenSPDSTypeB-OFL.txt").write_text(
        "\n".join(line.rstrip() for line in license_text.splitlines()).strip() + "\n",
        encoding="utf-8", newline="\n")
    for italic in (False, True):
        build(source, italic)
