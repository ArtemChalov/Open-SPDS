"""SPDS.NET plan marks on API 104. The DWGs are only opened as temporary copies."""
import json
import os
from pathlib import Path
import shutil
import time
import uuid
from compatibility import run


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:500])
        return result

    def cmd(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)["state"]

    def lines():
        assert not send("query", type="INSERT")["entities"]
        return {r["handle"]: r["vertices"] for r in send("query", type="LWPOLYLINE")["entities"]}

    def open_copy(var):
        src = Path(os.environ[var])
        path = tmp / src.name
        shutil.copyfile(src, path)
        send("open", path=str(path))
        return send("state", protocol=1)["document_id"]

    def field(spec):
        return cmd("action", name="plugin_dialog", value=spec)

    def form(h=None):
        cmd("select", clear=True)
        if h:
            cmd("select", handles=[h])
        state = cmd("start", cmd="SPDS_LEVEL_SETTINGS" if h else "SPDS_LEVEL_PLAN")
        assert state.get("plugin_dialog"), str(state)[-500:]
        d = state["plugin_dialog"]
        controls = [next(iter(c.values()))["label"] for row in d["rows"]
                    for c in row["controls"] if "Label" not in c]
        assert controls == ["Значение", "Оформление", "показывать плюс"], controls
        v = d["values"]
        return v["value"]["Text"], v["border"]["Choice"]["index"], v["plus"]["Bool"]

    def read(h):
        value = form(h)
        field("cancel")
        return value

    def make(x, y, value, border, plus=True):
        before = set(lines())
        assert form() == ("0,000", 0, True)
        field("value=" + value)
        field("border=" + str(border))
        if not plus:
            field("plus=false")
        assert not field("submit").get("plugin_dialog")
        state = cmd("input", kind="point", point=[x, y, 0])
        delta = set(lines()) - before
        assert len(delta) == 1, str(state)[-510:]
        h, = delta
        assert lines()[h] == [[x, y], [x + 1, y]]
        return h

    def save(name):
        cmd("select", clear=True)
        dest = out / name
        assert send("save", path=str(dest))["dropped_on_save"] == 0
        return dest

    def reopen(path):
        send("open", path=str(path))
        return send("state", protocol=1)["document_id"]

    assert json.loads(proc.stdout.readline())["ready"]
    out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
    out.mkdir(exist_ok=True, parents=True)
    for var in ("SPDS_PLAN_SAMPLE", "SPDS_PLAN_VARIANTS"):
        doc = open_copy(var)
        assert set(lines()) == {"2E2", "2E6", "2EA"}
        other = var.endswith("VARIANTS")
        assert read("2E2") == ("3,000", 2 if other else 0, True)
        assert read("2EA") == ("3,600", 1 if other else 0, True)
        assert read("2E6") == ("0,000", 0, True)
        print(var, "three native marks OK")
    before = lines()
    form("2E2")
    field("value=wrong")
    assert field("submit").get("plugin_dialog")
    field("cancel")
    assert read("2E2") == ("3,000", 2, True)
    form("2E2")
    field("value=-1,23456")
    field("plus=false")
    field("border=1")
    field("submit")
    assert read("2E2") == ("-1,23456", 1, False)
    assert lines() == before
    cmd("undo")
    assert read("2E2") == ("3,000", 2, True)
    cmd("redo")
    assert read("2E2") == ("-1,23456", 1, False)
    cmd("select", clear=True, handles=["2E2"])
    for _ in range(75):
        grips = send("grips", protocol=1)["plugin_grips"]
        if len(grips) == 1 and grips[0]["handle"] == "2E2":
            break
        time.sleep(.04)
    assert len(grips) == 1 and grips[0]["grip_id"] == 21, grips
    cmd("grip_drag", plugin="local.spds", grip_id=21, point=[2700, 1595, 0])
    assert lines()["2E2"] == [[2700, 1595], [2701, 1595]]
    assert read("2E2") == ("-1,23456", 1, False)
    print("Edit, cancel, undo/redo and movement independent of Y OK")
    expected = {"2E2": ("-1,23456", 1, False), "2E6": ("0,000", 0, True), "2EA": ("3,600", 1, True)}
    expected[make(2740, 1607, "0", 0)] = ("0,000", 0, True)
    expected[make(2740, 1595, "3.25", 2, False)] = ("3,250", 2, False)
    expected[make(2740, 1581, "3,600", 1)] = ("3,600", 1, True)
    for ext in ("dwg", "dxf"):
        path = save("Plan-edited." + ext)
        if ext == "dxf":
            text = path.read_text(encoding="utf-8").splitlines()
            assert text.count("spds.net.app") == 6 and text.count("spds.net.levelplanmark") == 7
            records = [t for t in text if t.startswith("xd11|")]
            assert len(records) == 6
            assert "xd11|vr2|si11|vl3.25|spFalse|pr3|bt0|msFalse|tph3.5|tps697|tpr0|anTrue|us1" in records
        doc = reopen(path)
        got = {h: read(h) for h in lines()}
        assert got == expected, got
        print(ext, "six marks OK")
    send("new")
    doc = send("state", protocol=1)["document_id"]
    form()
    field("submit")
    cmd("cancel")
    assert not lines()
    cmd("run", cmd="CANNOSCALE 1:100")
    h = make(0, 0, "4,225", 0)
    doc = reopen(save("Plan-new-100.dwg"))
    assert read(h) == ("4,225", 0, True)
    print("New drawing, first style and mark, 1:100 OK")

    cmd("select", clear=True, handles=[h])
    cmd("start", cmd="COPY")
    for x in (0, 3000):
        cmd("input", kind="point", point=[x, 0, 0])
    cmd("input", kind="enter")
    copied, = set(lines()) - {h}
    assert read(copied) == ("4,225", 0, True)
    form(copied)
    field("value=-1,2")
    field("submit")
    doc = reopen(save("Plan-copy.dwg"))
    assert read(h) == ("4,225", 0, True) and read(copied) == ("-1,200", 0, True)
    print("Independent COPY across DWG OK")

    # A mixed plan / section selection must commit and undo in one operation.
    send("new")
    doc = send("state", protocol=1)["document_id"]
    a = make(0, 0, "2", 0)
    b = make(20, 1000, "1", 1)
    cmd("start", cmd="SPDS_LEVEL")
    for x, y in [(40, 2000), (80, 2000), (80, 2010)]:
        cmd("input", kind="point", point=[x, y, 0])
    cmd("input", kind="enter")
    c, = set(lines()) - {a, b}
    original = lines()

    def align(name):
        cmd("select", clear=True)
        cmd("start", cmd=name)
        for h in (a, b, c):
            cmd("input", kind="point", point=[*lines()[h][0], 0])
        assert not cmd("input", kind="enter").get("command")

    align("SPDS_LEVEL_BASE")
    assert lines()[b] == [[0, 1000], [1, 1000]] and lines()[c] == [[0, 2000], [80, 2000]], lines()
    cmd("undo")
    assert lines() == original
    align("SPDS_LEVEL_ALIGN")
    assert read(b) == ("3,000", 1, True)
    cmd("undo")
    assert read(b) == ("1,000", 1, True)
    cmd("select", clear=True)
    cmd("start", cmd="SPDS_LEVEL_STYLE")
    for spec in ("height=4", "digits=2", "submit"):
        field(spec)
    assert read(a)[0] == "2,00" and read(b)[0] == "1,00"
    text = save("Plan-styled.dxf").read_text(encoding="utf-8").splitlines()
    assert sum("|pr2|" in t and "|tph4|" in t for t in text if t.startswith("xd11|")) == 2
    print("Plan / section mixed alignment, undo and linked style OK")

if __name__ == "__main__":
    run(check)
