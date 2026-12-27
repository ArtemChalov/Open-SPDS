"""Проверка API 106. Самопересечение кромок, вырез и маска отметки плана."""
import os
import sys
from pathlib import Path
from functools import partial

import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from render import region, ink


def scenario(out, fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def draw(cmd, *points):
        before = set(model())
        act("start", cmd="SPDS_" + cmd)
        for p in points:
            point(p)
        h, = set(model()) - before
        return h

    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    for y in (41, 101, 140):
        act("run", cmd=f"LINE 0,{y} 255,{y}")
    for x in (26, 156):
        start("LEVEL_PLAN")
        submit("value=0", "border=0")
        point((x, 137))
    # При ширине 2 и высоте зигзага 10 кромки пересекаются.
    gap = draw("BREAK", (10, 40), (90, 40), (20, 42))
    draw("BREAK_AREA", (115, 118), (185, 82))
    draw("WAVE_GAP", (100, 40), (165, 40), (100, 42))
    draw("CYLINDER", (180, 40), (250, 40), (180, 42))
    raw = save("QA-Crossing-source.dxf", settle=True)
    doc = ezdxf.readfile(raw)
    marks = []
    for e in doc.modelspace().query('LWPOLYLINE'):
        ext = e.get_extension_dict()
        if 'spds.net.levelplanmark' in ext:
            marks.append(ext['spds.net.levelplanmark'])
    assert len(marks) == 2
    for i, record in enumerate(marks):
        text = record.tags[0].value
        assert "|msFalse|" in text
        if i == 1:
            record.reset([(1, text.replace("|msFalse|", "|msTrue|"))])
    source = out/"QA-Crossing.dxf"
    doc.saveas(source)
    fresh(source)
    fresh(save("QA-Crossing.dwg", settle=True))
    verify([gap])
    reread = ezdxf.readfile(save("QA-Crossing-reopen.dxf", settle=True))
    assert not list(reread.modelspace().query('WIPEOUT'))
    assert len(reread.modelspace()) == 9
    assert len(reread.modelspace().query("LINE")) == 3
    window = [-5, -5, 265, 165]
    plot("crossing", 1, 2, window, lineweights=True)
    gpu = os.environ.get("SPDS_QA_GPU") == "1"
    if gpu:
        act("capture", layout="Model", renderer="gpu", bounds=window, view="region",
            aspect_fit=True, max_dimension=1600, include_spatial=False, path=str(out/"crossing-gpu.png"))
    for mode in (["pdf", "cpu", "gpu"] if gpu else ["pdf", "cpu"]):
        img = ink("crossing", mode)
        def band(x, y, visible):
            pixels = region(img, x, (y-.55, y+.55))
            assert pixels.size and bool(pixels.any()) == visible, (mode, x, y, pixels.sum(), visible)
        band((14, 38), 41, False)
        band((58, 84), 41, False)
        band((92, 97), 41, True)
        band((19, 38), 40, True)
        band((107, 111), 101, False)
        # Торец зигзага заканчивается на x=190. Контролируем его и фон
        # отдельно, чтобы толщина штриха не считалась открытой сеткой.
        band((188, 190), 101, True)
        band((191, 194), 101, False)
        band((127, 175), 101, True)
        band((80, 95), 101, True)
        # Сплошная линия под строкой слева, вырез под второй строкой.
        left = region(img, (26, 36), (139.6, 140.4))
        right = region(img, (156, 166), (139.6, 140.4))
        assert left.any(axis=0).mean() > .98, (mode, left.sum())
        assert right.any(axis=0).mean() < .90, (mode, right.sum())
        print(mode, "crossing edges, open centre and plan mark mask OK")


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, partial(scenario, Path(os.environ["SPDS_QA_OUTPUT"]))))
