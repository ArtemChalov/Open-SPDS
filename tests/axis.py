"""Прямые оси SPDS.NET. SPDS_AXIS_SAMPLE указывает на снимок с 1, 2, 3 и А."""
from pathlib import Path
import json
import math
import os
import shutil
import time
import uuid
import xml.etree.ElementTree as ET

from compatibility import run, wait_graphics


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:500])
        return result

    def state():
        return send("state", protocol=1)

    def act(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)

    def field(spec):
        return act("action", name="plugin_dialog", value=spec)["state"]

    def point(x, y):
        return act("input", kind="point", point=[x, y, 0])["state"]

    def lines():
        return {r["handle"]: r["vertices"] for r in send("query", type="LWPOLYLINE")["entities"]
                if len(r["vertices"]) == 2}

    def clear():
        act("select", clear=True)

    def grips(h, count):
        clear()
        act("select", handles=[h])
        for _ in range(90):
            g = {r["grip_id"]: r["point"] for r in send("grips", protocol=1)["plugin_grips"]
                 if r["handle"] == h}
            if len(g) == count:
                return g
            time.sleep(.04)
        raise AssertionError((h, g))

    def marker(h, change=None):
        clear()
        act("select", handles=[h])
        form = act("start", cmd="SPDS_AXIS_EDIT")["state"]["plugin_dialog"]
        assert form, (h, lines())
        values = form["values"]
        if change:
            field("mark=" + change)
            field("submit")
        else:
            field("cancel")
        clear()
        return values["mark"]["Text"], values["both"]["Bool"]

    def hit(h, x, y, r=.25):
        for _ in range(65):
            send("select", clear=True, crossing=True, window=[x-r, y-r, x+r, y+r])
            if state()["selection"] == [h]:
                clear()
                return
            time.sleep(.05)
        raise AssertionError((h, x, y, state()["selection"]))

    def save(name):
        clear()
        dst = out / name
        assert send("save", path=str(dst))["dropped_on_save"] == 0
        return dst

    def reopen(dst):
        nonlocal doc
        send("new")
        send("open", path=str(dst))
        doc = state()["document_id"]

    def plot(scale, name, expected):
        wait_graphics(send)
        for ext in ("svg", "pdf"):
            dst = out / (name + "." + ext)
            act("plot", path=str(dst), paper="A4", orientation="Landscape", layout="Model",
                area="extents", center=True, scale=f"1:{scale}")
            if ext == "pdf":
                assert dst.read_bytes().startswith(b"%PDF-")
            else:
                root = ET.parse(dst)
                labels = ["".join(el.itertext()) for el in root.iter("{http://www.w3.org/2000/svg}text")]
                assert sorted(labels) == sorted(expected), (name, labels)
                # Each default marker consists of four continuous quarter arcs.
                arcs = [el.attrib["d"] for el in root.iter("{http://www.w3.org/2000/svg}path")
                        if el.attrib["d"].count("L") > 40]
                assert len(arcs) == 4*len(labels), (name, len(arcs))
                for d in arcs:
                    assert d.count("M") == 1, (name, d[:65])
                    coords = d.split()
                    dx = abs(float(coords[1])-float(coords[-2]))
                    dy = abs(float(coords[2])-float(coords[-1]))
                    assert abs(dx-5) < .01 and abs(dy-5) < .01, (dx, dy)
                print(name, labels, "continuous arcs, R5", flush=True)

    assert json.loads(proc.stdout.readline())["ready"]
    out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
    out.mkdir(exist_ok=True, parents=True)
    if os.environ.get("SPDS_AXIS_SAMPLE"):
        source = Path(os.environ["SPDS_AXIS_SAMPLE"])
        sample = tmp / "source.dwg"
        shutil.copyfile(source, sample)
        send("open", path=str(sample))
        doc = state()["document_id"]
        old = lines()
        assert set(old) == {"300", "304", "308", "30D"}
        x, y = old["300"][1]
        hit("300", x, y - 25*75, 12)
        hit("300", x+375, y - 25*75, 12)
        hit("304", old["304"][0][0], y + 1000, 12)
        assert not next(d for d in state()["documents"] if d["id"] == doc)["dirty"]
        plot(75, "original-75", ["1", "2", "3", "3", "А"])
        assert marker("30D") == ("А", False)
        assert marker("308") == ("3", True)
        assert marker("300", "Б") == ("1", False)
        assert lines() == old
        act("undo")
        assert marker("300") == ("1", False)
        act("redo")
        assert marker("300") == ("Б", False)
        g = grips("308", 6)
        assert abs(g[35][1] - (y-30*75)) < .001
        act("grip_drag", plugin="local.spds", grip_id=35,
            point=[g[33][0]+750, g[33][1]-750*math.sqrt(3), 0])
        assert abs(grips("308", 6)[35][0]-g[33][0]-1125/math.sqrt(3)-187.5) < .01
        clear()
        act("start", cmd="SPDS_AXIS")
        field("mark=4")
        field("both=true")
        field("submit")
        point(13000, old["300"][0][1])
        point(13000, y)
        act("input", kind="enter")
        new, = set(lines())-set(old)
        assert marker(new) == ("4", True)
        reopen(save("axis-roundtrip.dwg"))
        assert marker(new) == ("4", True)
        assert marker("300") == ("Б", False)
        assert all(math.dist(a, b) < 1e-6 for h in old for a, b in zip(lines()[h], old[h]))
        assert sample.read_bytes() == source.read_bytes()
        print("SPDS.NET import, grips, update and creation OK", flush=True)

    send("new")
    doc = state()["document_id"]
    act("start", cmd="SPDS_AXIS")
    field("mark=A|B")
    assert field("submit")["plugin_dialog"]
    field("cancel")
    act("start", cmd="SPDS_AXIS")
    field("submit")
    point(0, 0)
    point(0, 0)
    act("cancel")
    assert not lines()
    act("start", cmd="SPDS_AXIS")
    field("mark=А")
    field("both=true")
    field("submit")
    point(0, 0)
    point(80, 0)
    point(80, 30)
    point(80, 60)
    act("cancel")
    assert len(lines()) == 3, lines()
    a, b, c = sorted(lines(), key=lambda h: lines()[h][0][1])
    assert [marker(h) for h in [a, b, c]] == [(v, True) for v in "АБВ"]
    assert not any(send("query", type=t)["entities"] for t in ("LINE","TEXT","CIRCLE","INSERT"))
    hit(a, 105, 0)
    hit(a, -10, 5)
    plot(1, "axes-1", list("ААББВВ"))
    for ext in ("dwg", "dxf"):
        reopen(save("axes-1." + ext))
        assert marker(a) == ("А", True)
        assert marker(c) == ("В", True)
        hit(b, 110, 30)
    grips(a, 6)
    act("start", cmd="COPY")
    point(0, 0)
    point(0, 90)
    act("input", kind="enter")
    copied, = set(lines())-{a,b,c}
    assert marker(copied, "Г") == ("А", True)
    assert marker(a) == ("А", True)
    assert marker(copied) == ("Г", True)
    grips(copied, 6)
    act("start", cmd="MOVE")
    point(0, 0)
    point(10, 10)
    assert lines()[copied] == [[10,100],[90,100]]
    hit(copied, 115, 100)
    reopen(save("moved.dwg"))
    assert marker(copied) == ("Г", True)
    assert marker(a) == ("А", True)
    print("Esc, offsets, COPY, MOVE, DWG and DXF OK", flush=True)

    send("new")
    doc = state()["document_id"]
    act("run", cmd="SETVAR INSUNITS 4")
    act("start", cmd="SPDS_AXIS")
    field("mark=7")
    field("both=true")
    field("submit")
    point(0, 0)
    point(8000, 0)
    act("input", kind="enter")
    h, = lines()
    hit(h, 8025, 0)
    wait_graphics(send)
    act("run", cmd="CANNOSCALE 1:100")
    act("run", cmd="REGEN")
    assert abs(send("header")["annotation_scale_value"] - .01) < 1e-10
    hit(h, 10500, 0, 20)
    hit(h, -1000, 500, 20)
    plot(100, "axes-100", ["7", "7"])
    reopen(save("axes-100.dwg"))
    hit(h, 10500, 0, 20)
    assert marker(h) == ("7", True)
    print("1:100 scale and reopen OK", flush=True)
    grips(h, 6)
    act("start", cmd="ROTATE")
    point(0, 0)
    point(0, 1000)
    clear()
    assert math.dist(lines()[h][1], [0,8000]) < .01, lines()
    hit(h, 0, 10500, 20)
    g = grips(h, 6)
    act("grip_drag", plugin="local.spds", grip_id=33, point=[0, 9200, 0])
    assert abs(grips(h, 6)[33][1]-9200) < .001
    act("grip_drag", plugin="local.spds", grip_id=34, point=[0, 10700, 0])
    assert abs(grips(h, 6)[34][1]-10700) < .001
    clear()
    hit(h, 0, 11200, 20)
    print("ROTATE, extension and reach OK", flush=True)


if __name__ == "__main__":
    run(check)
