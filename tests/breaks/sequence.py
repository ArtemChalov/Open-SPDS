"""Последовательные правки. Контрольные значения сняты в СПДС.NET в AutoCAD 2024."""
import math
import sys
import time
from pathlib import Path

import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run


# Указаны точки курсора на пересечениях сетки, не итоговые координаты ручек.
DRAGS = [(102, 40, 90), (103, 100, 90), (105, 80, 80), (100, 20, 50),
         (101, 120, 60), (104, 60, 60), (102, 10, 90), (105, 60, 40)]
# Две вершины полилинии, hh, ha, hl и концы дальней кромки после записи DWG.
REFERENCE = {
    2: ((30, 55), (110, 55), "22.3606797749979", "1.10714871779409", "60",
        (40, 75), (100, 75)),
    6: ((10, 55), (110, 65), "32.0156211871642", "1.10714871779409", "60",
        (21.3974115525855, 84.9182053255370), (81.0996429651849, 90.8884284667969)),
    8: ((10, 55), (110, 65), "23.6843635214652", "1.44977196549032", "70.8351908975414",
        (10.5057579255590, 78.6789629067163), (80.9894072442368, 85.7273278385841)),
}


def records(path):
    doc = ezdxf.readfile(path)
    lines, objects = {}, {}
    for e in doc.modelspace():
        h = e.dxf.handle
        if e.dxftype() == "LINE":
            lines[h] = (tuple(e.dxf.start), tuple(e.dxf.end))
            continue
        assert e.dxftype() == "LWPOLYLINE" and len(e) == 2 and not e.closed
        assert e.get_xdata("SPDS.NET") == [(1000, "SPDS.NET")]
        data = e.get_extension_dict()
        assert list(data["spds.net.app"].tags) == [(90, 27)]
        tag, = data["spds.net.break"].tags
        assert tag.code == 1
        objects[h] = (tag.value, [tuple(p[:2]) for p in e.get_points()])
    catalog = [tuple(doc.rootdict[name].tags) for name in ("spds.net.break", "spds.net.defstyles")]
    return lines, objects, catalog


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def style(name, zh, zl, oh, wa, us):
        start("STYLE")
        field("style_page=7")
        field("button=break_copy")
        submit(f"break_nm={name}", f"break_zh={zh}", f"break_zl={zl}", f"break_oh={oh}",
               f"break_wa={wa}", f"break_us={us}", "button=break_default")

    def draw(cmd, pts, *settings):
        old = set(model())
        act("start", cmd="SPDS_" + cmd)
        for p in pts:
            point(p)
        h, = set(model()) - old
        edit(h, *settings)
        return h

    def positions(h, expected):
        for _ in range(25):
            g = grips(h)
            if len(g) == len(expected) and all(
                    math.dist(g[i][:2], p) < 1e-8 for i, p in enumerate(expected, 100)):
                return
            clear()
            time.sleep(.025)
        raise AssertionError((g, expected))

    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    for x in range(0, 261, 10):
        act("run", cmd=f"LINE {x},0 {x},160")
    for y in range(0, 161, 10):
        act("run", cmd=f"LINE 0,{y} 260,{y}")
    style("Косые А", 13, 8, 2, 7, 1.25)
    h = draw("CYLINDER", [(30, 55), (110, 55), (35, 40)],
             "fl=2", "ha=126.869897645844", "hh=25", "hl=110")
    draw("GAP", [(34, 124), (105, 143), (42, 90)], "ha=62", "hl=92", "hh=23")
    draw("WAVE_GAP", [(18, 34), (116, 23), (42, 12)], "hl=76", "ha=68", "hh=18")
    style("Косые Б", 7.5, 12, 4.5, 4, .75)
    area = draw("BREAK_AREA", [(161, 142), (235, 111)], "dh=6", "dv=9")
    draw("CYLINDER", [(227, 92), (145, 78), (178, 49)], "fl=2", "ha=56", "hl=64", "hh=23")
    draw("GAP", [(146, 11), (188, 38), (137, 33)], "ha=125", "hl=61", "hh=17", "an=false")
    draw("WAVE", [(249, 20), (199, 35), (237, 47)], "ha=107", "hl=30", "hh=13")
    fresh(save("QA-Chain.dwg"))
    grid, initial, styles = records(save("QA-Chain.dxf"))
    assert len(grid) == 44 and len(initial) == 7
    assert len(styles[0]) == 3
    sid = styles[0][1].value.split("|")[1][2:]
    for i, (gid, x, y) in enumerate(DRAGS, 1):
        grips(h)
        act("grip_drag", plugin="local.spds", grip_id=gid, point=[x, y, 0])
        clear()
        if i not in REFERENCE:
            continue
        a, b, hh, ha, hl, c, d = REFERENCE[i]
        expected = (f"xd27|si{sid}|ft2|fl2|ln8|ht13|hh{hh}|of2|wr7|irFalse|dh10|dv10|"
                    f"sd0|ha{ha}|hl{hl}|anTrue|us1.25")
        fresh(save(f"QA-Step-{i}.dwg"))
        under, current, catalog = records(save(f"QA-Step-{i}.dxf"))
        assert under == grid and catalog == styles and set(current) == set(initial)
        assert all(current[key] == initial[key] for key in initial if key != h)
        assert current[h][0] == expected, (i, current[h][0], expected)
        mid = lambda p, q: tuple((s+t)/2 for s, t in zip(p, q))
        positions(h, [a, b, c, d, mid(a, b), mid(c, d)])
        print("SPDS.NET", i, expected, flush=True)

    window = [-5, -5, 265, 165]
    plot("chain", 1, 0, window, lineweights=True)
    # Выбор стиля после редактирования других полей в том же окне.
    edit(h, "ha=63.5", "hh=18.75", "hl=89.75", "ft=1", "fl=1", "sd=1", "source_style=2")
    edit(area, "dh=5.25", "dv=10.75", "source_style=1")
    act("undo")
    assert edit(area)["dh"]["Number"] == 6
    act("redo")
    fresh(save("QA-Restyle.dwg"))
    data = edit(h)
    assert data["source_style"]["Choice"]["text"] == "Косые Б"
    for key in ("ft", "fl", "sd"):
        assert data[key]["Choice"]["index"] == 1, data[key]
    for key, value in [("ha", 63.5), ("hh", 18.75), ("hl", 89.75), ("us", .75)]:
        assert math.isclose(data[key]["Number"], value), data[key]
    data = edit(area)
    assert data["source_style"]["Choice"]["text"] == "Косые А"
    assert [data[k]["Number"] for k in ("dh", "dv", "us")] == [5.25, 10.75, 1.25]
    under, changed, catalog = records(save("QA-Restyle.dxf"))
    assert catalog == styles and under == grid and set(changed) == set(current)
    assert {key for key in current if changed[key] != current[key]} == {h, area}
    assert all(changed[key][1] == current[key][1] for key in current)
    assert "|ln12|ht7.5|hh18.75|of4.5|wr4|" in changed[h][0]
    assert "|ln8|ht13|hh0|of2|wr7|" in changed[area][0]
    plot("chain-restyle", 1, 0, window, lineweights=True)
    print("8 successive drags, 3 DWG checkpoints, 2 style changes, undo/redo OK", flush=True)


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, scenario))
