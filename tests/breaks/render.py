"""Проверка фактических пикселей маски. Требуются Pillow, numpy, pdftoppm."""
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image

ROOT = Path(os.environ["SPDS_QA_OUTPUT"])
BANDS = [(29, 52), (119, 134), (209, 224)]
ROWS = [(139, 148), (106, 128), (79, 100), (50, 67), (18, 36)]


def ink(name, mode, height=170):
    if mode == "pdf":
        with TemporaryDirectory() as tmp:
            prefix = Path(tmp)/"page"
            subprocess.run(["pdftoppm", "-gray", "-r", "254", "-singlefile", "-x", "750",
                            "-y", str(1485-5*height), "-W", "2700", "-H", str(10*height), ROOT/(name+".pdf"), prefix],
                           check=True)
            data = np.asarray(Image.open(prefix.with_suffix(".pgm")))
    else:
        suffix = "-gpu.png" if mode == "gpu" else ".png"
        data = np.asarray(Image.open(ROOT/(name+suffix)).convert("L"))
    assert abs(data.shape[1]/data.shape[0] - 270/height) < .002
    return np.abs(data.astype(float)-float(data[0, 0])) > 55


def region(image, x, y):
    ratio = image.shape[1]/270
    return image[round((165-y[1])*ratio):round((165-y[0])*ratio),
                 round((5+x[0])*ratio):round((5+x[1])*ratio)]


def verify(mode):
    base = ink("unmasked", mode)
    states = ["masks", "mask-undo", "mask-moved", "mask-returned"]
    if mode == "pdf":
        states.append("masks-thin")
    for state in states:
        result = ink(state, mode)
        for col, band in enumerate(BANDS):
            for row in ROWS:
                under = region(base, band, row)
                assert under.any(), (mode, band, row, "empty sample")
                part = region(result, band, row)
                if state == "mask-moved" and col == 0:
                    assert abs(int(part.sum()) - int(under.sum())) <= max(4, under.sum()*.01)
                else:
                    assert not part.any(), (mode, state, band, row, part.sum())
            # Линия начерчена поверх обрывов.
            assert region(result, band, (74, 76)).any(axis=0).all(), (mode, state, band)
        if state != "mask-moved":
            # Первая кромка линейного разрыва и внутренняя дуга цилиндра.
            # При равной глубине видеокарта стирала эти штрихи.
            for x, y in [((20, 22), (96, 137)), ((226, 230), (129, 141))]:
                coverage = region(result, x, y).any(axis=1).mean()
                assert coverage > .98, (mode, state, x, y, coverage)
    print(mode, "TEXT, MTEXT, INSERT, ANSI31, SOLID, foreground, ink, erase, drag and undo OK")


def verify_panel():
    for k in (1, 100):
        for mode in ("pdf", "cpu"):
            masked = ink(f"breaks-{k}", mode, 130)
            erased = ink("breaks-erased", mode, 130)
            for x, y in [((161, 168), (61, 69)), ((209, 211), (69, 92)),
                         ((104, 111), (69, 71))]:
                # У панели верх окна на 40 мм ниже, чем у сцены с текстом.
                row = (y[0]+40, y[1]+40)
                assert region(erased, x, row).any(), (k, mode, x, "blank fixture")
                assert not region(masked, x, row).any(), (k, mode, x, "visible under mask")
    print("1:1 and 1:100 short line and grid under three masks, CPU and PDF OK")


def verify_oblique_pen():
    # После смены стиля невидимая кромка проходит вдоль (10,55)–(110,65).
    # У пересечения с горизонталью y=60 проверяем часть пера правее
    # пересечения осей. На листе A3 (60, 60) даёт пиксель (5600, 6740).
    with TemporaryDirectory() as tmp:
        prefix = Path(tmp)/"corner"
        subprocess.run(["pdftoppm", "-gray", "-r", "1016", "-singlefile", "-x", "5600",
                        "-y", "6730", "-W", "80", "-H", "20", ROOT/"chain-restyle.pdf", prefix],
                       check=True)
        data = np.asarray(Image.open(prefix.with_suffix(".pgm"))) < 190
    assert data.shape == (20, 80)
    strip = data[:, 16:24]
    assert strip[:9].any(axis=0).all() and not strip[10:].any()
    print("1016 dpi, pen at oblique mask boundary OK")


if __name__ == "__main__":
    for backend in ("cpu", "pdf", "gpu"):
        if backend != "gpu" or os.environ.get("SPDS_QA_GPU") == "1":
            verify(backend)
    verify_panel()
    verify_oblique_pen()
