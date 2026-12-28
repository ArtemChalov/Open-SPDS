"""Рамка на плане в отдельном процессе Open CAD Studio --serve."""
import json
import math
import time
import uuid
from compatibility import run


def scenario(cmd, query, grips):
    def form(op):
        dialog = cmd("start", cmd=op)["plugin_dialog"]
        controls = [next(iter(c.values()))["id"] for r in dialog["rows"] for c in r["controls"]
                    if "Label" not in c]
        assert controls == ["scale", "value", "height", "font", "digits"], dialog
        return dialog["values"]

    def field(spec):
        return cmd("action", name="plugin_dialog", value=spec)

    def point(x, y):
        return cmd("input", kind="point", point=[x, y, 0])

    def refs():
        return sorted(query("INSERT"), key=lambda r: r["position"][0])

    def check(ref, value, height):
        label, = [t for t in query("TEXT") if t["space"] == ref["block"]]
        assert label["text"] == value and abs(label["height"] - height) < 1e-7, label
        assert not ref["attribute_children"]
        frame = [l for l in query("LINE") if l["space"] == ref["block"]]
        assert len(frame) == 4
        pts = [tuple(l["start"]) for l in frame]
        w, h = max(x for x, _, _ in pts), max(y for _, y, _ in pts)
        assert set(pts) == {(0,0,0), (w,0,0), (0,h,0), (w,h,0)}
        assert h > height and w > 0
        return w, h

    def select(ref):
        cmd("select", handles=[ref["handle"]])
        for _ in range(140):
            gs = [g for g in grips() if g["grip_id"] == 14 and g["handle"] == ref["handle"]]
            if gs:
                return gs[0]
            time.sleep(.025)
        raise AssertionError(("Нет ручки поворота", ref))

    def drag(target):
        cmd("grip_drag", plugin="local.spds", grip_id=14, point=target)
        time.sleep(.2)

    cmd("run", cmd="CANNOSCALE 1:100")
    values = form("SPDS_LEVEL_PLAN_OPEN")
    assert values["height"]["Number"] == 5 and values["scale"]["Number"] == 100
    field("value=2.130")
    field("submit")
    cmd("cancel")
    assert not refs()
    form("SPDS_LEVEL_PLAN_OPEN")
    field("value=6.440")
    field("submit")
    point(2000, 1000)
    original, = refs()
    w, h = check(original, "+6,440", 500)
    base = original["position"]
    x, y, z = base
    assert math.dist(base, [2000-w/2, 1000-h/2, 0]) < 1e-7
    g = select(original)
    assert g["shape"] == "Circle" and math.dist(g["point"], [x+w, y, z]) < 1e-6
    drag([x, y+1000, z])
    turned, = refs()
    assert turned["position"] == base and abs(turned["rotation_deg"]-90) < 1e-7, turned
    assert turned["block"] == original["block"]
    cmd("undo")
    assert refs() == [original]
    cmd("redo")
    assert refs() == [turned]
    select(turned)
    cmd("property", field="rotation", value="30")
    rotated, = refs()
    assert rotated["position"] == base and abs(rotated["rotation_deg"]-30) < 1e-7, rotated
    assert check(rotated, "+6,440", 500) == (w, h)
    for _ in range(50):
        g = select(rotated)
        if math.dist(g["point"], [x+w*math.cos(math.pi/6), y+w*.5, z]) < 1e-5:
            break
        time.sleep(.04)
    else:
        raise AssertionError(("Угол ручки", g))
    print("centre placement, base, rotation grip, Undo/Redo, Properties Rotation OK", flush=True)

    d = form("SPDS_LEVEL_SETTINGS")
    assert d["value"]["Text"] == "+6.440"
    field("value=6,425")
    assert field("submit")["plugin_dialog"]
    field("cancel")
    assert refs() == [rotated] and check(rotated, "+6,440", 500) == (w, h)
    select(rotated)
    form("SPDS_LEVEL_SETTINGS")
    for v in ("value=-12.345", "height=4", "font=GOST-2.304_Type-B_italic", "scale=50", "submit"):
        field(v)
    edited, = refs()
    assert edited["position"] == base and edited["rotation_deg"] == rotated["rotation_deg"]
    assert check(edited, "-12,345", 200)[0] < w
    cmd("undo")
    assert check(refs()[0], "+6,440", 500) == (w, h)
    cmd("redo")
    check(refs()[0], "-12,345", 200)
    d = form("SPDS_LEVEL_PLAN_OPEN")
    assert d["font"]["Choice"]["text"] == "GOST-2.304_Type-B_italic" and d["height"]["Number"] == 4, d
    field("cancel")
    select(edited)
    cmd("start", cmd="COPY")
    point(0, 0)
    point(3000, 0)
    cmd("input", kind="enter")
    first, copy = refs()
    assert first["block"] == copy["block"]
    select(copy)
    drag([copy["position"][0]+2000, y, z])
    first, copy = refs()
    assert first == edited and abs(copy["rotation_deg"]) < 1e-6
    select(copy)
    d = form("SPDS_LEVEL_SETTINGS")
    assert d["scale"]["Number"] == 50 and d["value"]["Text"] == "-12.345", d
    for v in ("value=0", "height=5", "font=Standard", "scale=100", "submit"):
        field(v)
    first, copy = refs()
    assert first == edited and first["block"] != copy["block"], refs()
    check(first, "-12,345", 200)
    check(copy, "+0,000", 500)
    cmd("select", clear=True)
    print("style, value, height, scale, validation, cancel and COPY OK", flush=True)
    return refs, select, form, field, check


def check_serve(proc, tmp):
    def send(op, **params):
        proc.stdin.write(json.dumps(dict(op=op, **params))+"\n")
        proc.stdin.flush()
        r = json.loads(proc.stdout.readline())
        assert r["ok"], (op, str(r)[:500])
        return r

    def cmd(op, **params):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **params)["state"]

    assert json.loads(proc.stdout.readline())["ready"]
    send("new")
    doc = send("state", protocol=1)["document_id"]
    refs, select, form, field, check = scenario(cmd, lambda k: send("query", type=k)["entities"],
                                              lambda: send("grips", protocol=1)["plugin_grips"])
    for ext in ("dwg", "dxf"):
        path = str(tmp / ("plan." + ext))
        assert not send("save", path=path)["dropped_on_save"]
        send("open", path=path)
        doc = send("state", protocol=1)["document_id"]
        a, b = refs()
        check(a, "-12,345", 200)
        check(b, "+0,000", 500)
        assert abs(a["rotation_deg"]-30) < 1e-6
        select(a)
        d = form("SPDS_LEVEL_SETTINGS")
        assert d["scale"]["Number"] == 50 and d["font"]["Choice"]["text"] == "GOST-2.304_Type-B_italic"
        field("value=2.5")
        field("submit")
        check(refs()[0], "+2,500", 200)
        cmd("undo")
        check(refs()[0], "-12,345", 200)
        print(ext, "reopen and editing OK")
    cmd("select", clear=True)
    # Проверяем выравнивание на тех же блоках после повторного открытия DXF.
    a, b = refs()
    cmd("start", cmd="SPDS_LEVEL_ALIGN")
    for mark in (a,b):
        cmd("input", kind="point", point=mark["position"])
    cmd("input", kind="enter")
    check(refs()[1], "-12,345", 500)
    cmd("undo")
    check(refs()[1], "+0,000", 500)
    print("recalculate and undo OK")


if __name__ == "__main__":
    run(check_serve)
