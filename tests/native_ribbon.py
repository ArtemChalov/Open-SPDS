"""Сверка панелей с установленным OCS и работа с геометрией без смены вкладки."""
import json
import uuid

from compatibility import run


def panels(tab):
    result = {}
    row = []
    for button in tab["buttons"]:
        if button["anchor"].startswith("panel:"):
            result[button["target"]] = row
            row = []
        else:
            row.append(button)
    return result


def entries(button):
    return [i["target"] for i in button.get("items", [button])]


def check(proc, tmp):
    def send(op, **params):
        proc.stdin.write(json.dumps(dict(op=op, **params)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result.get("ok", op == "keytips" and "all" in result), (op, str(result)[:400])
        return result

    def command(op, **params):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **params)["state"]

    def action(name, value):
        return command("action", name=name, value=value)

    def press(target):
        return action("ribbon_press", "local.spds/" + target)

    def tips():
        data = send("keytips", protocol=1, detail="full")
        return data.get("result", data)

    def check_tab():
        action("keytips", "show")
        assert tips()["tab"] == "local.spds"
        action("keytips", "hide")

    def point(x, y):
        command("input", kind="point", point=[x, y, 0])

    def line():
        entity, = send("query", type="LINE")["entities"]
        return entity["start"], entity["end"]

    print(json.loads(proc.stdout.readline())["version"])
    send("new")
    doc = send("state", protocol=1)["document_id"]
    action("ribbon_tab", "local.spds")
    tabs = {t["tab"]: panels(t) for t in tips()["all"]}
    native, spds = tabs["draw"], tabs["local.spds"]
    assert list(spds) == ["Draw", "Modify", "Оси", "Отметки уровня"], list(spds)
    assert {i for b in spds["Оси"] for i in entries(b)} == {
        "SPDS_AXIS", "SPDS_ARC_AXIS", "SPDS_GRID", "SPDS_POLAR_GRID"
    }
    assert {i for b in spds["Отметки уровня"] for i in entries(b)} == {
        "SPDS_LEVEL", "SPDS_LEVEL_PLAN", "SPDS_LEVEL_BASE", "SPDS_LEVEL_ALIGN", "SPDS_LEVEL_STYLE"
    }

    # В keytips виден первый уровень выдвижной панели. Вложенные варианты
    # точек и порядка отрисовки проверяем дополнительно.
    options = {
        "Draw": {"POINT", "DDPTYPE"},
        "Modify": {"DRAWORDER_BACK", "DRAWORDER_ABOVE", "DRAWORDER_UNDER"},
    }
    tools, menus, ids = [], [], set()
    for title, nested in options.items():
        main, more = native[title][:-1], native[title][-1]
        assert more["anchor"] == title.lower() + "_extension"
        actual = spds[title]
        assert list(map(entries, main)) == list(map(entries, actual[:len(main)]))
        extra = {i for b in actual[len(main):] for i in entries(b)}
        assert extra == set(entries(more)) | nested, (title, extra)
        for button in actual:
            ids.update(entries(button))
            (menus if "items" in button else tools).append(button["target"])
    assert len(ids) == 82 and len(menus) == len(set(menus)) == 14
    assert len(tools) == 11
    for target in menus:
        action("keytips", "show")
        press(target)
        current = tips()
        assert current["tab"] == "local.spds" and current["open"] == target, target
        press(target)
        action("keytips", "hide")
    print("82 native commands, 14 dropdowns OK")

    assert press("LINE")["command"]["name"] == "LINE"
    point(20, 20)
    point(100, 20)
    command("input", kind="enter")
    original = line()
    assert original == ([20, 20, 0], [100, 20, 0])
    check_tab()
    assert press("MOVE")["command"]["name"] == "MOVE"
    command("input", kind="token", text="L")
    command("input", kind="enter")
    point(20, 20)
    point(30, 40)
    moved = line()
    assert moved == ([30, 40, 0], [110, 40, 0])
    check_tab()
    send("run", cmd="UNDO")
    assert line() == original
    send("run", cmd="REDO")
    assert line() == moved
    for name in tools:
        if name not in ("LINE", "MOVE"):
            assert press(name)["command"]["name"] == name, name
            command("cancel")
    assert "Массив координационных осей" in press("SPDS_GRID")["plugin_dialog"]["title"]
    action("plugin_dialog", "cancel")
    check_tab()
    assert line() == moved
    print("11 buttons, LINE, MOVE, UNDO, REDO, SPDS_GRID, active tab OK")


if __name__ == "__main__":
    run(check)
