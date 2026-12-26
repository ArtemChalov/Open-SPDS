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
    assert list(spds) == ["Draw", "Modify", "Оси", "Выноски", "Отметки уровня", "Обозначения", "Стили"], list(spds)
    assert list(map(entries, spds["Оси"])) == [["SPDS_AXIS","SPDS_ARC_AXIS"],["SPDS_GRID"],["SPDS_POLAR_GRID"]]
    leaders = ["SPDS_POSITION", "SPDS_LEADER", "SPDS_LINEAR_MARK", "SPDS_DETAIL_LEADER",
               "SPDS_COMB", "SPDS_CHAIN", "SPDS_CUT_LEADER"]
    assert list(map(entries, spds["Выноски"])) == [[name] for name in leaders]
    assert list(map(entries, spds["Отметки уровня"])) == [
        ["SPDS_LEVEL"], ["SPDS_LEVEL_PLAN"], ["SPDS_LEVEL_BASE"], ["SPDS_LEVEL_ALIGN"]
    ]
    assert list(map(entries, spds["Обозначения"])) == [
        ["SPDS_NODE"], ["SPDS_SLOPE"], ["SPDS_END_MARK"], ["SPDS_FRAGMENT"],
        ["SPDS_CHANGE"], ["SPDS_MARKER"], ["SPDS_RANGE"],
        ["SPDS_ROOM", "SPDS_ROOM_POINT"], ["SPDS_HOLE", "SPDS_HOLE_CIRCLE"]
    ]
    assert list(map(entries, spds["Стили"])) == [["SPDS_STYLE"]]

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
    action("keytips", "show")
    press("SPDS_AXES")
    assert tips()["open"] == "SPDS_AXES"
    press("SPDS_AXES")
    action("keytips", "hide")
    for cmd in ["SPDS_AXIS","SPDS_ARC_AXIS"]:
        assert command("start",cmd=cmd)["plugin_dialog"]["values"]["mark"]
        action("plugin_dialog","cancel")
    for cmd in ["SPDS_GRID","SPDS_POLAR_GRID"]:
        assert press(cmd)["plugin_dialog"]["values"]["numbers"]
        action("plugin_dialog","cancel")
    assert line() == moved
    command("start", cmd="SPDS_LEVEL_OPEN")
    for x, y in [(0, 0), (30, 0), (30, 10), (100, 1500), (20, 1500), (20, 1510)]:
        point(x, y)
    command("input", kind="enter")
    for item in spds["Отметки уровня"]:
        target = item["target"]
        state = press(target)
        assert state.get("command") or state.get("plugin_dialog"), (target, str(state)[:300])
        if state.get("plugin_dialog"):
            action("plugin_dialog", "cancel")
        else:
            command("cancel")
    for target in leaders:
        assert press(target)["plugin_dialog"]["values"]["source_style"]
        action("plugin_dialog", "cancel")
    dialog = press("SPDS_STYLE")["plugin_dialog"]
    assert dialog["title"] == "Редактор стилей"
    tabs = dialog["rows"][0]["controls"][0]["Tabs"]
    assert tabs["labels"] == ["Стили осей", "Стиль отметок",
                              "Массив координационных осей", "Массив полярных осей", "Выноски", "Обозначения"]
    assert len(tabs["pages"]) == 6
    action("plugin_dialog", "cancel")
    check_tab()
    print("Native tools, axis, four level commands, shared style editor OK")


if __name__ == "__main__":
    run(check)
