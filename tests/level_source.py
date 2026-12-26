"""Native level polylines. Run on API 104 with SPDS_NET_SAMPLE and SPDS_OCS_EXE."""
import json
import os
from pathlib import Path
import shutil
import time
import uuid

from compatibility import run, wait_graphics


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:500])
        return result

    def cmd(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)

    def lines():
        return {r["handle"]: r["vertices"] for r in send("query", type="LWPOLYLINE")["entities"]}

    def blocks():
        return send("query", type="INSERT")["entities"]

    def grips(h, expected=lambda g: True):
        start, tip = lines()[h]
        ids = {11, 13, 14} if start == tip else {11, 12, 13, 14}
        for _ in range(90):
            g = {r["grip_id"]: r["point"] for r in send("grips", protocol=1)["plugin_grips"]
                 if r["handle"] == h}
            if set(g) == ids and expected(g):
                return g
            time.sleep(.04)
        raise AssertionError((h, g))

    def select(h):
        cmd("select", clear=True)
        cmd("select", handles=[h])
        return grips(h)

    def drag(h, grip, x, y, expected):
        cmd("grip_drag", plugin="local.spds", grip_id=grip, point=[x, y, 0])
        return grips(h, expected)

    def points(points):
        for x, y in points:
            cmd("input", kind="point", point=[x, y, 0])
        cmd("input", kind="enter")

    def reopen(name):
        nonlocal doc
        cmd("select", clear=True)
        old = lines()
        out = tmp / name
        assert send("save", path=str(out))["dropped_on_save"] == 0
        send("open", path=str(out))
        doc = send("state", protocol=1)["document_id"]
        assert not blocks()
        assert old.keys() == lines().keys()
        assert all(abs(x-y) < 1e-6 for h, vs in lines().items()
                   for v, w in zip(vs, old[h]) for x, y in zip(v, w))
        wait_graphics(send)

    assert json.loads(proc.stdout.readline())["ready"]
    source = Path(os.environ["SPDS_NET_SAMPLE"])
    original = tmp / "original.dwg"
    shutil.copyfile(source, original)
    send("open", path=str(original))
    doc = send("state", protocol=1)["document_id"]
    assert len(lines()) == 7
    h = min(lines(), key=lambda key: lines()[key][0][1])
    g = select(h)
    assert abs(g[13][1] - g[12][1] - 525) < 1e-6
    g = drag(h, 11, 3300, 1000, lambda g: g[11][1] == 1000)
    g = drag(h, 12, 4900, 9999, lambda g: g[12][0] == 4900)
    assert lines()[h] == [[3300, 1000], [4900, 1000]]
    g = drag(h, 13, 4900, 400, lambda g: g[13][1] == 475)
    assert lines()[h] == [[3300, 1000], [4900, 1000]]
    cmd("undo")
    select(h)
    grips(h, lambda g: g[13][1] == 1525)
    cmd("redo")
    select(h)
    grips(h, lambda g: g[13][1] == 475)
    print("Record-only undo and redo OK")
    g = drag(h, 14, 4650, 400, lambda g: g[11][0] > g[12][0])
    assert lines()[h] == [[6500, 1000], [4900, 1000]]
    assert g[14][0] < g[12][0]
    # The label has no resize grip. Its height remains editable in the dialog.
    cmd("start", cmd="SPDS_LEVEL_SETTINGS")
    cmd("action", name="plugin_dialog", value="height=4")
    assert not cmd("action", name="plugin_dialog", value="submit")["state"].get("plugin_dialog")
    for ext in ("dwg", "dxf"):
        reopen("edit." + ext)
        g = select(h)
        assert g[13][1] == 475 and g[14][0] < g[12][0]
        dialog = cmd("start", cmd="SPDS_LEVEL_SETTINGS")["state"]["plugin_dialog"]
        assert dialog["values"]["height"]["Number"] == 4
        cmd("action", name="plugin_dialog", value="cancel")
    assert original.read_bytes() == source.read_bytes()
    print("Four source grips, mirrored line, text height, DWG and DXF OK")
    first = select(h)
    old = set(lines())
    cmd("start", cmd="COPY")
    points([(0, 0), (4800, 0)])
    cmd("select", clear=True)
    copied, = set(lines()) - old
    other = select(copied)
    assert other[13][1] == first[13][1]
    drag(copied, 13, other[13][0], 1800, lambda g: g[13][1] == 1525)
    assert select(h)[13] == first[13]
    reopen("copy.dwg")
    assert select(h)[13] == first[13]
    assert select(copied)[13][1] == 1525
    print("Independent copy, edit, save and reopen OK")
    send("new")
    doc = send("state", protocol=1)["document_id"]
    cmd("run", cmd="CANNOSCALE 1:75")
    cmd("start", cmd="SPDS_LEVEL")
    points([(1000, 1000), (3000, 1000), (3000, 1700),
            (1200, 5200), (3200, 5200), (3200, 4500)])
    assert len(lines()) == 2
    low, high = sorted(lines(), key=lambda h: lines()[h][0][1])
    assert select(low)[13][1] == 1525
    assert select(high)[13][1] == 4675
    cmd("select", clear=True)
    cmd("start", cmd="SPDS_LEVEL_BASE")
    points([(3000, 1000), (3200, 5200)])
    assert lines()[high] == [[1000, 5200], [3200, 5200]], lines()
    cmd("undo")
    assert lines()[high][0][0] == 1200
    cmd("redo")
    cmd("start", cmd="SPDS_LEVEL")
    points([(800, 7000), (3100, 7000), (3100, 7800)])
    third = next(h for h in lines() if h not in (low, high))
    cmd("start", cmd="SPDS_LEVEL_ALIGN")
    points([(3000, 1000), (3100, 7000), (3200, 5200)])
    reopen("series.dwg")
    assert len(lines()) == 3
    select(third)
    state = cmd("start", cmd="SPDS_LEVEL_SETTINGS")["state"]
    assert float(state["plugin_dialog"]["values"]["value"]["Text"]) == 6.
    cmd("action", name="plugin_dialog", value="cancel")
    print("New drawing, 1:75 up/down, common baseline and zero OK")

    # A SPDS.NET arrow can sit at the start of the leader, even at nonzero height.
    send("new")
    doc = send("state", protocol=1)["document_id"]
    cmd("run", cmd="CANNOSCALE 1:75")
    cmd("start", cmd="SPDS_LEVEL")
    points([(1000, 1000), (1000, 1000), (1000, 1600),
            (3000, 2250), (3000, 2250), (3000, 1600)])
    assert len(lines()) == 2 and not blocks(), lines()
    lo, hi = sorted(lines(), key=lambda key: lines()[key][0][1])
    assert lines()[lo] == [[1000, 1000]] * 2
    assert lines()[hi] == [[3000, 2250]] * 2
    assert select(lo)[13][1] == 1525
    assert select(hi)[13][1] == 1725
    drag(hi, 14, 2500, 1725, lambda g: g[12][0] == 2500)
    assert lines()[hi] == [[3000, 2250], [2500, 2250]]
    drag(hi, 12, 3000, 2250, lambda g: 12 not in g)
    assert lines()[hi] == [[3000, 2250]] * 2
    reopen("at-origin.dwg")
    assert select(hi)[13][1] == 1725
    print("New standalone arrows, triangle, collapse and DWG OK")

    sample = os.environ.get("SPDS_POINT_SAMPLE")
    if not sample:
        return
    original = tmp / "twelve.dwg"
    shutil.copyfile(sample, original)
    send("open", path=str(original))
    doc = send("state", protocol=1)["document_id"]
    owners = lines()
    standalone = sorted((h for h, (a, b) in owners.items() if a == b),
                        key=lambda key: owners[key][0][0])
    assert len(owners) == 12 and len(standalone) == 2 and not blocks()

    def value(h):
        select(h)
        state = cmd("start", cmd="SPDS_LEVEL_SETTINGS")["state"]
        result = float(state["plugin_dialog"]["values"]["value"]["Text"])
        cmd("action", name="plugin_dialog", value="cancel")
        return result

    def shelf(h):
        x, y = owners[h][0]
        for _ in range(90):
            cmd("select", clear=True, window=[x+310, y+515, x+340, y+535], crossing=True)
            selected = send("state", protocol=1)["selection"]
            if selected == [h]:
                return
            time.sleep(.04)
        raise AssertionError((h, selected))

    for h in standalone:
        shelf(h)
        assert value(h) == 0.
    left, right = standalone
    # У этих объектов начало и конец полилинии совпадают. В --serve
    # передаём владельца полки через запрос entity, как при выборе мышью.
    # Ввод координаты как point ищет только саму узкую полилинию.
    for name in ("SPDS_LEVEL_BASE", "SPDS_LEVEL_ALIGN"):
        cmd("select", clear=True)
        assert cmd("start", cmd=name)["state"]["command"]["entity_pick"]
        for n, h in enumerate(standalone):
            x, y = owners[h][0]
            state = cmd("input", kind="entity", handle=h, point=[x+325, y+525, 0])["state"]
            assert state["command"]["selection"], state["command"]
            assert state["selection"] == ([right] if n else []), state["selection"]
        cmd("cancel")
        assert lines() == owners
    print("Both commands accept zero-length original owners and cancel without edits")
    x, y = owners[right][0]
    select(right)
    drag(right, 11, x, y-15, lambda g: abs(g[11][1] - (y-15)) < 1e-6)
    assert value(right) == -0.015 and value(left) == 0.
    assert lines()[right] == [[x, y-15]] * 2
    cmd("undo")
    assert lines() == owners
    cmd("redo")
    assert value(right) == -0.015
    cmd("undo")
    for ext in ("dwg", "dxf"):
        reopen("twelve-roundtrip." + ext)
        for h in standalone:
            shelf(h)
            assert lines()[h][0] == lines()[h][1]
            assert value(h) == 0.
    assert original.read_bytes() == Path(sample).read_bytes()
    print("12 original annotations, two coincident pairs, move, undo, redo, DWG and DXF OK")


if __name__ == "__main__":
    run(check)
