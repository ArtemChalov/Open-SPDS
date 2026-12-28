"""Стили отметок в отдельном --serve. scenario можно повторить через MCP."""
import json
import uuid
from compatibility import run


def scenario(cmd, query):
    def editor():
        cmd("action", name="ribbon_press", value="local.spds/SPDS_STYLE")
        return field("style_page=1")

    def field(value):
        return cmd("action", name="plugin_dialog", value=value).get("plugin_dialog")

    def verify(dialog, name, height, font, digits=3):
        v = dialog["values"]
        assert v["name"]["Text"] == v["style"]["Choice"]["text"] == name, v
        assert v["height"]["Number"] == height and v["font"]["Choice"]["text"] == font, v
        assert v["digits"]["Choice"]["text"] == str(digits), v

    def point(x, y):
        cmd("input", kind="point", point=[x, y, 0])

    cmd("action", name="ribbon_tab", value="local.spds")
    cmd("run", cmd="CANNOSCALE 1:100")
    initial = editor()
    verify(initial, "Основной", 5, "GOST-2.304_Type-B")
    fonts = initial["rows"][0]["controls"][0]["Tabs"]["pages"][1]["Column"]["controls"][3]["Choice"]["options"]
    assert field("style=1")["values"]["name"]["Text"] == ""
    field("name=основной")
    assert "уже есть" in field("submit")["values"]["level_hint"]["Text"]
    field("name=Фасад")
    field("height=3.5")
    field("font=" + str(fonts.index("Arial")))
    assert not field("submit")
    verify(editor(), "Фасад", 3.5, "Arial")
    verify(field("style=0"), "Основной", 5, "GOST-2.304_Type-B")
    field("cancel")
    verify(editor(), "Фасад", 3.5, "Arial")
    field("name=Разрез")
    field("height=4")
    field("submit")
    cmd("undo")
    verify(editor(), "Фасад", 3.5, "Arial")
    field("cancel")
    cmd("redo")
    verify(editor(), "Разрез", 4, "Arial")
    verify(field("style=0"), "Основной", 5, "GOST-2.304_Type-B")
    field("submit")
    verify(editor(), "Основной", 5, "GOST-2.304_Type-B")
    verify(field("style=1"), "Разрез", 4, "Arial")
    field("submit")
    print("create, rename, choose, duplicate, cancel, undo/redo OK")

    cmd("start", cmd="SPDS_LEVEL_OPEN")
    point(0, 0)
    point(1500, 0)
    point(1500, 500)
    cmd("input", kind="enter")
    v = cmd("start", cmd="SPDS_LEVEL_PLAN_OPEN")["plugin_dialog"]["values"]
    assert v["height"]["Number"] == 4 and v["font"]["Choice"]["text"] == "Arial", v
    field("value=1.2345")
    field("submit")
    point(5500, 0)
    before = query("INSERT")
    verify(editor(), "Разрез", 4, "Arial")
    field("name=Уровни")
    field("height=7")
    field("digits=1")
    field("font=Standard")
    field("submit")

    def geometry(height, text, label):
        refs = query("INSERT")
        assert len(refs) == 2, refs
        assert sorted(r["position"] for r in refs) == sorted(r["position"] for r in before)
        section, = [a for r in refs for a in r["attribute_children"] if a["tag"] == "LEVEL"]
        plan, = [t for t in query("TEXT") if t["text"] == text]
        assert section["height"] == plan["height"] == height, (section, plan)
        assert any((r.get("attributes") or {}).get("LEVEL") == label for r in refs)

    geometry(700, "+1,2", "+0,0")
    cmd("undo")
    geometry(400, "+1,235", "+0,000")
    verify(editor(), "Разрез", 4, "Arial")
    field("cancel")
    cmd("redo")

    def check():
        verify(editor(), "Уровни", 7, "Standard", 1)
        verify(field("style=0"), "Основной", 5, "GOST-2.304_Type-B")
        field("cancel")
        geometry(700, "+1,2", "+0,0")
        cmd("start", cmd="SPDS_LEVEL_OPEN")
        v = cmd("input", kind="enter")["plugin_dialog"]["values"]
        assert v["height"]["Number"] == 7 and v["font"]["Choice"]["text"] == "Standard", v
        assert v["digits"]["Choice"]["text"] == "1"
        field("cancel")
        verify(editor(), "Уровни", 7, "Standard", 1)
        field("digits=4")
        field("submit")
        geometry(700, "+1,2345", "+0,0000")
        cmd("undo")
        geometry(700, "+1,2", "+0,0")

    check()
    print("linked plan and section, scale 1:100, precision, undo/redo OK")
    return check


