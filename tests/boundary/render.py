"""Сверка пикселей PDF и снимка экрана из panel.py. Нужен pdftoppm."""
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image, ImageFilter

out = Path(os.environ["SPDS_QA_OUTPUT"])


def check(name, width, height):
    with TemporaryDirectory() as tmp:
        target = Path(tmp)/"page"
        subprocess.run(["pdftoppm", "-gray", "-singlefile", "-r", "254",
                        "-x", str((420-width)*5), "-y", str((297-height)*5),
                        "-W", str(width*10), "-H", str(height*10),
                        out/(name+".pdf"), target], check=True)
        screen = Image.open(out/(name+".png")).convert("L")
        pdf = Image.open(target.with_suffix(".pgm")).resize(screen.size, Image.Resampling.BOX)
    assert abs(screen.width/screen.height - width/height) < .003
    masks = []
    for image in [screen, pdf]:
        data = np.asarray(image).astype(float)
        ink = np.abs(data-data[0, 0]) > 50
        # У листа по краю проходит рамка.
        if name == "sheet":
            # За пределами печати остаётся линия границы бумаги при x=0.
            ink = data[:, 1:] < 180
        assert ink.sum() > 2000, (name, ink.sum())
        masks.append(ink)
    for a, b in [masks, masks[::-1]]:
        # Допуск 2 пикселя на сглаживание, толщину и округление.
        near = np.asarray(Image.fromarray(b.astype("uint8")).filter(ImageFilter.MaxFilter(5)))
        outside = (a & (near == 0)).sum()/a.sum()
        print(name, "outside two pixels", round(outside*100, 4), "%", flush=True)
        assert outside < .01
    return masks


if __name__ == "__main__":
    one = check("forms-1", 265, 165)
    hundred = check("forms-100", 265, 165)
    for a, b in zip(one, hundred):
        assert np.count_nonzero(a ^ b) < .01*a.sum()
    check("arcs", 220, 290)
    check("converted", 150, 100)
    check("sheet", 420, 297)
