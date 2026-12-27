"""Обрывы в API 106. Запуск с временным профилем через совместимый редактор."""
import math
import os
from functools import partial
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run

CASES = [
    ("BREAK_AREA", [(15, 105), (75, 65)]),
    ("BREAK", [(15, 42), (75, 30), (39, 15)]),
    ("WAVE_GAP", [(95, 105), (95, 60), (115, 77)]),
    ("WAVE", [(143, 17), (95, 17), (111, 38)]),
    ("GAP", [(157, 60), (157, 105), (182, 91)]),
    ("CYLINDER", [(225, 105), (225, 60), (248, 77)]),
]


def scenario(out, fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def draw(cmd, pts, k):
        before = model()
        act("start", cmd="SPDS_" + cmd)
        for p in pts:
            point(p, k)
        h, = set(model()) - set(before)
        return h

    def init(k):
        fresh()
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd=f"CANNOSCALE 1:{k}")

    def strokes(name):
        svg = out / (name + ".svg")
        return {p.get("d") for p in ET.parse(svg).iter("{http://www.w3.org/2000/svg}path")}

    # На листе A3 окно имеет начало (80, 208.5) в координатах SVG.
    for k in [1, 100]:
        init(k)
        for x in range(0, 261, 10):
            act("run", cmd=f"LINE {x*k},0 {x*k},{120*k}")
        for y in range(0, 121, 10):
            act("run", cmd=f"LINE 0,{y*k} {260*k},{y*k}")
        act("run", cmd=f"CIRCLE {169*k},{75*k} {18*k}")
        act("run", cmd=f"LINE {161*k},{62*k} {167*k},{69*k}")
        base = model()
        assert len(base) == 42
        hs = [draw(cmd, pts, k) for cmd, pts in CASES]
        print(k, hs, flush=True)
        for i, h in enumerate(hs):
            assert len(grips(h)) == (8 if i == 0 else 6)
        clear()
        dwg = save(f"QA-Breaks-{k}.dwg")
        fresh(dwg)
        verify(hs)
        assert len(model()) == 48
        for h, obj in base.items():
            for key in ["start", "end", "center", "radius"]:
                assert model()[h].get(key) == obj.get(key)
        window = [-5*k, -5*k, 265*k, 125*k]
        plot(f"breaks-{k}", k, 0, window, lineweights=False)
        plot(f"breaks-{k}-weights", k, 0, window, lineweights=True)
        paths = strokes(f"breaks-{k}")
        # Временные фоновые многоугольники и точная отсечка штриха
        # нужны одновременно. Проверяем оба механизма в SVG.
        masks = [p for p in ET.parse(out / f"breaks-{k}.svg").iter("{http://www.w3.org/2000/svg}path")
                 if p.get("fill") == "#ffffff" and p.get("stroke") == "none"]
        assert len(masks) >= len(hs)

        # Совпадающий торец отсекается. При пересечении с кромкой под
        # маской остаётся полный отрезок, включая короткий внутри разрыва.
        assert "M 175 148.5 L 195 148.5" not in paths
        assert "M 290 208.5 L 290 88.5" in paths
        assert "M 241 146.5 L 247 139.5" in paths
        assert "M 237 128.5 L 232 127.25" in paths
        save(f"QA-Breaks-{k}.dxf")
        h = hs[4]
        assert edit(h)["ha"]["Number"] == 90
        grips(h)
        act("grip_drag", plugin="local.spds", grip_id=102, point=[182*k, 51*k, 0])
        clear()
        data = edit(h)
        assert math.isclose(data["hl"]["Number"], 54*k), data
        assert math.isclose(data["hh"]["Number"], math.hypot(25, 9)*k), data
        edit(h, "fl=1", "ft=1", "an=false")
        assert edit(h)["ft"]["Choice"]["index"] == 1
        fresh(save(f"QA-Breaks-{k}-edit.dwg"))
        assert edit(h)["fl"]["Choice"]["index"] == 1
        assert len(model()) == 48
        plot(f"breaks-{k}-edit", k, 0, window, lineweights=False)

    # После удаления последней маски должны вернуться обе линии,
    # в том числе отрезок, ранее целиком лежавший в разрыве.
    fresh(dwg)
    act("select", handles=hs)
    act("start", cmd="ERASE")
    assert set(model()) == set(base)
    plot("breaks-erased", k, 0, window, lineweights=False)
    plain = strokes("breaks-erased")
    assert "M 241 146.5 L 247 139.5" in plain
    assert "M 290 208.5 L 290 88.5" in plain
    act("undo")
    plot("breaks-undo", k, 0, window, lineweights=False)
    assert strokes("breaks-undo") == paths
    act("redo")
    plot("breaks-redo", k, 0, window, lineweights=False)
    assert strokes("breaks-redo") == plain
    init(1)
    act("start", cmd="SPDS_BREAK")
    for p in [(2, 2), (2, 2), (20, 2), (6, 2)]:
        point(p)
    act("cancel")
    assert not model()
    start("STYLE")
    field("style_page=7")
    field("button=break_copy")
    field("break_nm=Обрыв А")
    field("break_zh=13")
    field("break_zl=8")
    field("break_oh=2")
    field("break_wa=7")
    field("button=break_default")
    submit()
    for x in range(0, 100, 5):
        act("run", cmd=f"LINE {x},0 {x},60")
    h = draw(*CASES[1], 1)
    fresh(save("QA-Breaks-style.dwg"))
    data = edit(h)
    assert data["source_style"]["Choice"]["text"] == "Обрыв А"
    assert not set(data).intersection({"ln", "ht", "of", "wr"})
    act("select", handles=[h])
    data = start("BREAK_EDIT")
    assert "dh" not in data and "hh" in data
    field("cancel")
    clear()

    def style_plot(name):
        plot(name, 1, 0, [-5, -5, 265, 125], lineweights=False)
        return strokes(name)

    original = style_plot("breaks-style")
    start("STYLE")
    field("style_page=7")
    submit("break_zl=9", "break_oh=5")
    updated = style_plot("breaks-style2")
    assert updated != original
    act("undo")
    assert style_plot("breaks-style-undo") == original
    act("redo")
    fresh(save("QA-Breaks-style-edited.dwg"))
    assert style_plot("breaks-style-reopen") == updated
    raw = save("QA-Breaks-style-check.dxf").read_bytes()
    assert b"|oh5|zl9|zh13" in raw and b"|ln8|ht13|" in raw
    area = draw(*CASES[0], 1)
    data = edit(area)
    assert "dh" in data and "hh" not in data
    edit(area, "dh=7", "dv=13")
    edit(h, "sd=0", "ha=65", "hh=16", "hl=36")
    fresh(save("QA-Breaks-parameters.dwg"))
    data = edit(area)
    assert (data["dh"]["Number"], data["dv"]["Number"]) == (7, 13)
    data = edit(h)
    assert data["sd"]["Choice"]["index"] == 0
    assert math.isclose(data["ha"]["Number"], 65)
    assert (data["hh"]["Number"], data["hl"]["Number"]) == (16, 36)
    print("Six commands, grips, exchange, edits, style OK", flush=True)


if __name__ == "__main__":
    def panel(proc, tmp):
        out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
        check(proc, tmp, partial(scenario, out))

    run(panel)
