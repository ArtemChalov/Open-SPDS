"""Перемещение отметок на отдельном чертеже API 104."""
import json
import os
from pathlib import Path
import time
import uuid
from compatibility import run, wait_graphics


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:450])
        return result

    def cmd(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)

    def objects(kind):
        return {r["handle"]: r for r in send("query", type=kind)["entities"]}

    def lines():
        return {k: v["vertices"] for k, v in objects("LWPOLYLINE").items()
                if len(v["vertices"]) == 2}

    def settle():
        wait_graphics(send)

    def read_value(h):
        cmd("select", clear=True)
        cmd("select", handles=[h])
        state = cmd("start", cmd="SPDS_LEVEL_SETTINGS")["state"]
        assert state.get("plugin_dialog"), (h, str(state)[-350:])
        text = state["plugin_dialog"]["values"]["value"]["Text"]
        cmd("action", name="plugin_dialog", value="cancel")
        cmd("select", clear=True)
        return float(text)

    assert json.loads(proc.stdout.readline())["ready"]
    send("new")
    doc = send("state", protocol=1)["document_id"]
    cmd("run", cmd="CANNOSCALE 1:75")

    def series(x, ys, command="SPDS_LEVEL"):
        cmd("start", cmd=command)
        for y in ys:
            for a, b in [(x, y), (x + 1200, y), (x + 1200, y + 500)]:
                cmd("input", kind="point", point=[a, b, 0])
        cmd("input", kind="enter")
        settle()

    def move(handles, dx, dy):
        cmd("select", clear=True)
        cmd("select", handles=handles)
        cmd("start", cmd="MOVE")
        for p in ([0, 0, 0], [dx, dy, 0]):
            cmd("input", kind="point", point=p)
        settle()

    series(1000, [1000, 3000, 5000, 7000])
    series(7000, [1000, 4000])
    a, b, c, d, e, f = sorted(lines(), key=lambda h: lines()[h][0])

    def values():
        return [read_value(h) for h in (a, b, c, d, e, f)]

    initial = lines()
    assert values() == [0, 2, 4, 6, 0, 3]
    move([b], 0, -15)
    assert lines()[b][0] == [1000, 2985]
    assert read_value(b) == 1.985
    cmd("undo")
    settle()
    assert initial == lines() and read_value(b) == 2
    cmd("redo")
    settle()
    assert read_value(b) == 1.985
    move([b, c], 50, 1000)
    assert values() == [0, 2.985, 5, 6, 0, 3]
    move([a, b, c], 250, 1000)
    assert values() == [0, 2.985, 5, 5, 0, 3]
    cmd("undo")
    settle()
    assert values() == [0, 2.985, 5, 6, 0, 3]
    cmd("redo")
    settle()
    assert values() == [0, 2.985, 5, 5, 0, 3]
    print("MOVE: single, group, new datum, other series, undo and redo OK", flush=True)

    def set_style(*fields):
        cmd("select", clear=True)
        result = cmd("start", cmd="SPDS_LEVEL_STYLE")["state"]["plugin_dialog"]
        before = result["values"]["rise"]["Number"]
        for field in fields:
            cmd("action", name="plugin_dialog", value=field)
        assert not cmd("action", name="plugin_dialog", value="submit")["state"].get("plugin_dialog")
        settle()
        return before

    def shelf(h, height):
        cmd("select", clear=True)
        cmd("select", handles=[h])
        x, y = lines()[h][1]
        for _ in range(60):
            rows = send("grips", protocol=1)["plugin_grips"]
            g = {r["grip_id"]: r["point"] for r in rows if r["handle"] == h}
            if 13 in g and abs(g[13][1] - y - 75 * height) < 1e-6:
                return
            time.sleep(.04)
        raise AssertionError((h, height, g, y))

    assert set_style("rise=9.5") == 7
    shelf(b, 9.5)
    cmd("undo")
    settle()
    shelf(b, 7)
    cmd("redo")
    settle()
    shelf(b, 9.5)
    assert set_style("style=1", "name=Фасад", "rise=6") == 9.5
    series(11000, [1000, 3500])
    g, h = sorted(set(lines()) - set(initial), key=lambda k: lines()[k][0])
    shelf(g, 6)
    cmd("grip_drag", plugin="local.spds", grip_id=13, point=[12200, -7000, 0])
    settle()
    shelf(g, -6)
    shelf(b, 9.5)
    out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
    out.mkdir(exist_ok=True, parents=True)
    for ext in ("dwg", "dxf"):
        cmd("select", clear=True)
        target = out / ("move-style." + ext)
        assert not send("save", path=str(target))["dropped_on_save"]
        send("open", path=str(target))
        doc = send("state", protocol=1)["document_id"]
        settle()
        assert values() == [0, 2.985, 5, 5, 0, 3]
        shelf(g, -6)
        shelf(h, 6)
        shelf(b, 9.5)
        assert set_style("rise=8.5") == 6
        shelf(g, -8.5)
        shelf(h, 8.5)
        shelf(b, 9.5)
        assert set_style("rise=6") == 8.5
        print(ext, "linked styles, fixed rise, flip, undo, redo, reopen OK", flush=True)
    # A subsequent move uses the new base after a reload.
    move([b], 0, 15)
    assert values() == [0, 3, 5, 5, 0, 3]

    series(15000, [1000, 4000], "SPDS_LEVEL_OPEN")

    def labels():
        return [a["value"] for r in objects("INSERT").values()
                for a in r["attribute_children"] if a["tag"] == "LEVEL"]

    block_handles = list(objects("INSERT"))

    # Plugin grips arrive after the drawing transaction. Wait for the new batch.
    def block_rise(expected):
        cmd("select", clear=True, handles=[block_handles[0]])
        for _ in range(50):
            g = {r["grip_id"]: r["point"] for r in send("grips", protocol=1)["plugin_grips"] if r["handle"] == block_handles[0]}
            if 13 in g and abs((g[13][1] - g[11][1]) / 75 - expected) < 1e-6:
                return
            time.sleep(.04)
        raise AssertionError(g)

    block_rise(6)
    assert set_style("rise=8") == 6
    block_rise(8)
    block = objects("INSERT")[block_handles[0]]
    assert json.loads(block["attributes"]["SPDS_LEVEL_DATA"])["block_rise"] == 8
    assert any(line["space"] == block["block"] and line["start"][1] == line["end"][1] == 600
               for line in objects("LINE").values())
    shelf(g, -8)
    shelf(b, 9.5)
    assert labels() == ["+0,000", "+3,000"], labels()
    move([block_handles[1]], 0, 150)
    assert labels() == ["+0,000", "+3,150"], labels()
    move(block_handles, 0, 1000)
    assert labels() == ["+0,000", "+3,150"], labels()
    cmd("undo")
    settle()
    assert labels() == ["+0,000", "+3,150"]
    cmd("undo")
    settle()
    assert labels() == ["+0,000", "+3,000"]
    print("block MOVE and Undo OK")
    cmd("select", clear=True, handles=[a, b])
    cmd("start", cmd="MOVE")
    cmd("input", kind="point", point=[0, 0, 0])
    cmd("cancel")
    settle()
    assert values() == [0, 3, 5, 5, 0, 3]
    print("MOVE cancellation preserves all readings OK")


