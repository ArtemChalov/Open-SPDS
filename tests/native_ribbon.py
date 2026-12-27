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
    assert list(spds) == ["Draw", "Modify", "Оси", "Выноски", "Отметки уровня", "Обозначения", "Виды, разрезы", "Обрывы", "Соединения", "Граничные формы", "Форматы", "Стили", "Общие"], list(spds)
    assert list(map(entries, spds["Оси"])) == [["SPDS_AXIS","SPDS_ARC_AXIS"],["SPDS_GRID"],["SPDS_POLAR_GRID"]]
    leaders = ["SPDS_POSITION", "SPDS_LEADER", "SPDS_LINEAR_MARK", "SPDS_DETAIL_LEADER",
               "SPDS_COMB", "SPDS_CHAIN", "SPDS_CUT_LEADER"]
    assert list(map(entries, spds["Выноски"])) == [[name] for name in leaders]
    levels = spds["Отметки уровня"]
    assert [b["target"] for b in levels] == ["SPDS_LEVEL_MENU", "SPDS_LEVEL_PLAN"]
    assert list(map(entries, levels)) == [
        ["SPDS_LEVEL", "SPDS_LEVEL_BASE", "SPDS_LEVEL_ALIGN"], ["SPDS_LEVEL_PLAN"]
    ]
    assert list(map(entries, spds["Обозначения"])) == [
        ["SPDS_NODE"], ["SPDS_SLOPE"], ["SPDS_END_MARK"], ["SPDS_FRAGMENT"],
        ["SPDS_CHANGE"], ["SPDS_MARKER"], ["SPDS_RANGE"],
        ["SPDS_ROOM", "SPDS_ROOM_POINT"], ["SPDS_HOLE", "SPDS_HOLE_CIRCLE"]
    ]
    views = [["SPDS_SECTION", "SPDS_SLICE"], ["SPDS_VIEW"], ["SPDS_VIEW_TITLE"], ["SPDS_SECTION_TITLE"]]
    assert list(map(entries, spds["Виды, разрезы"])) == views
    assert list(map(entries, spds["Обрывы"])) == [
        ["SPDS_BREAK"], ["SPDS_BREAK_AREA", "SPDS_GAP", "SPDS_BREAK"],
        ["SPDS_WAVE_GAP", "SPDS_WAVE"], ["SPDS_CYLINDER"]]
    assert list(map(entries, spds["Соединения"])) == [
        ["SPDS_WELD","SPDS_WELD_POLY"],
        ["SPDS_WELD_LEG"],
        ["SPDS_WELD_RODS","SPDS_WELD_ROD_PLATE","SPDS_WELD_LAP","SPDS_WELD_BUTT","SPDS_WELD_BUTT_DOUBLE","SPDS_WELD_BUTT_V","SPDS_WELD_BUTT_X","SPDS_WELD_TEE","SPDS_WELD_CORNER","SPDS_WELD_BEVEL"],
        ["SPDS_JOINT_WELD","SPDS_JOINT_SOLDER","SPDS_JOINT_GLUE","SPDS_JOINT_STITCH","SPDS_JOINT_STAPLE","SPDS_JOINT_ANGLE"]]
    assert list(map(entries, spds["Граничные формы"])) == [["SPDS_HATCH","SPDS_WATER","SPDS_GROUND","SPDS_HEAT","SPDS_BAND","SPDS_BOUNDARY_POLY"]]
    assert list(map(entries, spds["Форматы"])) == [
        ["SPDS_STAMP","SPDS_STAMP_NEW","SPDS_SCHEDULE"], ["SPDS_TABLE_COLLECT"],
        ["SPDS_NOTE","SPDS_LIBRARY"], ["SPDS_TABLE"], ["SPDS_FRAME"]]
    assert list(map(entries, spds["Стили"])) == [["SPDS_STYLE"]]

    assert list(map(entries, spds["Общие"])) == [["SPDS_SELECT"], ["SPDS_FIND"], ["SPDS_EXPORT_ACAD"], ["SPDS_ABOUT"]]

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
    action("keytips", "show")
    press("SPDS_LEVEL_MENU")
    assert tips()["open"] == "SPDS_LEVEL_MENU"
    press("SPDS_LEVEL_MENU")
    action("keytips", "hide")
    state = press("SPDS_LEVEL_PLAN")
    assert state.get("command") or state.get("plugin_dialog"), str(state)[:300]
    if state.get("plugin_dialog"):
        action("plugin_dialog", "cancel")
    else:
        command("cancel")
    action("keytips", "show")
    press("SPDS_VIEW_MENU")
    assert tips()["open"] == "SPDS_VIEW_MENU"
    press("SPDS_VIEW_MENU")
    action("keytips", "hide")
    for cmd in views[0]:
        assert command("start",cmd=cmd)["plugin_dialog"]["values"]["source_style"]
        action("plugin_dialog","cancel")
    for target in leaders + [v for group in views[1:] for v in group]:
        assert press(target)["plugin_dialog"]["values"]["source_style"]
        action("plugin_dialog", "cancel")
    dialog = press("SPDS_STYLE")["plugin_dialog"]
    assert dialog["title"] == "Редактор стилей"
    tabs = dialog["rows"][0]["controls"][0]["Tabs"]
    assert tabs["labels"] == ["Стили осей", "Стиль отметок",
                              "Массив координационных осей", "Массив полярных осей", "Выноски", "Обозначения", "Виды, разрезы", "Обрывы", "Форматы", "Граничные формы", "Соединения"]
    assert len(tabs["pages"]) == 11
    action("plugin_dialog", "cancel")
    check_tab()
    print("Native tools, axis, four level commands, shared style editor OK")


