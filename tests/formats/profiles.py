"""Проверка личных настроек с перезапуском Open CAD Studio, без файлов Autodesk."""
from collections import Counter
from functools import partial
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from compatibility import EXE
from signs import check


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def create(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    start("LIBRARY")
    submit("title=Тест", "category=Общие")
    start("STAMP_NEW")
    submit("name=Мой штамп", "header=Шифр|Лист")
    point((0, 100))
    assert any(e["type"] == "Block Reference" for e in model().values())
    clear()
    start("FRAME")
    for value in ("type=4", "size=0", "multiple=2", "category=Листы", "preset_name=Длинный"):
        field(value)
    field("button=sheet_save")
    submit()
    point((100, 200))
    clear()
    report = start("TABLE")
    assert report["columns"]["Table"][0][0] == "Формат", report
    field("caption=Перечень листов")
    field("recipe_name=Мой отчёт")
    field("button=save_report")
    submit()
    point((300, 180))
    assert any(e["type"] == "Table" for e in model().values())
    print("SPDS_LIBRARY, STAMP_NEW, FRAME, TABLE: saved", flush=True)


def restore(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def begin():
        fresh()
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd="CANNOSCALE 1:1")

    def count():
        return Counter(o["type"] for o in model().values() if o["space"] == "*Model_Space")

    def reopen(name, expected):
        for ext in (".dwg", ".dxf"):
            assert count() == expected, (name, count())
            fresh(save(name + ext, settle=True))
            assert count() == expected, (name, ext, count())

    begin()
    start("LIBRARY")
    field("preset=1")
    assert field("button=load")["values"]["title"]["Text"] == "Тест"
    submit("title=Проверено")
    start("NOTE")
    field("preset=1")
    values = field("button=append")["values"]
    assert values["body"]["Text"] == "Тест" and "Проверено" in values["preset"]["Choice"]["text"]
    submit()
    point((0, 0))
    clear()
    start("STAMP")
    field("stamp=20")
    assert "Мой штамп" in field("scale=1")["values"]["stamp"]["Choice"]["text"]
    submit()
    point((200, 80))
    reopen("personal", {"MText": 1, "Block Reference": 1})
    print("SPDS_LIBRARY, NOTE, STAMP: loaded and edited, DWG/DXF OK", flush=True)

    begin()
    start("FRAME")
    field("preset=1")
    values = field("button=sheet_open")["values"]
    assert values["multiple"]["Choice"]["index"] == 2 and values["preset_name"]["Text"] == "Длинный"
    submit()
    point((0, 0))
    clear()
    h, = [h for h, obj in model().items() if obj["type"] == "Polyline"]
    act("select", handles=[h])
    assert start("FORMAT_EDIT")["mt"]["Number"] == 3
    submit("copier=QA")
    clear()
    start("TABLE")
    field("recipe=1")
    values = field("button=load_report")["values"]
    assert values["caption"]["Text"] == "Перечень листов"
    assert values["mode"]["Choice"]["index"] == 1
    submit()
    point((100, 100))
    reopen("report", {"Polyline": 1, "Table": 1})
    print("SPDS_FRAME, FORMAT_EDIT, TABLE: template and report loaded, DWG/DXF OK", flush=True)

    begin()
    for i in (0, 15, 30):
        start("SCHEDULE")
        submit(f"template={i}")
        point((i * 200, 90))
        clear()
    start("TABLE")
    submit("mode=0", "header=А|Б")
    point((200, 200))
    reopen("tables", {"Table": 4})
    begin()
    for line in ("0,0 100,0", "0,10 100,10", "0,20 100,20", "0,0 0,20", "50,0 50,10", "100,0 100,20"):
        act("run", cmd="LINE " + line)
    start("TABLE_COLLECT")
    submit()
    for p in ((-1, -1), (101, 21), (110, 20)):
        point(p)
    reopen("grid", {"Table": 1, "Line": 6})
    print("SPDS_SCHEDULE (3), TABLE manual, TABLE_COLLECT: DWG/DXF OK", flush=True)

    begin()
    start("LIBRARY")
    submit("preset=1", "delete=true")
    start("FRAME")
    field("preset=1")
    field("button=sheet_open")
    field("button=sheet_delete")
    field("cancel")


def templates(folder, fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    # Создаём собственные примеры библиотеки. В репозитории и пакетах нет данных Autodesk.
    stamps = folder / "Stamps"
    stamps.mkdir(parents=True)
    (folder / "dictionaryNET.xml").write_text(
        "<Root><Node><ID>1</ID><Type>TechnicalNotesRoot</Type></Node>"
        "<Node><ID>2</ID><ParentID>1</ParentID><Type>TextNode</Type>"
        "<DisplayText>Из словаря</DisplayText><MTextContent>Материал</MTextContent></Node></Root>",
        encoding="utf-8")
    (stamps / "stamps.xml").write_text(
        '<Root><Stamp Id="0" Sidetype="0" Sidepoint="0"><Category>QA</Category>'
        '<Name>Штамп QA</Name></Stamp></Root>', encoding="utf-8")
    path = folder / "sample.dxf"
    path.write_text(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1027\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
        "0\nATTDEF\n5\nF1\n100\nAcDbEntity\n8\n0\n100\nAcDbText\n10\n0\n20\n0\n30\n0\n40\n2.5\n1\nQA\n"
        "100\nAcDbAttributeDefinition\n3\nID\n2\nИДЕНТИФИКАТОР_НАДПИСИ\n70\n1\n"
        "0\nLINE\n5\nF2\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n10\n0\n20\n0\n11\n30\n21\n0\n"
        "0\nENDSEC\n0\nEOF\n", encoding="utf-8")
    fresh(path)
    save(stamps / "ACAD_SPDS_TB_00.dwg", settle=True)
    fresh()
    start("TABLE")
    submit("mode=0", "header=Колонка")
    point((0, 0))
    save(folder / "TableNotes.dwg", settle=True)

    fresh()
    start("LIBRARY")
    assert field("button=import")["values"]["body"]["Text"] == "Материал"
    submit()
    start("SCHEDULE")
    assert field("template=31")["values"]["template"]["Choice"]["text"] == "Таблица 1"
    submit()
    point((0, 0))
    clear()
    start("STAMP")
    submit("stamp=0")
    point((0, 150))
    fresh(save("catalog.dwg", settle=True))
    assert Counter(o["type"] for o in model().values() if o["space"] == "*Model_Space") == {
        "Table": 1, "Block Reference": 1}

    def stamps_in_model():
        return [o["attribute_children"] for o in model().values()
                if o["space"] == "*Model_Space" and o["type"] == "Block Reference"]

    assert list(map(len, stamps_in_model())) == [1]
    assert "namШтамп QA|" in save("personal.dxf", settle=True).read_text(encoding="utf-8")
    # Валидный DWG без определения штампа не должен подменять встроенную форму.
    fresh()
    shutil.copyfile(folder / "TableNotes.dwg", stamps / "ACAD_SPDS_TB_00.dwg")
    start("STAMP")
    submit("stamp=0")
    point((0, 100))
    fresh(save("fallback.dwg", settle=True))
    assert list(map(len, stamps_in_model())) == [44]
    assert "namШтамп QA|" not in save("fallback.dxf", settle=True).read_text(encoding="utf-8")
    print("Local DictionaryNET, TableNotes, Stamps XML/DWG and fallback OK", flush=True)


def preferences(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    assert start("NOTE")["scale"]["Number"] == 2
    field("cancel")
    for cmd, pts in (("AXIS", [(0, 0), (100, 0), None]),
                     ("ARC_AXIS", [(40, 260), (62, 260), (40, 282), None]),
                     ("GRID", [(100, 256)]), ("POLAR_GRID", [(210, 243)])):
        start(cmd)
        submit()
        for p in pts:
            point(p)
    dxf = save("preferences.dxf", settle=True)
    # Проверяем назначение типа линии осям и запись в таблице типов линий.
    assert dxf.read_bytes().count(b"QA_AXIS_LINE") >= 3
    assert sum(o["type"] == "Polyline" and o["space"] == "*Model_Space" for o in model().values()) == 4
    fresh()
    start("LEVEL_PLAN")
    submit("value=2,345")
    point((150, 100))
    act("start", cmd="SPDS_LEVEL")
    for p in ((0, 0), (100, 0), (100, 30), None):
        point(p)
    fresh(save("levels.dwg", settle=True))
    kinds = Counter(o["type"] for o in model().values() if o["space"] == "*Model_Space")
    assert kinds == {"Polyline": 2}, kinds
    fresh()
    assert start("LEVEL_MANUAL")["scale"]["Number"] == 2
    submit("value=1,234")
    point((0, 0))
    act("start", cmd="SPDS_LEVEL_OPEN")
    for p in ((0, 200), (100, 200), (100, 230), None):
        point(p)
    start("LEVEL_PLAN_OPEN")
    submit("value=2.345")
    point((0, 300))
    fresh(save("blocks.dwg", settle=True))
    assert sum(o["type"] == "Block Reference" and o["space"] == "*Model_Space" for o in model().values()) == 3
    print("Legacy styles.json, line.json, axes, arrays and levels (native and blocks) OK", flush=True)


def exercise(tmp, mode):
    home = tmp / "home"
    home.mkdir()
    config = home / ".config" if mode == "home" else tmp / "Мой профиль"
    profile = config / "OpenCADStudio" / "OpenSPDS"
    env = dict(os.environ, HOME=str(home), OCS_PLUGINS_DIR=str(tmp / "plugins"),
               OCS_BUNDLED_PLUGINS_DIR=str(tmp / "bundled"))
    for d in ("plugins", "bundled", "local"):
        (tmp / d).mkdir()
    shutil.copytree(sys.argv[1], tmp / "bundled" / "local.spds")
    for key in ("APPDATA", "LOCALAPPDATA", "ProgramFiles", "XDG_CONFIG_HOME"):
        env.pop(key, None)
    if mode == "windows":
        env.update(APPDATA=str(config), LOCALAPPDATA=str(tmp / "local"), ProgramFiles=str(tmp / "empty"))
    elif mode == "xdg":
        env["XDG_CONFIG_HOME"] = str(config)

    def launch(scenario):
        with subprocess.Popen([EXE, "--serve"], env=env, encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                check(proc, tmp, scenario)
            finally:
                proc.stdin.close()
                proc.wait(timeout=15)
            assert proc.returncode == 0

    print("Profile:", mode, flush=True)
    launch(create)
    assert read(profile / "notes.json")[0]["title"] == "Тест"
    assert read(profile / "sheets.json")[0]["name"] == "Длинный"
    assert read(profile / "stamps.json")[0][0] == "Мой штамп"
    assert "Мой отчёт" in read(profile / "reports.json")
    if mode != "windows":
        env["APPDATA"] = str(tmp / "wrong")
    launch(restore)
    assert read(profile / "notes.json") == read(profile / "sheets.json") == []
    folder = profile / "Templates"
    launch(partial(templates, folder))
    (profile / "styles.json").write_text(json.dumps([
        dict(name="QA", group=group, scale=2, layer="0", color=4, font=0, active=True)
        for group in (0, 1, 3)]), encoding="utf-8")
    (profile / "line.json").write_text(json.dumps(
        dict(name="QA_AXIS_LINE", description="QA", pattern=[5, -1])), encoding="utf-8")
    launch(preferences)
    assert not (tmp / "wrong" / "OpenCADStudio" / "OpenSPDS").exists()
    if mode == "xdg":
        assert not (home / ".config" / "OpenCADStudio" / "OpenSPDS").exists()
    print(mode, "restart, isolation and deletion OK", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O")
    os.environ.pop("SPDS_QA_OUTPUT", None)
    for mode in (["windows"] if os.name == "nt" else ["xdg", "home"]):
        with tempfile.TemporaryDirectory() as work:
            exercise(Path(work), mode)
