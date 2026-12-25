"""Стили одиночных осей SPDS.NET. В SPDS_AXIS_STYLES можно передать контрольный DWG."""
from pathlib import Path
import json
import os
import shutil
import time
import uuid
from compatibility import run


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, args, str(result)[:320])
        return result

    def act(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)["state"]

    def field(spec):
        return act("action", name="plugin_dialog", value=spec)["plugin_dialog"]

    def styles():
        form = act("start", cmd="SPDS_AXIS_STYLE")["plugin_dialog"]
        assert form, send("history", protocol=1)["entries"][-3:]
        return form["values"]

    def lines():
        return {r["handle"]: r for r in send("query", type="LWPOLYLINE")["entities"]
                if len(r["vertices"]) == 2}

    def axis(h, assign=None):
        act("select", clear=True)
        act("select", handles=[h])
        form = act("start", cmd="SPDS_AXIS_EDIT")["plugin_dialog"]
        assert form, h
        current = form["values"]["source_style"]["Choice"]["text"]
        if assign is None:
            field("cancel")
        else:
            field("source_style=" + assign)
            assert not field("submit")
        act("select", clear=True)
        return current

    def create(mark, x, y, length):
        old = lines()
        form = act("start", cmd="SPDS_AXIS")["plugin_dialog"]
        assert form, send("history", protocol=1)["entries"][-3:]
        field("mark=" + mark)
        field("submit")
        for py in (y, y-length):
            act("input", kind="point", point=[x, py, 0])
        act("input", kind="enter")
        h, = set(lines())-set(old)
        return h

    def reopen(name):
        nonlocal doc
        dst = out / name
        assert send("save", path=str(dst))["dropped_on_save"] == 0
        send("new")
        send("open", path=str(dst))
        doc = send("state", protocol=1)["document_id"]

    assert json.loads(proc.stdout.readline())["ready"]
    out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
    out.mkdir(exist_ok=True, parents=True)
    send("new")
    doc = send("state", protocol=1)["document_id"]
    base = "Отдельная ось"
    act("action", name="ribbon_tab", value="local.spds")
    opened = act("action", name="ribbon_press", value="local.spds/SPDS_STYLE")
    assert opened["plugin_dialog"]["values"]["nm"]["Text"] == base
    assert field("style_page=1")["values"]["style_page"]["Choice"]["index"] == 1
    field("style=1")
    field("name=Уровни")
    field("height=4")
    field("style_page=0")
    field("button=copy")
    field("nm=Проект")
    field("button=default")
    both = field("style_page=1")["values"]
    assert both["name"]["Text"] == "Уровни" and both["height"]["Number"] == 4
    assert both["nm"]["Text"] == "Проект"
    field("cancel")
    original = styles()
    assert original["name"]["Text"] == "Основной" and original["nm"]["Text"] == base
    field("button=copy")
    field("nm=Тест")
    field("button=default")
    field("style_page=1")
    field("style=1")
    field("style_page=0")
    invalid = field("submit")["values"]
    assert invalid["style_page"]["Choice"]["index"] == 1 and invalid["level_hint"]["Text"]
    field("name=Уровни")
    assert not field("submit")
    both = styles()
    assert both["nm"]["Text"] == "Тест" and both["name"]["Text"] == "Уровни"
    field("cancel")
    act("undo")
    original = styles()
    assert original["name"]["Text"] == "Основной" and original["nm"]["Text"] == base
    print("two tabs, drafts, validation, cancel, save and shared undo OK", flush=True)
    field("button=copy")
    for bad in (base.upper(), "А|Б", "  "):
        field("nm=" + bad)
        assert field("submit")["values"]["spds_hint"]["Text"]
    field("cancel")
    assert styles()["nm"]["Text"] == base
    for s in ("button=copy", "nm=Фасад", "rd=9", "th=5", "ci=3", "a2=25", "button=default"):
        field(s)
    assert not field("submit")
    act("undo")
    assert styles()["nm"]["Text"] == base
    field("cancel")
    act("redo")
    assert styles()["nm"]["Text"] == "Фасад"
    field("cancel")
    h = create("7", 40, 100, 60)
    assert axis(h) == "Фасад"
    assert axis(h, base) == "Фасад"
    assert axis(h) == base
    act("undo")
    assert axis(h) == "Фасад"
    act("redo")
    assert axis(h) == base
    assert axis(h, "Фасад") == base
    for ext in ("dwg", "dxf"):
        reopen("styles-new." + ext)
        assert styles()["a2"]["Number"] == 25
        field("cancel")
        assert axis(next(iter(lines()))) == "Фасад"
    print("new, reject duplicates, cancel, undo/redo, assign, DWG and DXF OK", flush=True)

    if not os.environ.get("SPDS_AXIS_STYLES"):
        return
    source = Path(os.environ["SPDS_AXIS_STYLES"])
    sample = tmp / "source.dwg"
    shutil.copyfile(source, sample)
    send("new")
    send("open", path=str(sample))
    doc = send("state", protocol=1)["document_id"]
    old = lines()
    def hit_radius(radius):
        x, y = old["304"]["vertices"][1]
        x, y = x + radius * 75, y - 25 * 75
        for _ in range(60):
            send("select", clear=True, crossing=True, window=[x-6, y-6, x+6, y+6])
            if send("state", protocol=1)["selection"] == ["304"]:
                act("select", clear=True)
                return
            time.sleep(.05)
        raise AssertionError(("Нет контура", radius))

    hit_radius(8)
    data = styles()
    assert data["nm"]["Text"] == "Новый стиль"
    assert data["rd"]["Number"] == 8 and data["ci"]["Choice"]["index"] == 3
    assert data["a2"]["Number"] == 30
    field("cancel")
    assert axis("300") == base and axis("304") == "Новый стиль"
    styles()
    field("rd=10")
    field("th=4")
    field("nm=Изменённый")
    field("submit")
    hit_radius(10)
    assert axis("304") == "Изменённый"
    act("undo")
    hit_radius(8)
    assert axis("304") == "Новый стиль"
    act("redo")
    hit_radius(10)
    assert axis("304") == "Изменённый"
    act("undo")
    styles()
    for s in ("button=copy", "nm=Фасад", "rd=7", "th=5", "ci=1", "a2=-20", "button=default"):
        field(s)
    field("submit")
    assert axis("300", "Фасад") == base
    assert axis("304") == "Новый стиль"
    assert lines() == old
    h = create("5", 16600, old["300"]["vertices"][0][1], 6000)
    assert axis(h) == "Фасад"
    reopen("styles-to-autocad.dwg")
    assert styles()["nm"]["Text"] == "Фасад"
    field("styles=0")
    field("button=default")
    field("styles=2")
    assert field("button=delete")["values"]["nm"]["Text"] == "Фасад"
    field("button=copy")
    field("button=delete")
    field("submit")
    assert styles()["nm"]["Text"] == base
    field("cancel")
    assert axis(h) == axis("300") == "Фасад"
    assert axis("304") == "Новый стиль"
    assert source.read_bytes() == sample.read_bytes()
    print("import, edit, propagate, rename, delete protection, preserve original, export OK")


if __name__ == "__main__":
    run(check)
