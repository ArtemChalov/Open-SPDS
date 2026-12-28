"""Проверка панели «Форматы» в изолированном профиле Open CAD Studio без внешних шаблонов."""
from pathlib import Path
from functools import partial
import xml.etree.ElementTree as ET
import os
import json
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from compatibility import wait_graphics


def check_tables(path):
    """Проверяем содержимое ACAD_TABLE после DWG → DXF, без сторонних модулей."""
    catalog = Path(__file__).resolve().parents[2] / "src/extra/formats/schedules.json"
    data = json.loads(catalog.read_text(encoding="utf-8"))
    tables = []
    current = None
    with path.open(encoding="utf-8") as lines:
        for code, text in zip(lines, lines):
            code, text = int(code), text.rstrip("\r\n")
            if code == 0:
                current = [] if text == "ACAD_TABLE" else None
                if current is not None:
                    tables.append(current)
            elif current is not None:
                current.append((code, text))

    def origin(table):
        tags = dict(table)
        return float(tags[20]), float(tags[10])

    assert len(tables) == len(data["forms"]) == 31
    for table, form in zip(sorted(tables, key=origin), data["forms"]):
        for key, code in (("columns", 142), ("rows", 141)):
            dims = [round(float(v), 6) for k, v in table if k == code]
            assert dims == [round(x, 6) for x in form[key]], (form["name"], key)
        cells = []
        for k, v in table:
            if k == 171:
                cells.append({})
            if cells:
                cells[-1][k] = v
        assert len(cells) == len(form["rows"]) * len(form["columns"])
        labels = {(r, c): value for r, c, value in form["labels"]}
        spans = {}
        for top, left, bottom, right in form["merged"]:
            for r in range(top, bottom + 1):
                for c in range(left, right + 1):
                    spans[r, c] = (1, 1, 1)
            spans[top, left] = (0, right - left + 1, bottom - top + 1)
        for i, tags in enumerate(cells):
            r, c = divmod(i, len(form["columns"]))
            key = form["name"], r, c
            assert tags.get(1, "") == labels.get((r, c), ""), key
            assert tuple(int(tags[k]) for k in (173, 175, 176)) == spans.get((r, c), (0, 1, 1)), key
            fmt = data["formats"][form["styles"][r][c]]
            assert int(tags[170]) == fmt["align"] and float(tags[140]) == fmt["height"], key
            for edge, k in enumerate((279, 275, 276, 278)):
                assert int(tags[k]) == fmt["edges"][edge], key
                assert int(tags[k + 10]) == (edge in fmt.get("hide", [])), key