def copies(cmd, query):
    def field(spec):
        return cmd("action", name="plugin_dialog", value=spec)

    def style(*specs):
        cmd("start", cmd="SPDS_LEVEL_STYLE")
        for spec in (*specs, "submit"):
            field(spec)

    def place(x, value):
        cmd("start", cmd="SPDS_LEVEL_PLAN_OPEN")
        field("value=" + value)
        field("submit")
        cmd("input", kind="point", point=[x, 0, 0])

    def refs():
        return sorted(query("INSERT"), key=lambda e: e["position"][0])

    def labels():
        texts = {t["space"]: (t["text"], t["height"]) for t in query("TEXT")}
        return [texts[r["block"]] for r in refs()]

    cmd("run", cmd="CANNOSCALE 1:1")
    place(0, "0.1245")
    style("height=4", "digits=2")
    assert labels() == [("+0,12", 4)]
    cmd("select", handles=[refs()[0]["handle"]])
    cmd("property", field="rotation", value="30")
    cmd("select", handles=[refs()[0]["handle"]])
    cmd("start", cmd="COPY")
    for x in (0, 100):
        cmd("input", kind="point", point=[x, 0, 0])
    cmd("input", kind="enter")
    cmd("select", clear=True)
    a, b = refs()
    assert a["block"] == b["block"]
    # Одинаковое оформление у двух разных стилей.
    style("style=1", "name=Второй")
    place(200, "0.1245")
    place(300, "Верх плиты")
    assert labels() == [("+0,12", 4)] * 3 + [("Верх плиты", 4)]
    style("style=0", "height=6", "digits=4")
    assert labels() == [("+0,1245", 6)] * 2 + [("+0,12", 4), ("Верх плиты", 4)], labels()
    for before, after in zip((a, b), refs()):
        assert before["handle"] == after["handle"] and before["block"] == after["block"]
        assert before["position"] == after["position"] and before["rotation_deg"] == after["rotation_deg"]
    style("style=1", "height=3.5", "digits=1")
    assert labels() == [("+0,1245", 6)] * 2 + [("+0,1", 3.5), ("Верх плиты", 3.5)]
    print("default, rotated COPY, identical but separate styles and text label OK")


def serve(proc, tmp):
    def send(op, **params):
        proc.stdin.write(json.dumps(dict(op=op, **params)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:500])
        return result

    def cmd(op, **params):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **params)["state"]

    assert json.loads(proc.stdout.readline())["ready"]
    send("new")
    doc = send("state", protocol=1)["document_id"]
    text_style = send("header")["current_text_style"]
    check = scenario(cmd, lambda k: send("query", type=k)["entities"])
    assert send("header")["current_text_style"] == text_style
    for ext in ("dwg", "dxf"):
        path = str(tmp / ("styles." + ext))
        assert not send("save", path=path)["dropped_on_save"]
        send("open", path=path)
        doc = send("state", protocol=1)["document_id"]
        check()
        print(ext, "reopen OK")
    send("new")
    doc = send("state", protocol=1)["document_id"]
    d = cmd("start", cmd="SPDS_LEVEL_STYLE")["plugin_dialog"]
    assert d["values"]["name"]["Text"] == "Основной"
    assert len(d["rows"][0]["controls"][0]["Tabs"]["pages"][1]["Column"]["controls"][0]["Choice"]["options"]) == 2
    cmd("action", name="plugin_dialog", value="cancel")
    print("new drawing isolated OK")
    copies(cmd, lambda k: send("query", type=k)["entities"])


if __name__ == "__main__":
    run(serve)