def all_commands(proc, tmp):
    """Проверить действия ленты, включая каждую строку раскрывающихся меню."""
    def send(op, **kw):
        proc.stdin.write(json.dumps(dict(op=op, **kw)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result.get("ok", "all" in result), (target, op, str(result)[:300])
        return result

    def cmd(op, **kw):
        return send(op, protocol=1, request_id=uuid.uuid4().hex, document_id=doc, **kw)["state"]

    def action(name, value=""):
        return cmd("action", name=name, value=value)

    def press(name):
        return action("ribbon_press", "local.spds/" + name)

    def tips():
        reply = send("keytips", protocol=1, detail="full")
        return reply.get("result", reply)

    def launch(button, item):
        if item is None:
            return press(button["target"])
        # У вкладки плагина нет собственного буквенного кода. Открываем
        # уровень кнопок через Home и переключаемся на нашу вкладку.
        action("keytips", "show")
        action("keytips", "type:H")
        action("ribbon_tab", "local.spds")
        press(button["target"])
        info = tips()
        assert info["level"] == "items" and info["open"] == button["target"], target
        code = next(row["code"] for row in info["tips"] if row["target"] == target)
        result = action("keytips", "type:" + code)
        # В меню дуг «1» также начинает коды «10» и «11».
        if any(t["code"] != code and t["code"].startswith(code) for t in info["tips"]):
            result = action("keytips", "enter")
        return result

    def lines():
        return sorted(send("query", type="LINE")["entities"], key=lambda r: int(r["handle"], 16))

    def point(x, y):
        return cmd("input", kind="point", point=[x, y, 0])

    def segment(a, b):
        press("LINE")
        point(*a)
        point(*b)
        cmd("input", kind="enter")

    target = ""
    assert json.loads(proc.stdout.readline())["ready"]
    groups = panels(next(t for t in tips()["all"] if t["tab"] == "local.spds"))
    aligned = {"ALIGNLEFT": (0, 0), "ALIGNHCENTER": (0, 40), "ALIGNRIGHT": (0, 80),
               "ALIGNTOP": (1, 30), "ALIGNVCENTER": (1, 15), "ALIGNBOTTOM": (1, 0)}
    seen = set()
    count = 0
    for panel, buttons in groups.items():
        for button in buttons:
            for item in button.get("items", [None]):
                target = (item or button)["target"]
                send("new")
                doc = send("state", protocol=1)["document_id"]
                action("ribbon_tab", "local.spds")
                if target in aligned or target == "SETBYLAYER":
                    cmd("run", cmd="CECOLOR 1")
                    segment((0, 0), (100, 0))
                    segment((10, 30), (30, 30))
                    prior = lines()
                    cmd("select", clear=True, handles=[r["handle"] for r in prior])
                    revision = send("state", protocol=1)["revision"]
                if target == "ARC_CONT":
                    segment((0, 0), (100, 0))
                if target in ("SPDS_LEVEL_BASE", "SPDS_LEVEL_ALIGN"):
                    cmd("start", cmd="SPDS_LEVEL_OPEN")
                    for x, y in [(0, 0), (30, 0), (30, 10), (100, 1500), (20, 1500), (20, 1510)]:
                        point(x, y)
                    cmd("input", kind="enter")
                state = launch(button, item)
                name = (state.get("command") or {}).get("name")
                dialog = state.get("plugin_dialog")
                if target in aligned:
                    axis, expected = aligned[target]
                    after = lines()
                    assert len(after) == 2 and after[1]["start"][axis] == expected, (target, after)
                    if axis:
                        assert after[0]["start"][axis] == expected
                    cmd("undo")
                    assert lines() == prior
                elif target == "DDPTYPE":
                    assert state.get("modal") == "PointStyle", target
                elif target.startswith("SPDS_"):
                    assert name == "PLUGIN" or dialog, (target, name)
                    if dialog:
                        assert dialog["plugin"] == "local.spds"
                        action("plugin_dialog", "cancel")
                else:
                    expected = "DRAWORDER" if target.startswith("DRAWORDER_") else target
                    assert name == expected, (target, name, state.get("modal"))
                    if target == "SETBYLAYER":
                        for _ in range(3):
                            if not state.get("command"):
                                break
                            state = cmd("input", kind="enter")
                        assert not state.get("command") and state["revision"] > revision, target
                        cmd("undo")
                if state.get("modal"):
                    action("close_modal")
                cmd("cancel")
                check = send("state", protocol=1)
                assert not check.get("plugin_dialog") and not check.get("command"), target
                count += 1
                seen.add(target)
                print("RIBBON", panel, button["target"], target, "OK", flush=True)
    assert len(seen) == 157 and count == 159
    print("159 ribbon entries, 157 distinct commands OK")


if __name__ == "__main__":
    run(check)
    run(all_commands)
