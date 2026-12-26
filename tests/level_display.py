"""Исходные полилинии SPDS.NET. Нужны SPDS_NET_SAMPLE и SPDS_OCS_EXE."""
from compatibility import run, wait_graphics
from pathlib import Path
import json
import os
import shutil
import time
import uuid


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

    def window(box, crossing=True):
        send("select", clear=True, window=box, crossing=crossing)
        return state()["selection"]

    def wait_window(box, expected):
        wait_graphics(send)
        for _ in range(80):
            selected = window(box)
            if selected == expected:
                return
            time.sleep(.05)
        raise AssertionError((box, expected, selected))

    def levels():
        return send("query", type="LWPOLYLINE")["entities"]

    assert json.loads(proc.stdout.readline())["ready"]
    source = Path(os.environ["SPDS_NET_SAMPLE"])
    original = tmp / "levels.dwg"
    shutil.copyfile(source, original)
    shelf = [4960, 1305, 5070, 1340]
    assert send("open", path=str(original))["total"] == 8
    initial = state()
    doc = initial["document_id"]
    polylines = levels()
    assert len(polylines) == 7
    zero = min(polylines, key=lambda e: e["vertices"][0][1])["handle"]
    wait_window(shelf, [zero])
    # Extra graphics invalidate geometry_revision (scene cache), never the DWG.
    assert levels() == polylines
    assert state()["revision"] == initial["revision"]
    assert not next(d for d in state()["documents"] if d["id"] == doc)["dirty"]
    assert not send("query", type="INSERT")["entities"]
    for row in polylines:
        x, y = row["vertices"][1]
        sign = 1 if row["handle"] == zero else -1
        assert not window([x+120, y-4, x+135, y+4]), "extension exceeds 1.5 mm at 1:75"
        for part, dx, dy, tolerance in (("extension", 95, 0, 6), ("stem", 0, 340, 12),
                                       ("wing", -112, 112, 14),
                                       ("shelf", 380, 525, 16),
                                       ("text", 480 + 75, 525 + 210 * sign, 75)):
            a, b = x + dx, y + dy * sign
            sel = window([a-tolerance, b-tolerance, a+tolerance, b+tolerance])
            assert sel == [row["handle"]], (part, row, sel)
    # --serve reports a zero-size viewport. Test point clicks with the
    # actual GUI through MCP, and crossing/window selection here.
    assert sorted(window([3150, 540, 6900, 13000], False)) == sorted(e["handle"] for e in polylines)
    assert window([3150, 740, 4750, 845], False) == [], "baseline alone cannot enclose a mark"
    print("7 original owners, 35 crossing selections, whole marks, clean drawing OK")
    send("select", clear=True)
    for ext in ("dwg", "dxf"):
        out = tmp / ("round." + ext)
        assert send("save", path=str(out))["dropped_on_save"] == 0
        assert send("open", path=str(out))["total"] == 8
        doc = state()["document_id"]
        reopened = levels()
        assert len(reopened) == 7 and not send("query", type="INSERT")["entities"]
        # The overrun is only display geometry, never a new DWG/DXF vertex.
        vertices = {r["handle"]: r["vertices"] for r in polylines}
        for row in reopened:
            a, b = row["vertices"]
            start, tip = vertices[row["handle"]]
            assert all(abs(u-v) < 1e-6 for u, v in zip(a + b, start + tip))
        wait_window(shelf, [zero])
        x, y = vertices[zero][1]
        wait_window([x+90, y-5, x+100, y+5], [zero])
        print(ext, "reopen OK")
        send("open", path=str(original))
        doc = state()["document_id"]
        wait_window(shelf, [zero])
    act("start", cmd="COPY")
    for x in (0, 4800):
        act("input", kind="point", point=[x, 0, 0])
    act("input", kind="enter")
    copied, = [e["handle"] for e in levels() if e not in polylines]
    wait_window([9760, 1305, 9870, 1340], [copied])
    wait_window(shelf, [zero])
    act("start", cmd="MOVE")
    for x in (0, 1500):
        act("input", kind="point", point=[x, 0, 0])
    wait_window([6460, 1305, 6570, 1340], [zero])
    assert not window(shelf)
    wait_window([9760, 1305, 9870, 1340], [copied])
    act("undo")
    wait_window(shelf, [zero])
    act("undo")
    assert len(levels()) == 7
    wait_window(shelf, [zero])
    print("copy and move OK")
    act("start", cmd="ERASE")
    wait_window(shelf, [])
    assert len(levels()) == 6
    act("undo")
    wait_window(shelf, [zero])
    act("redo")
    wait_window(shelf, [])
    act("undo")
    wait_window(shelf, [zero])
    send("new")
    assert not window(shelf)
    send("open", path=str(original))
    wait_window(shelf, [zero])
    assert original.read_bytes() == source.read_bytes()
    print("erase, undo/redo, new and reopen OK")


if __name__ == "__main__":
    run(check)
