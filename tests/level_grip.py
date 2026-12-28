"""Серия отметок с собственным нулём в изолированном Open CAD Studio --serve."""
import json
import time
import uuid
from compatibility import run


def check(proc, tmp):
    def send(op, **params):
        proc.stdin.write(json.dumps(dict(op=op, **params)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:550])
        return result

    def cmd(op, **params):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **params)["state"]

    def refs():
        return sorted(send("query", type="INSERT")["entities"], key=lambda e: e["position"][0])

    def values():
        return [r["attributes"]["LEVEL"] for r in refs()]

    def point(x, y):
        return cmd("input", kind="point", point=[x, y, 0])

    def enter():
        return cmd("input", kind="enter")

    def options():
        cmd("start", cmd="SPDS_LEVEL_OPEN")
        return enter()["plugin_dialog"]["values"]

    def field(value):
        return cmd("action", name="plugin_dialog", value=value)

    def select(ref):
        cmd("select", handles=[ref["handle"]])
        for _ in range(100):
            g = {r["grip_id"]: r["point"] for r in send("grips", protocol=1)["plugin_grips"]
                 if r["handle"] == ref["handle"]}
            if len(g) == 3 and g[11] == ref["position"]:
                return g
            time.sleep(.025)
        raise AssertionError((g, ref))

    def drag(k, x, y):
        cmd("grip_drag", plugin="local.spds", grip_id=k, point=[x, y, 0])
        time.sleep(.15)

    def lines(r):
        return [(l["start"], l["end"]) for l in send("query", type="LINE")["entities"]
                if l["space"] == r["block"]]

    def shelf(r):
        length, = [abs(b[0]-a[0]) for a, b in lines(r) if a[1] == b[1] != 0]
        return length

    def edit(ref, *entries):
        select(ref)
        state = cmd("start", cmd="SPDS_LEVEL_SETTINGS")
        assert "value" in state["plugin_dialog"]["values"]
        for entry in entries:
            field(entry)
        return field("submit")

    print(json.loads(proc.stdout.readline())["version"])
    send("new")
    doc = send("state", protocol=1)["document_id"]
    state = cmd("start", cmd="SPDS_LEVEL_OPEN")
    assert not state["plugin_dialog"]
    for x, y, dx, dy, label in [(0, 100, 25, 30, "+0,000"), (100, 1850, -25, -10, "+1,750"),
                                (200, -150, 25, 10, "-0,250")]:
        assert label in point(x, y)["command"]["prompt"]
        assert label in point(x+dx, y+1)["command"]["prompt"]
        state = point(x+dx, y+dy)
        assert state["command"] and values()[-1] == label, (values(), state["command"])
    assert not enter()["command"]
    assert ([0, 0, 0], [27, 0, 0]) in lines(refs()[0]), lines(refs()[0])
    assert ([0, 0, 0], [-27, 0, 0]) in lines(refs()[1])
    cmd("start", cmd="SPDS_LEVEL_OPEN")
    point(0, 0)
    point(10, 0)
    cmd("cancel")
    assert len(refs()) == 3
    print("series, enter, cancel, projection OK")

    original = refs()[0]
    g = select(original)
    assert g[12] == [25, 100, 0] and g[13][1] > 100, g
    drag(11, 5, 2100)
    moved = refs()[0]
    assert moved["position"] == [5, 2100, 0] and values()[0] == "+2,000", moved
    cmd("run", cmd="UNDO")
    assert refs()[0] == original, refs()[0]
    cmd("run", cmd="REDO")
    assert refs()[0] == moved
    select(moved)
    drag(12, -30, 2000)
    assert ([0, 0, 0], [-37, 0, 0]) in lines(refs()[0]), lines(refs()[0])
    g = select(refs()[0])
    assert g[13][0] < -30, g
    drag(13, 30, 2080)
    assert select(refs()[0])[13][1] < 2100
    print("three grips, reflection, undo/redo OK")

    first = refs()[0]
    cmd("start", cmd="COPY")
    point(0, 0)
    point(400, 0)
    enter()
    copy = refs()[-1]
    assert copy["block"] == first["block"]
    select(copy)
    drag(11, 405, -900)
    assert refs()[0] == first and values()[-1] == "-1,000", refs()[-1]
    assert refs()[-1]["block"] != first["block"]
    cmd("run", cmd="UNDO")
    assert refs()[-1] == copy
    cmd("run", cmd="REDO")
    assert values()[-1] == "-1,000"
    cmd("select", clear=True)
    print("copy OK")

    defaults = options()
    assert defaults["font"]["Choice"]["text"] == "GOST-2.304_Type-B"
    assert defaults["height"]["Number"] == 5 and defaults["digits"]["Choice"]["index"] == 2
    assert "value" not in defaults
    for v in ("height=3.5", "digits=4", "font=GOST-2.304_Type-B_shrink", "scale=2", "submit"):
        field(v)
    point(500, 60)
    point(530, 60)
    point(530, 80)
    enter()

    assert values()[-1] == "+0,0000"
    saved = options()
    assert saved["height"]["Number"] == 3.5 and saved["digits"]["Choice"]["index"] == 3, saved
    assert saved["font"] != defaults["font"]
    field("cancel")
    before = values()
    for ext in ("dwg", "dxf"):
        path = str(tmp / ("series." + ext))
        assert not send("save", path=path)["dropped_on_save"]
        send("open", path=path)
        doc = send("state", protocol=1)["document_id"]
        assert values() == before
        actual = options()
        for key in ("height", "digits"):
            assert actual[key] == saved[key], (key, saved, actual)
        assert actual["font"]["Choice"]["text"] == saved["font"]["Choice"]["text"]
        field("cancel")
        select(refs()[-1])
        drag(11, 500, 183.4 if ext == "dwg" else -63.4)
        assert values()[-1] == ("+0,1234" if ext == "dwg" else "-0,1234"), refs()[-1]
        before = values()
        print(ext, "settings, reopen and grips OK")

    old_width = shelf(refs()[0])
    select(refs()[0])
    state = cmd("start", cmd="SPDS_LEVEL_SETTINGS")
    assert "выбранная" in str(state["plugin_dialog"]), state["plugin_dialog"]
    assert state["plugin_dialog"]["values"]["value"]["Text"] == "+2.000"
    field("digits=1")
    field("height=3")
    field("submit")
    assert values()[0] == "+2,0" and values()[1:] == before[1:], values()
    short = shelf(refs()[0])
    assert short < old_width and refs()[0]["position"] == [5, 2100, 0]
    cmd("run", cmd="UNDO")
    assert values() == before and shelf(refs()[0]) == old_width
    cmd("run", cmd="REDO")
    assert values()[0] == "+2,0" and shelf(refs()[0]) == short
    print("selected level settings OK")

    edit(refs()[0], "digits=3", "value=6.440", "height=5")
    original = refs()[0]
    assert original["position"] == [5, 6540, 0] and values()[0] == "+6,440"
    assert edit(original, "value=abc", "height=12")["plugin_dialog"]
    field("cancel")
    assert refs()[0] == original
    edit(original, "value=6.425")
    assert refs()[0]["position"] == [5, 6525, 0] and values()[0] == "+6,425"
    cmd("run", cmd="UNDO")
    assert refs()[0] == original
    cmd("run", cmd="REDO")
    assert refs()[0]["position"] == [5, 6525, 0]
    width = shelf(refs()[0])
    edit(refs()[0], "height=8")
    assert shelf(refs()[0]) > width and refs()[0]["position"] == [5, 6525, 0]
    width = shelf(refs()[0])
    edit(refs()[0], "value=-123.4567")
    assert shelf(refs()[0]) > width and values()[0] == "-123,457"
    precise = refs()[0]["position"]
    assert abs(precise[1] + 123356.7) < 1e-7
    edit(refs()[0], "digits=4")
    assert refs()[0]["position"] == precise and values()[0] == "-123,4567"
    assert values()[1:] == before[1:]
    print("absolute levels, 15 mm, cancel, resizing, rounding and undo/redo OK")

    first = refs()[0]
    select(first)
    cmd("start", cmd="COPY")
    point(0, 0)
    point(800, 0)
    enter()
    assert refs()[-1]["block"] == first["block"]
    edit(refs()[-1], "value=0", "height=4")
    assert refs()[-1]["position"] == [805, 100, 0] and values()[-1] == "+0,0000"
    assert refs()[0] == first and refs()[-1]["block"] != first["block"]
    for ext in ("dwg", "dxf"):
        expected = [(r["position"], r["attributes"]["LEVEL"], shelf(r)) for r in refs()]
        path = str(tmp / ("edited." + ext))
        assert not send("save", path=path)["dropped_on_save"]
        send("open", path=path)
        doc = send("state", protocol=1)["document_id"]
        for (pt, label, width), r in zip(expected, refs(), strict=True):
            assert r["position"] == pt and r["attributes"]["LEVEL"] == label
            assert abs(shelf(r) - width) < 1e-7
        edit(refs()[-1], "value=-0.015" if ext == "dwg" else "value=0")
        assert refs()[-1]["position"][1] == (85 if ext == "dwg" else 100)
    print("independent dialog edit after COPY, DWG/DXF OK")


if __name__ == "__main__":
    run(check)