def scenario(out, fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def drawing(scale=1):
        fresh()
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd=f"CANNOSCALE 1:{scale}")

    def handles(kind):
        return [h for h, obj in model().items()
                if obj["space"] == "*Model_Space" and obj["type"] == kind]

    def change(h):
        clear()
        act("select", handles=[h])
        return start("FORMAT_EDIT")

    def reopen(name):
        fresh(save(name+".dwg", settle=True))
        save(name+".dxf", settle=True)

    drawing()
    for cmd in ["LINE 0,0 100,0", "LINE 0,10 100,10", "LINE 0,20 100,20",
                "LINE 0,0 0,20", "LINE 50,0 50,10", "LINE 100,0 100,20"]:
        act("run", cmd=cmd)
    start("TABLE_COLLECT")
    submit()
    point((-1,-1))
    point((101,21))
    point((110,20))
    assert len(handles("Table")) == 1 and len(handles("Line")) == 6
    reopen("QA-Grid")
    assert len(handles("Table")) == 1
    print("Сборка сетки с объединением OK", flush=True)

    drawing()
    start("LIBRARY")
    submit("category=Общие", "title=Контрольные размеры")
    start("NOTE")
    submit("preset=1")
    point((50,200))
    assert len(handles("MText")) == 1
    start("STAMP_NEW")
    submit("name=Проверка")
    point((0,100))
    start("STAMP")
    submit("stamp=20")
    point((200,100))
    reopen("QA-Library")
    assert len(handles("Block Reference")) == 2
    assert "Контрольные размеры" in " ".join(plot("QA-Library", 1, 1, [0,0,410,275]))
    print("Личная библиотека и штамп OK", flush=True)

    drawing()
    start("STYLE")
    field("button=fmt_copy")
    field("fmt_name=Контроль")
    field("fmt_inner=0.8")
    field("fmt_size=1")
    field("fmt_copier=Сидоров")
    field("button=fmt_default")
    xml = out / "QA-Styles.xml"
    field(f"fmt_file={xml}")
    field("button=fmt_export")
    assert xml.is_file() and "Сидоров" in xml.read_text(encoding="utf-8")
    submit()
    reopen("QA-Style")
    styles = start("STYLE")
    assert styles["fmt_name"]["Text"] == "Контроль", styles["fmt_name"]
    assert styles["fmt_inner"]["Number"] == 0.8
    field("cancel")
    drawing()
    start("STYLE")
    field(f"fmt_file={xml}")
    field("button=fmt_import")
    submit()
    reopen("QA-Import")
    assert start("STYLE")["fmt_name"]["Text"]=="Контроль"
    field("cancel")
    print("Стиль чертежа и XML OK", flush=True)

    defaults = start("FRAME")
    assert defaults["size"]["Choice"]["index"] == 1
    assert defaults["copier"]["Text"] == "Сидоров"
    submit("type=4")
    point((0,0))
    reopen("QA-Copier")
    assert "Сидоров" in plot("QA-Copier", 1, 1, [0,0,210,297])

    drawing(100)
    note = start("NOTE")
    assert note["scale"]["Number"]==100, note["scale"]
    submit("preset=1")
    point((400,4200))
    reopen("QA-Note100")
    svg = out / "QA-Note100.svg"
    wait_graphics(act)
    act("plot", path=str(svg), paper="A3", orientation="Landscape", layout="Model",
        area="window", window=[0,0,18000,5000], center=True, scale="1:100")
    labels = list(ET.parse(svg).iter("{http://www.w3.org/2000/svg}text"))
    assert "Контрольные размеры" == " ".join(e.text for e in labels)
    assert all(4.8 < float(e.attrib["font-size"]) < 4.9 for e in labels)
    assert b"ACDB_MTEXTOBJECTCONTEXTDATA_CLASS" in (out / "QA-Note100.dxf").read_bytes()
    print("Техническая надпись при 1:100 OK",flush=True)

    drawing(100)
    assert start("FRAME")["scale"]["Number"] == 1
    for spec in ["type=4","size=0","multiple=2","category=Мои листы","preset_name=Длинный лист","button=sheet_save","cancel"]:
        field(spec)
    start("FRAME")
    field("preset=1")
    restored=field("button=sheet_open")["values"]
    assert restored["multiple"]["Choice"]["index"] == 2, restored
    submit("scale=100")
    point((0,0))
    reopen("QA-Multiple")
    assert len(handles("Polyline")) == 1
    assert "Формат А3х3" in plot("QA-Multiple", 100, 1, [59000,0,90000,21000])

    drawing()
    for cmd in ["LINE 0,0 600,400","LINE 0,400 600,0"]:
        act("run", cmd=cmd)
    start("FRAME")
    submit("code=QA-17","stage=Р","sheet=2","title=Фасад")
    point((204.06026784979917,55.99999982998645))
    report = start("TABLE")
    assert report["columns"]["Table"][0][:4] == ["Формат"]*3+["20"]
    submit()
    point((418.8,291.5))
    start("SCHEDULE")
    submit()
    point((231.4,329.4))
    reopen("QA-Exchange")
    assert len(handles("Table")) == 2
    assert sorted(len(model()[h]["attribute_children"]) for h in handles("Block Reference")) == [5,44]
    labels = plot("QA-Exchange", 1, 10, [204.06026784979917,55.99999982998645,624.0602678497992,352.99999982998645])
    assert {"Формат А3","Копировал","Формат","A3","QA-17"} <= set(labels)
    main = next(h for h in handles("Block Reference") if len(model()[h]["attribute_children"])==44)
    change(main)
    submit("stamp0_0=QA-18")
    change(handles("Polyline")[0])
    submit("size=1","scale=2","x=10","y=15")
    reopen("QA-Resized")
    labels = plot("QA-Resized",2,3,[0,0,440,625])
    assert {"QA-18","Формат А4","A3"} <= set(labels)
    assert len(handles("Line")) == 2
    print("Построение, атрибуты, ссылки и изменение масштаба OK", flush=True)
    framed = handles("Polyline")[0]
    values = change(framed)
    assert values["main"]["Choice"]["index"] == 1 and values["side"]["Choice"]["index"] == 9
    submit("main=2","side=3","top=1","right=true","angle=90","scale=1","size=0")
    assert len(handles("Block Reference")) == 4, model().get(framed)
    assert change(framed)["angle"]["Number"] == 90
    field("cancel")
    clear()
    act("run", cmd="UNDO 1")
    assert len(handles("Block Reference")) == 2, handles("Block Reference")
    assert change(framed)["main"]["Choice"]["index"] == 1
    submit("main=2","side=3","top=1","right=true","angle=90","scale=1","size=0")
    reopen("QA-Swapped")
    assert len(handles("Block Reference")) == 4
    assert "QA-18" in plot("QA-Swapped",1,5,[-300,10,20,440])
    values = change(framed)
    assert values["top"]["Choice"]["index"] == 1 and values["right"]["Bool"]
    submit("main=1","side=9","top=0","right=false","angle=0")
    reopen("QA-Restored")
    assert len(handles("Block Reference")) == 2
    assert "QA-18" in plot("QA-Restored",1,5,[10,15,430,312])
    print("Замена, поворот, Undo и восстановление штампов OK", flush=True)

    drawing()
    counts = [44, 29, 11, 12, 27, 18, 44, 29, 1, 4, 9, 3, 8, 18, 5, 2, 1, 4, 5, 1]
    for i in range(len(counts)):
        start("STAMP")
        submit(f"stamp={i}")
        point((250*(i%4),350*(i//4)))
    target = out/"QA-Stamps-SPDS.dwg"
    wait_graphics(act)
    start("FORMAT_SAVE")
    submit(f"file={target}")
    assert target.is_file()
    regular = save("QA-Stamps.dwg", settle=True)
    fresh(target)
    assert len(handles("Block Reference")) == 20
    fresh(regular)
    save("QA-Stamps.dxf", settle=True)
    assert len(handles("Block Reference")) == 20
    refs = [obj for obj in model().values()
            if obj["space"] == "*Model_Space" and obj["type"] == "Block Reference"]
    assert sorted(len(obj["attribute_children"]) for obj in refs) == sorted(counts)
    print("20 stamps, 275 editable attributes OK", flush=True)
    if path := os.environ.get("SPDS_STAMPS_RETURNED"):
        import ezdxf
        def attributes(name):
            def xyz(pt):
                return None if pt is None else tuple(round(x,6) for x in pt)
            doc=ezdxf.readfile(save(name+".dxf",settle=True))
            data={}
            for ref in doc.modelspace().query("INSERT"):
                info=ref.get_extension_dict()
                assert info["spds.net.app"].tags[0].value==20
                key=ref.dxf.name
                assert key not in data
                data[key]=(xyz(ref.dxf.insert),info["spds.net.basicnotes"].tags[0].value.split("|fln")[0])
                for i,attr in enumerate(ref.attribs):
                    d=attr.dxf
                    value=attr.virtual_mtext_entity().text if attr.has_embedded_mtext_entity else d.text
                    data[key,i]=(d.tag,value,xyz(d.insert),xyz(d.align_point),d.height,d.halign,d.valign,d.style,round(d.rotation%360,5)%360)
            return data
        original=attributes("QA-AllOut")
        fresh(path)
        got=attributes("QA-AllBack")
        assert original.keys()==got.keys()
        mismatch=[k for k in original if original[k]!=got[k]]
        assert not mismatch,(len(mismatch),mismatch[:3],original[mismatch[0]],got[mismatch[0]])
        print("После AutoCAD совпали 20 надписей и",len(got)-20,"атрибутов",flush=True)
    for i, handle in enumerate(handles("Block Reference")):
        values = change(handle)
        assert "group0_0" in values, list(values)
        submit(f"stamp0_0=QA-{i + 1}")
    reopen("QA-StampEdits")
    edited = set()
    for handle in handles("Block Reference"):
        edited.add(change(handle)["group0_0"]["Fields"]["stamp0_0"]["Text"])
        field("cancel")
    assert edited == {f"QA-{i + 1}" for i in range(20)}
    print("20 stamps edited and reopened OK", flush=True)

    drawing()
    for i in range(31):
        start("SCHEDULE")
        submit(f"template={i}")
        point((800*(i%4),350*(i//4)))
    reopen("QA-Schedules")
    assert len(handles("Table")) == 31
    check_tables(out / "QA-Schedules.dxf")
    sizes = []
    for handle in handles("Table"):
        rows = change(handle)["matrix"]["Table"]
        sizes.append(sum(map(len, rows)))
        field("cancel")
    assert len(sizes) == 31 and sum(sizes) == 834
    print("31 native tables, 834 cells and 63 merges OK", flush=True)
    if path := os.environ.get("SPDS_TABLES_RETURNED"):
        import ezdxf
        def content(file):
            drawing=ezdxf.readfile(file)
            result={}
            for table in drawing.modelspace().query("ACAD_TABLE"):
                tags=table.xtags.get_subclass("AcDbTable")
                result[table.dxf.handle]=[(t.code,round(t.value,6) if isinstance(t.value,float) else t.value)
                    for t in tags if t.code in (141,142,171,172,173,174,175,176,1)]
            assert len(result)==31
            return result
        data=content(out/"QA-Schedules.dxf")
        fresh(path)
        got=content(save("QA-SchedulesBack.dxf",settle=True))
        assert got.keys()==data.keys()
        mismatch=[k for k in data if data[k]!=got[k]]
        assert not mismatch,(len(mismatch),mismatch[:3],data[mismatch[0]][:20],got[mismatch[0]][:20])
        print("После AutoCAD совпали данные, размеры и коды ячеек 31 таблицы",flush=True)


if __name__ == "__main__":
    def execute(p, tmp):
        out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp))).resolve()
        out.mkdir(exist_ok=True, parents=True)
        if (out / "QA-Styles.xml").exists():
            raise SystemExit("Для проверки экспорта стилей выберите новый каталог.")
        check(p, tmp, partial(scenario, out))

    # Исключаем установленную на компьютере библиотеку и в Windows.
    os.environ.pop("ProgramFiles", None)
    run(execute)
