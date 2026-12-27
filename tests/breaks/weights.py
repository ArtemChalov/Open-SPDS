"""Проверка физических толщин в PDF. Нужен ezdxf."""
from pathlib import Path
import math
import os
import re
import sys
import zlib

import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run


def widths(path, k):
    # В PDF Open CAD Studio координаты и перо масштабирует общая матрица.
    # Читаем поток страницы с этой матрицей, пропуская бинарные ресурсы.
    for stream in re.findall(rb"\bstream\r?\n(.*?)\r?\n?endstream", path.read_bytes(), re.S):
        try:
            stream = zlib.decompress(stream)
        except zlib.error:
            pass
        match = re.search(rb"(?m)^([\d.]+) -?0\.0 -?0\.0 ([\d.]+) 0\.0 0\.0 cm", stream)
        if match:
            zoom = float(match[1])
            assert math.isclose(zoom, 1/k) and math.isclose(zoom, float(match[2]))
            return {round(float(v)*zoom*25.4/72, 3) for v in re.findall(rb"(?m)^([\d.]+) w\b", stream)}
    raise AssertionError(path)


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    for k in (1, 100):
        fresh()
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd=f"CANNOSCALE 1:{k}")
        for i, name in enumerate(("GAP", "WAVE_GAP", "CYLINDER")):
            x = 20 + i * 70
            act("start", cmd="SPDS_" + name)
            for p in [(x, 110), (x, 10), (x+20, 50)]:
                point(p, k)
        path = save(f"QA-Pens-{k}.dxf")
        doc = ezdxf.readfile(path)
        owners = list(doc.modelspace())
        assert len(owners) == 3
        for e, value in zip(owners, (13, 35, 70)):
            e.dxf.lineweight = value
        edited = path.with_name(f"QA-Pens-{k}-edit.dxf")
        doc.saveas(edited)
        fresh(edited)
        dwg = save(f"QA-Pens-{k}.dwg")
        fresh(dwg)
        verify([e.dxf.handle for e in owners])
        for enabled in (False, True):
            name = f"pens-{k}-{'on' if enabled else 'off'}"
            plot(name, k, 0, [-5*k, -5*k, 225*k, 125*k], lineweights=enabled)
            actual = widths(path.with_name(name+".pdf"), k)
            assert actual == ({.13, .35, .70} if enabled else {0.}), (name, actual)
            print(name, sorted(actual), "mm", flush=True)


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, scenario))
