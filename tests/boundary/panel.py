"""Граничные формы. Обычная запись, свойства, копии, отмена и листы API 106."""
import os
from pathlib import Path
import sys
import time
import xml.etree.ElementTree as ET

import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from compatibility import wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"])
commands = ["HATCH", "WATER", "GROUND", "HEAT", "BAND"]
key = "spds.net.boundingform"


def records(path, layout="Model"):
    doc = ezdxf.readfile(path)
    cat = [v.value for v in doc.rootdict[key].tags]
    assert cat[0].startswith("tp18|id19|nmГраничные формы|")
    default = doc.rootdict["spds.net.defstyles"].tags[0].value.split("|")[19]
    ids = {s.split("|")[1][2:] for s in cat}
    assert default in ids
    results = {}
    for p in doc.layouts.get(layout).query("LWPOLYLINE"):
        if not p.has_extension_dict or key not in p.get_extension_dict():
            continue
        ext = p.get_extension_dict()
        assert p.get_xdata("SPDS.NET")[0].value == "SPDS.NET"
        assert ext["spds.net.app"].tags[0].value == 18
        raw = ext[key].tags[0].value
        assert raw.startswith("xd18|si") and "|vr1|ft" in raw
        assert raw.split("|")[1][2:] in ids
        results[p.dxf.handle] = (raw, list(p.get_points("xyb")), p.closed)
    return results


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def init(k=1):
        fresh()
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd=f"CANNOSCALE 1:{k}")

    def write(stem, layout="Model"):
        dwg = save(stem+".dwg", settle=True)
        fresh(dwg)
        data = records(save(stem+".dxf", settle=True), layout)
        if layout != "Model":
            act("layout_activate", name=layout)
        return data

    def change(h, *values):
        clear()
        act("select", handles=[h])
        data = start("BOUNDARY_EDIT")
        if values:
            submit(*values)
        else:
            field("cancel")
        clear()
        return data

    def create(i, pts, side, k=1, *values):
        before = set(model())
        data = start(commands[i])
        assert data["ft"]["Choice"]["index"] == i
        assert "source_style" in data
        assert {k for k in ("bh","wl","gh","th","hh") if k in data} == {("bh","wl","gh","th","hh")[i]}
        submit(*values)
        for p in [*pts, None, side]:
            point(p, k)
        h, = set(model()) - before
        return h

    def palette(handles):
        clear()
        act("select", handles=handles)
        for _ in range(80):
            props = act("properties")
            for part in props.values():
                if isinstance(part, list):
                    for section in part:
                        if (isinstance(section, dict) and section.get("title") == "СПДС · Граничные формы"
                                and len(section.get("targets", handles)) == len(handles)):
                            return str(section)
            time.sleep(.025)
        raise AssertionError(str(props)[-400:])

    # Дополнительная сверка копий, сохранённых без правок в AutoCAD.
    if returned := os.environ.get("SPDS_BOUNDARY_RETURNED"):
        for stem in ["QA-Forms-100", "QA-Copies", "QA-Converted", "QA-SheetEdit", "QA-Arcs"]:
            layout = "Контуры" if stem == "QA-SheetEdit" else "Model"
            fresh(Path(returned)/(stem+".dwg"))
            if layout != "Model":
                act("layout_activate", name=layout)
            actual = records(save(stem+"-back.dxf", settle=True), layout)
            assert actual == records(Path(returned)/(stem+".dxf"), layout), stem
            for h, (raw, _, _) in actual.items():
                assert "|ft"+str(change(h)["ft"]["Choice"]["index"])+"|" in raw
            print(stem, "AutoCAD round trip OK", len(actual), flush=True)
        return

    init()
    for cmd in commands:
        start(cmd)
        field("cancel")
    start("HATCH")
    submit()
    point((0, 0))
    point((20, 0))
    point(None)
    point((10, 0))
    assert not model()
    act("cancel")
    # Превышение лимита графики не оставляет ни владельца, ни части узора.
    start("BAND")
    submit()
    point((0, 0))
    point((5000, 0))
    point(None)
    point((0, 10))
    assert not model()
    act("cancel")
    print("Cancel, side on contour and oversized pattern OK", flush=True)

    for k in (1, 100):
        init(k)
        hs = []
        for i in range(5):
            y = 145 - 30*i
            hs.append(create(i, [(10, y), (65, y), (65, y-13)], (33, y+5), k))
            create(i, [(105, y), (155, y), (155, y-13)], (114, y-5), k)
            args = {0: ["bf=0.5"], 2: ["ga=0.5"]}.get(i, [])
            create(i, [(195, y), (245, y+10), (245, y-12)], (220, y+10), k, *args)
        act("run", cmd=f"LINE 0,{52*k} {260*k},{119*k}")
        data = write(f"QA-Forms-{k}")
        assert len(data) == 15
        for i, h in enumerate(hs):
            assert f"|ft{i}|sd0|" in data[h][0]
            assert len(grips(h)) == 3
        for h, label in zip(hs, ["Штриховка · шаг", "Гидроизоляция · пробел", "Грунт · шаг",
                                 "Коэффициент шага", "Полоса · шаг"]):
            assert label in palette([h])
        combined = palette(hs)
        assert "Сторона" in combined and "Масштаб" in combined and "Грунт · шаг" not in combined
        clear()
        plot(f"forms-{k}", k, 0, [0, 0, 265*k, 165*k])
        assert len(list(ET.parse(out/f"forms-{k}.svg").iter("{http://www.w3.org/2000/svg}path"))) > 200
        print("DWG 15 forms, crossing and plot", k, flush=True)

    h = hs[0]
    change(h, "bh=6", "bf=0.25", "sd=1", "ft=3")
    assert change(h)["ft"]["Choice"]["index"] == 3
    change(h, "th=8", "ts=1.25", "tr=0.15", "ft=0")
    assert change(h)["bh"]["Number"] == 6
    new = write("QA-Repeated")
    assert "|ft0|sd1|bp0|bh6|bs4.5|bf0.25|" in new[h][0] and "|th8|ts1.25|tr0.15|" in new[h][0]
    assert all(new[x] == data[x] for x in data if x != h)
    for i, src in enumerate(hs):
        before = model()
        g = grips(src)
        x, y, _ = g[101]
        act("grip_drag", plugin="local.spds", grip_id=101, point=[x+200, y+50, 0])
        assert model()[src] != before[src]
        clear()
        act("undo")
        assert model() == before
        act("redo")
        assert model()[src] != before[src]
        grips(src)
        act("start", cmd="COPY")
        point((0, 0))
        point((0, 20000))
        point(None)
        twin, = set(model()) - set(before)
        change(twin, "ft=4", "hs=50", "us=1.5", "an=false")
        assert change(src)["us"]["Number"] == 1
        assert change(twin)["us"]["Number"] == 1.5
    assert len(write("QA-Copies")) == 20
    print("5 grips, undo, redo, independent copies, type and side OK", flush=True)

    init()
    for cmd, p in [("PLINE 5,60 45,60 60,72", None), ("RECTANG 80,40 118,70", (80, 52))]:
        before = set(model())
        act("run", cmd=cmd)
        h, = set(model())-before
        if p:
            act("start", cmd="SPDS_BOUNDARY_POLY")
            point(p)
        else:
            act("select", handles=[h])
            assert start("BOUNDARY_POLY")["sd"]["Choice"]["index"] == 1
        submit()
        clear()
        assert set(model()) == before | {h}
        act("undo")
        assert h in model()
        assert not ezdxf.readfile(
            save("undo-"+h+".dxf", settle=True)).entitydb[h].has_xdata("SPDS.NET")
        act("redo")
        assert change(h)["sd"]["Choice"]["index"] == 1
    assert sorted(x[2] for x in write("QA-Converted").values()) == [False, True]
    plot("converted", 1, 0, [0, 0, 150, 100])
    print("Open and closed polyline, handles, undo, redo OK", flush=True)

    arcs = ezdxf.new("R2018", units=4)
    for i in range(5):
        for j in range(2):
            x, y = 120*j, i*60+32
            arcs.modelspace().add_lwpolyline([(x, y, 0.5), (x+80, y, 0)], format="xyb")
    arcs.saveas(out/"arcs.dxf")
    fresh(out/"arcs.dxf")
    act("run", cmd="CANNOSCALE 1:1")
    for h, obj in model().items():
        x, y = obj["vertices"][0]
        clear()
        act("select", handles=[h])
        start("BOUNDARY_POLY")
        submit(f"ft={round((y-32)/60)}", f"sd={round(x/120)}")
        clear()
    data = write("QA-Arcs")
    assert len(data) == 10 and all(v[1][0][2] == 0.5 for v in data.values())
    plot("arcs", 1, 0, [-10, 0, 210, 290])
    paths = [p.get("d") for p in ET.parse(out/"arcs.svg").iter("{http://www.w3.org/2000/svg}path")]
    assert sum(" C " in d for d in paths) == 43
    print("Arc owners, five types, both sides and 43 arcs OK", flush=True)

    init()
    start("STYLE")
    field("style_page=9")
    field("button=boundary_copy")
    field("boundary_nm=Проверка 18")
    for spec in ["bh=6", "bs=8", "ba=0.25", "wg=5", "wt=1", "wl=12", "ga=0.3",
                 "gh=3", "gs=5", "ts=1.25", "th=9", "tr=0.15", "dh=7", "ds=3"]:
        field("boundary_"+spec)
    field("button=boundary_default")
    submit()
    h = create(0, [(5, 65), (65, 65)], (40, 85))
    assert change(h)["source_style"]["Choice"]["text"] == "Проверка 18"
    raw = write("QA-Style")[h][0]
    assert "|bh6|bs8|bf0.25|wl12|ws5|ww1|gh3|gs5|ga0.3|th9|ts1.25|tr0.15|hh7|hs3|" in raw, raw
    print("Custom default style, all parameters and defstyles OK", flush=True)

    # При смене стиля до ОК остаются выбранные сторона и тип.
    change(h, "sd=1", "ft=1", "source_style=0")
    assert change(h)["ws"]["Number"] == 6 and change(h)["sd"]["Choice"]["index"] == 1
    change(h, "source_style=1", "ft=0", "sd=0")
    assert change(h)["bh"]["Number"] == 6
    act("run", cmd="CANNOSCALE 1:100")
    act("layout_create", name="Контуры", viewport=False)
    act("layout_activate", name="Контуры")
    assert start("FRAME")["sync_page"]["Bool"]
    submit("type=0", "size=0", "code=QA-18")
    sheet = [create(i, [(30, 40+30*i), (124, 40+30*i)], (60, 50+30*i)) for i in range(5)]
    data = write("QA-Sheet", "Контуры")
    assert set(sheet) == set(data)
    for ext in ["pdf", "svg"]:
        wait_graphics(act)
        act("plot", path=str(out/("sheet."+ext)), layout="Контуры")
    act("capture", layout="Контуры", view="region", bounds=[0, 0, 420, 297], renderer="cpu",
        max_dimension=1200, aspect_fit=True, include_spatial=False, path=str(out/"sheet.png"))
    paths = [p.get("d") for p in ET.parse(out/"sheet.svg").iter("{http://www.w3.org/2000/svg}path")]
    for y in range(137, 258, 30):
        assert any(f"M 30 {y} L 124 {y}" in d for d in paths), y
    change(sheet[2], "sd=1", "gs=6")
    assert "|gs6|" in write("QA-SheetEdit", "Контуры")[sheet[2]][0]
    print("Paper space, print and edit OK", flush=True)

if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, scenario))
