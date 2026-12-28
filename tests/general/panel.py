"""Панель «Общие» в штатном Open CAD Studio с временным профилем."""
from collections import Counter
import hashlib
import xml.etree.ElementTree as ET
import os
from pathlib import Path
import sys

import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from compatibility import wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"])


def records(path):
    doc = ezdxf.readfile(path)
    result = {}
    for layout in doc.layouts:
        for e in layout:
            if not e.has_extension_dict or not e.has_xdata("SPDS.NET"):
                continue
            d = e.get_extension_dict()
            assert d["spds.net.app"].tags[0].code == 90
            key, = [k for k in d.keys() if k.startswith("spds.net.") and k != "spds.net.app"]
            entry, = d[key].tags
            assert entry.code == 1
            result[e.dxf.handle] = (layout.name, key, entry.value, list(e.get_points("xyb")))
    return result


def options(dialog, name):
    return next(v["options"] for row in dialog["rows"] for control in row["controls"]
                for v in control.values() if v.get("id") == name)


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def pick(*handles):
        act("select", clear=True, handles=list(handles))

    def last(spec):
        state = act("action", name="plugin_dialog", value=spec)["state"]
        assert not state["plugin_dialog"], state["plugin_dialog"]["values"]
        return set(state["selection"])

    def read(stem):
        return records(save(stem+".dxf", settle=True))

    def search(text, *args):
        start("FIND")
        field("find="+text)
        field("results=true")
        for spec in args:
            field(spec)
        return options(field("button=next"), "hits")

    def replace(value, count, how="all"):
        field("replace="+value)
        hint = field("button="+how)["values"]["spds_hint"]["Text"]
        assert f"изменено совпадений {count} ·" in hint, hint

    def check_viewport(number):
        # На вкладке Model CVPORT тоже бывает равен 2. Проверяем оба признака.
        state = act("run", cmd="CVPORT")["state"]
        prompt = act("history")["entries"][-1]["text"]
        act("cancel")
        assert state["layout"] == "Проверка" and f"<{number}>" in prompt, (state["layout"], prompt)

    def export():
        assert not start("EXPORT_ACAD")["confirm"]["Bool"]
        submit("confirm=true")
        wait_graphics(act)

    if os.getenv("SPDS_LEADERS"):
        source = Path(os.environ["SPDS_LEADERS"])
        digest = hashlib.sha256(source.read_bytes()).digest()
        fresh(source)
        before = read("source")
        start("EXPORT_ACAD")
        assert "Подтвердите" in field("submit")["values"]["spds_hint"]["Text"]
        field("cancel")
        assert read("no-confirmation") == before
        assert len(before) == 7
        start("FIND")
        field("find=1")
        hint = field("button=next")["values"]["spds_hint"]["Text"]
        assert "1 из 3" in hint and "Номер узла" in hint, hint
        assert "2 из 3" in field("button=next")["values"]["spds_hint"]["Text"]
        submit()
        hits = search("1")
        assert [s.split("  ·  ")[-1] for s in hits] == ["1", "10", "1"], hits
        assert last("button=select_all") == {"E6", "FA", "FE"}
        v = start("SELECT")
        assert v["scope"]["Choice"]["index"] == 2
        assert v["kind"]["Choice"]["text"] == "Несколько"
        d = field("field=2")
        assert options(d, "field") == ["Аннотативный", "Выравнивание текста", "Высота текста",
                                       "Масштаб", "Положение полки", "Стиль текста"]
        assert d["values"]["field"]["Choice"]["text"] == "Высота текста"
        field("operator=2")
        field("value=3,4")
        assert last("submit") == {"E6", "FA", "FE"}
        start("SELECT")
        assert field("kind=1")["values"]["kind"]["Choice"]["text"] == "Позиционная выноска"
        assert last("submit") == {"E6"}
        assert len(search("1")) == 1
        submit()
        pick("E6", "FA", "FE")
        start("SELECT")
        field("kind=1")
        field("exclude=1")
        assert last("submit") == {"FA", "FE"}
        start("SELECT")
        field("kind=1")
        field("operator=2")
        field("add=true")
        assert last("submit") == {"FA", "FE"}
        clear()
        assert len(search("1", "whole=true")) == 2
        assert last("button=select_rows") == {"FE"}
        clear()
        assert len(search("1", "whole=false")) == 3
        replace("7", 1, "one")
        replace("7", 2)
        submit()
        dwg = save("QA-Find.dwg", settle=True)
        changed = read("changed")
        assert {k for k in before if before[k] != changed[k]} == {"E6", "FA", "FE"}
        for k, (_, _, raw, vertices) in before.items():
            old, new = ("|nn1|", "|nn7|") if k == "FE" else ("|t11", "|t17")
            assert (raw.replace(old, new), vertices) == changed[k][2:]
        act("undo")
        partial = read("partial")
        assert {k for k in before if partial[k] != before[k]} == {"FE"}
        act("undo")
        assert read("undo") == before
        fresh(dwg)
        assert read("reopened") == changed
        assert sorted(plot("leaders", 1, 11, [80, 10, 420, 190])).count("7") == 2
        pick("FE")
        start("EXPORT_ACAD")
        field("cancel")
        assert read("cancel") == changed
        pick("FE")
        export()
        exported = save("QA-Export.dwg", settle=True)
        dxf = save("export.dxf", settle=True)
        assert not records(dxf)
        primitives = list(ezdxf.readfile(dxf).modelspace())
        counts = Counter(e.dxftype() for e in primitives)
        assert counts == {"LWPOLYLINE":25, "TEXT":11, "LINE":1, "HATCH":10}, counts
        assert all(not e.has_xdata("SPDS.NET") for e in primitives)
        assert all((e.dxf.halign, e.dxf.valign) == (0, 0)
                   for e in primitives if e.dxftype() == "TEXT")
        arrows = [e for e in primitives if e.dxftype() == "LWPOLYLINE" and len(e) == 3 and e.closed]
        assert len(arrows) == 8
        for e in arrows:
            dx, dy = e[2][0]-e[1][0], e[2][1]-e[1][1]
            assert abs((dx*dx + dy*dy)**0.5 - 1.05796188425) < 1e-8
        assert sum(e.dxftype()=="LWPOLYLINE" and len(e)==2
                   and abs(e[0][1]-e[1][1]) < 1e-8 and abs(e[1][0]-e[0][0]-10.7) < 1e-8
                   for e in primitives) == 2
        act("undo")
        assert read("undo-export") == changed
        fresh(exported)
        assert not read("reopen-export")
        assert "70" in plot("exported", 1, 11, [80, 10, 420, 190])
        assert hashlib.sha256(source.read_bytes()).digest() == digest
        print("7 leaders, scopes, filters, round trip, 47 primitives and Undo OK", flush=True)

        fresh(source)
        assert len(search("3")) == 1
        replace("Строка 300", 1)
        submit()
        assert read("multiline")["EA"][2] == before["EA"][2].replace("tx3|","txСтрока 300|")

        # Сторонние данные, даже совпадающие с искомым текстом, не принадлежат СПДС.
        foreign = ezdxf.readfile(out/"source.dxf")
        foreign.layers.add("LOCKED").lock()
        foreign.entitydb["FE"].dxf.layer = "LOCKED"
        foreign.appids.new("TEST_XDATA")
        text = foreign.modelspace().add_text("1")
        text.set_xdata("TEST_XDATA", [(1000,"1")])
        note = text.new_extension_dict().add_xrecord("OTHER")
        note.reset([(1,"1"), (90,77)])
        owner = text.dxf.handle
        path = out/"with-foreign.dxf"
        foreign.saveas(path)
        fresh(path)
        assert len(search("1")) == 3
        replace("8", 2)
        submit()
        export()
        fresh(save("QA-Foreign.dwg", settle=True))
        path = save("foreign-check.dxf", settle=True)
        assert records(path) == {"FE":before["FE"]}
        t = ezdxf.readfile(path).entitydb[owner]
        assert t.dxf.text == "1" and t.get_xdata("TEST_XDATA")[0].value == "1"
        assert list(t.get_extension_dict()["OTHER"].tags) == [(1,"1"), (90,77)]
        print("Locked owner and unrelated TEXT, XDATA and XRECORD unchanged OK",flush=True)

    if os.getenv("SPDS_AXIS_ARRAY"):
        fresh(os.environ["SPDS_AXIS_ARRAY"])
        old = read("grid")
        assert len(search("1", "whole=true")) == 3
        replace("П5", 3)
        submit()
        fresh(save("QA-Arrays.dwg",settle=True))
        new = read("grid-new")
        assert len(new) == len(old) == 4
        for h, row in old.items():
            raw = row[2].replace("~tn11~", "~tn1П5~").replace("|tn11|", "|tn1П5|")
            assert (raw,row[3]) == new[h][2:]
        print("Arc, polar and rectangular arrays, nested marks and coordinates OK",flush=True)

    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:100")
    start("POSITION")
    submit("tr=30", "t1=Узел", "t2=узелок")
    point((15, 85), 100)
    point((40, 112), 100)
    start("AXIS")
    submit("mark=А")
    point((100, 40), 100)
    point((100, 110), 100)
    point(None)
    initial = read("two")
    leader, = [h for h,r in initial.items() if r[1].endswith("posleader")]
    axis, = [h for h in initial if h != leader]
    assert len(search("узел", "case=true", "whole=false")) == 1
    submit()
    assert len(search("УЗЕЛ", "case=false", "whole=true")) == 1
    submit()
    assert len(search("А")) == 1
    replace("Б", 1)
    submit()
    assert "|tn1Б|" in read("axis")[axis][2]
    pick(leader)
    act("start",cmd="COPY")
    point((0,0))
    point((50,0),100)
    point(None)
    copied = read("copy")
    copy, = set(copied)-set(initial)
    pick(copy)
    assert len(search("узел")) == 1
    replace("Лист", 1)
    submit()
    actual = read("copy-edited")
    assert actual[leader] == initial[leader] and "|t1Лист|" in actual[copy][2]
    act("undo")
    assert read("undo-copy-edit") == copied
    labels = plot("angle-100", 100, 4)
    assert labels.count("Узел") == 2
    act("layout_create", name="Проверка", viewport=False)
    # layout_create оставляет нулевой формат. Задаём бумагу до проверки,
    # чтобы в AutoCAD не сработал подбор границ по геометрии.
    drawing = ezdxf.readfile(save("layout.dxf",settle=True))
    paper = drawing.layouts.get("Проверка").dxf_layout.dxf
    paper.plot_paper_units = 1
    paper.limmax = (420,297,0)
    paper.paper_width, paper.paper_height = 420, 297
    paper.paper_size = "ISO_A3_(420.00_x_297.00_MM)"
    drawing.saveas(out/"a3.dxf")
    fresh(out/"a3.dxf")
    act("run", cmd="CANNOSCALE 1:100")
    act("layout_activate", name="Проверка")
    start("POSITION")
    submit("t1=Узел", "t2=Лист")
    point((35, 40))
    point((60, 65))
    clear()
    assert len(search("узел", "scope=1")) == 1
    submit()
    all_hits = search("узел", "scope=0")
    assert len(all_hits) == 3 and sum("Проверка" in s for s in all_hits) == 1, all_hits
    replace("Марка", 3)
    submit()
    wait_graphics(act)
    act("plot", layout="Проверка", path=str(out/"paper.svg"))
    labels = [t for t in ET.parse(out/"paper.svg").iter("{http://www.w3.org/2000/svg}text")
              if t.text == "Марка"]
    assert len(labels) == 1 and 3.4 < float(labels[0].attrib["font-size"]) < 5
    fresh(save("QA-Spaces.dwg",settle=True))
    data = read("spaces")
    assert len(data) == 4 and sum("|t1Марка|" in r[2] for r in data.values()) == 3
    assert sum(r[0]=="Проверка" for r in data.values()) == 1
    # Показ по единственному совпадению на другом листе без потери набора.
    clear()
    assert len(search("Лист", "scope=0", "whole=true")) == 1
    assert "Проверка" in field("button=show")["values"]["spds_hint"]["Text"]
    assert last("button=select_rows") == {h for h,r in data.items() if r[0]=="Проверка"}
    clear()
    assert len(search("Марка", "scope=1")) == 1
    submit()
    # Выбор строк должен открывать нужное пространство и без «Показать».
    assert len(search("узелок", "scope=0")) == 2
    assert last("button=select_all") == {h for h,r in data.items() if "|t2узелок|" in r[2]}
    clear()
    assert len(search("Марка", "scope=1")) == 2
    submit()
    assert len(search("Лист", "scope=0")) == 1
    assert "Проверка" in field("button=show")["values"]["spds_hint"]["Text"]
    assert last("button=select_rows") == {h for h,r in data.items() if r[0]=="Проверка"}
    clear()
    assert len(search("Марка", "scope=1")) == 1
    submit()
    print("Search across layouts and selection OK", flush=True)
    check_viewport(1)
    export()
    check_viewport(1)
    dwg_export = save("QA-Spaces-export.dwg",settle=True)
    sheet = save("spaces-export.dxf",settle=True)
    assert not records(sheet)
    doc = ezdxf.readfile(sheet)
    assert doc.header["$TILEMODE"] == 0 and doc.layouts.active_layout().name == "Проверка"

    def check_spaces(document):
        # HATCH передаётся через add_entities, TEXT через drawing.write.
        for name, count in (("Model", 2), ("Проверка", 1)):
            layout = document.layouts.get(name)
            assert len(layout.query("HATCH")) == count, name
            assert sum(t.dxf.text == "Марка" for t in layout.query("TEXT")) == count, name

    check_spaces(doc)
    act("undo")
    check_viewport(1)
    assert read("spaces-undo") == data
    restored = ezdxf.readfile(out/"spaces-undo.dxf")
    assert restored.header["$TILEMODE"] == 0 and restored.layouts.active_layout().name == "Проверка"
    fresh(dwg_export)
    doc = ezdxf.readfile(save("spaces-export-reopened.dxf",settle=True))
    paper = doc.layouts.get("Проверка").dxf_layout.dxf
    assert (paper.paper_width,paper.paper_height) == (420,297)
    for name,height,angle in (("Model",350,30),("Проверка",3.5,0)):
        marks = [t for t in doc.layouts.get(name).query("TEXT") if t.dxf.text=="Марка"]
        assert len(marks) == (2 if name=="Model" else 1)
        for t in marks:
            assert abs(t.dxf.height-height)<1e-6 and abs(t.dxf.rotation-angle)<1e-6
    print("Cyrillic, whole words, COPY, axis, 30 degrees, 1:100, layouts and export OK",flush=True)

    # Те же четыре объекта на листе с включённым видовым экраном модели 1:100.
    layout = restored.layouts.get("Проверка")
    if not layout.query("VIEWPORT"):
        layout.reset_viewports()
    vp = layout.add_viewport(center=(245, 159), size=(265, 210),
                             view_center_point=(7500, 7800), view_height=21000, status=2)
    vp.dxf.id = 2
    vp.dxf.flags |= 1 << 15  # Включён.
    restored.saveas(out/"viewport.dxf")
    fresh(out/"viewport.dxf")
    act("layout_activate", name="Проверка")
    check_viewport(1)
    start("EXPORT_ACAD")
    field("cancel")
    check_viewport(1)
    export()
    check_viewport(2)
    viewport_export = save("QA-Viewport-export.dwg", settle=True)
    act("undo")
    # Undo откатывает объекты, режим редактирования на той же вкладке сохраняется.
    check_viewport(2)
    assert read("viewport-undo") == data
    act("redo")
    wait_graphics(act)
    check_viewport(2)
    redo = save("viewport-redo.dxf", settle=True)
    assert not records(redo)
    check_spaces(ezdxf.readfile(redo))

    # После Undo остались в MSPACE. Повторный запуск в этом режиме
    # должен сохранить и активный вид, и владельцев примитивов.
    act("undo")
    check_viewport(2)
    assert read("viewport-again") == data
    export()
    check_viewport(2)
    mspace = save("mspace-export.dxf", settle=True)
    assert not records(mspace)
    check_spaces(ezdxf.readfile(mspace))

    fresh(viewport_export)
    reopened = save("viewport-reopened.dxf", settle=True)
    assert not records(reopened)
    drawing = ezdxf.readfile(reopened)
    check_spaces(drawing)
    layout = drawing.layouts.get("Проверка")
    assert drawing.header["$TILEMODE"] == 0 and drawing.layouts.active_layout().name == layout.name
    active = drawing.entitydb[layout.dxf.viewport_handle]
    assert active.dxftype() == "VIEWPORT" and active.dxf.handle == vp.dxf.handle
    assert (active.dxf.id, active.dxf.height, active.dxf.view_height) == (2, 210, 21000)
    assert tuple(active.dxf.center) == (245, 159, 0)
    # При входе в ортогональный вид сверху редактор переносит центр в точку цели.
    assert tuple(active.dxf.view_center_point + active.dxf.view_target_point) == (7500, 7800, 0)

    def primitives(document, name):
        return Counter(e.dxftype() for e in document.layouts.get(name) if e.dxftype() != "VIEWPORT")

    for name in ("Model", "Проверка"):
        assert primitives(drawing, name) == primitives(doc, name)
    print("Export: PSPACE without viewport, MSPACE 1:100, cancel, Undo/Redo and saved viewport OK", flush=True)

    fresh()
    act("run",cmd="SETVAR INSUNITS 4")
    act("run",cmd="CANNOSCALE 1:50")
    start("LEVEL_PLAN")
    submit("value=2,345")
    point((200,150))
    plan = ezdxf.readfile(save("plan.dxf",settle=True))
    mark, = plan.modelspace().query("LWPOLYLINE")
    record = mark.get_extension_dict()["spds.net.levelplanmark"]
    record.reset([(1,record.tags[0].value.replace("msFalse","msTrue"))])
    plan.saveas(out/"masked.dxf")
    fresh(out/"masked.dxf")
    old = read("mask-source")
    export()
    plan = ezdxf.readfile(save("mask-export.dxf",settle=True))
    assert len(plan.modelspace().query("WIPEOUT")) == 1
    assert not records(out/"mask-export.dxf")
    act("undo")
    assert read("mask-undo") == old
    assert not ezdxf.readfile(out/"mask-undo.dxf").modelspace().query("WIPEOUT")
    print("Plan level, 1:50, WIPEOUT and one Undo OK", flush=True)


if __name__ == "__main__":
    run(lambda proc,tmp: check(proc,tmp,scenario))