def rapid_moves(proc, tmp):
    """Перенос сразу после открытия, без ожидания палитры или первой печати."""
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:350])
        return result

    def cmd(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)["state"]

    def read(h):
        cmd("select", clear=True, handles=[h])
        values = cmd("start", cmd="SPDS_LEVEL_SETTINGS")["plugin_dialog"]["values"]
        cmd("action", name="plugin_dialog", value="cancel")
        return float(values["value"]["Text"])

    assert json.loads(proc.stdout.readline())["ready"]
    send("new")
    doc = send("state", protocol=1)["document_id"]
    cmd("start", cmd="SPDS_LEVEL")
    for y in (1000, 3000, 5000):
        for x, height in ((1000, y), (1300, y), (1300, y + 100)):
            cmd("input", kind="point", point=[x, height, 0])
    cmd("input", kind="enter")
    wait_graphics(send)
    path = tmp / "levels.dwg"
    assert send("save", path=str(path))["dropped_on_save"] == 0
    rows = send("query", type="LWPOLYLINE")["entities"]
    a, b, c = [r["handle"] for r in sorted(rows, key=lambda row: row["vertices"][0][1])]
    for i in range(12):
        send("open", path=str(path))
        doc = send("state", protocol=1)["document_id"]
        group = i % 2
        cmd("select", clear=True, handles=[a, b] if group else [b])
        cmd("start", cmd="MOVE")
        for p in ([0, 0, 0], [50, 125, 0]):
            cmd("input", kind="point", point=p)
        wait_graphics(send)
        actual = [read(h) for h in (a, b, c)]
        assert actual == ([0, 2, 3.875] if group else [0, 2.125, 4]), (i, actual)
        cmd("select", clear=True)
        cmd("undo")
        wait_graphics(send)
        assert [read(h) for h in (a, b, c)] == [0, 2, 4]
    print("12 rapid level moves and grouped Undo OK")


if __name__ == "__main__":
    run(check)
    run(rapid_moves)
