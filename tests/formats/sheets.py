"""Проверка настоящего пространства листа и параметров печати из DWG."""
import os
from math import cos, radians, sin
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from compatibility import wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"])


def inspect(path, name, w, h):
    doc = ezdxf.readfile(path)
    layout = doc.layouts.get(name)
    page = layout.dxf_layout.dxf
    assert len(doc.modelspace().query("LINE")) == 2 and not doc.modelspace().query("LWPOLYLINE INSERT")
    print(name, page.plot_configuration_file, page.paper_size, page.plot_rotation, flush=True)
    size = (page.paper_width, page.paper_height)
    assert (size[::-1] if page.plot_rotation % 2 else size) == (w, h)
    assert page.plot_type == 5 and page.plot_paper_units == 1
    assert page.scale_numerator == page.scale_denominator == 1
    assert (page.left_margin, page.bottom_margin, page.right_margin, page.top_margin,
            page.plot_origin_x_offset, page.plot_origin_y_offset) == (0,)*6
    assert any(v.dxf.id == 1 for v in layout.query("VIEWPORT"))
    frame, = layout.query("LWPOLYLINE")
    assert list(frame.get_points("xy")) == [(0,0), (0,h), (w,h), (w,0), (0,0)]
    raw = frame.get_extension_dict()["spds.net.format"].tags[0].value
    tags = {s[:2]: s[2:] for s in raw.split("|")}
    assert tags["or"] == str(int(w>h))
    for link, pos in [("hb",(w-5,5)), ("hl",(20,5))]:
        block = doc.entitydb[f'{int(tags[link]):X}']
        assert block.dxf.owner == frame.dxf.owner
        assert block.dxf.insert.isclose((*pos,0)), block.dxf.insert
        assert block.dxf.xscale == block.dxf.yscale == 1
    return layout


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def open_page(path, name="Layout1"):
        fresh(path)
        act("layout_activate", name=name)

    def change():
        clear()
        h, = [h for h,o in model().items() if o["type"]=="Polyline" and o["space"].startswith("*Paper_Space")]
        act("select", handles=[h])
        values = start("FORMAT_EDIT")
        assert values["sync_page"]["Bool"]
        return values

    def render(stem, w, h, name="Layout1"):
        drawing = save(stem+".dwg", settle=True)
        # Проверяем исходную вкладку сразу после открытия, до layout_activate.
        fresh(drawing)
        dxf = save(stem+".dxf", settle=True)
        layout = inspect(dxf, name, w, h)
        assert layout.block_record.dxf.name == "*Paper_Space", (stem, name)
        header = layout.doc.header
        assert header["$TILEMODE"] == 0
        assert tuple(header["$PLIMMIN"])[:2] == (0, 0)
        assert tuple(header["$PLIMMAX"])[:2] == (w, h), (stem, header["$PLIMMAX"])
        # В режиме --serve открытие начинает сеанс в модели.
        act("layout_activate", name=name)
        page = layout.dxf_layout.dxf
        assert tuple(page.limmax)==(w,h,0), (stem,page.limmax)
        assert tuple(page.limmin)==(0,0,0)
        for ext in (".pdf",".svg"):
            wait_graphics(act)
            act("plot", path=str(out/(stem+ext)), layout=name)
        act("capture", layout=name, view="region", bounds=[0,0,w,h], renderer="cpu",
            max_dimension=1600, aspect_fit=True, include_spatial=False, path=str(out/(stem+".png")))
        texts = [e.text for e in ET.parse(out/(stem+".svg")).iter("{http://www.w3.org/2000/svg}text")]
        print(stem, texts, flush=True)
        assert "Копировал" in texts and {420:"Формат А3",210:"Формат А4",594:"Формат А2"}[w] in texts
        return layout

    open_page(os.environ["SPDS_SHEET_SOURCE"])
    values = change()
    assert values["size"]["Choice"]["index"] == 0
    submit()
    assert len(render("QA-Corrected",420,297).query("VIEWPORT")) == 2

    if returned := os.environ.get("SPDS_SHEET_RETURNED"):
        open_page(returned)
        values = change()
        assert values["copier"]["Text"] == "7", values["copier"]
        submit("copier=8")
        render("QA-Returned",420,297)
        assert change()["copier"]["Text"] == "8"
        field("cancel")

    open_page(os.environ["SPDS_FORMATS_BASE"])
    assert start("FRAME")["sync_page"]["Bool"]
    submit("type=0","size=0","code=QA-106")
    render("QA-Horizontal",420,297)
    change()
    submit("size=1")
    clear()
    act("run",cmd="UNDO 1")
    inspect(save("QA-UndoPage.dxf",settle=True),"Layout1",420,297)
    change()
    submit("size=1")
    start("LIBRARY")
    submit("title=Проверка 1:1")
    start("NOTE")
    submit("preset=1")
    point((45,215))
    vertical = render("QA-Vertical",210,297)
    note, = vertical.query("MTEXT")
    assert note.has_xdata("AcadAnnotative") and "AcDbContextDataManager" in note.get_extension_dict()
    act("layout_create", name="План", viewport=False)
    act("layout_activate", name="План")
    assert start("FRAME")["sync_page"]["Bool"]
    submit("type=0","size=0","code=ПЛАН-01")
    other = render("QA-Two",420,297,"План")
    assert len(other.query("INSERT")) == 2
    inspect(out/"QA-Two.dxf","Layout1",210,297)
    open_page(out / "QA-Two.dwg","План")
    wait_graphics(act)
    act("run", cmd="SPDS_FORMAT_EXPORT")
    open_page(out / "QA-Two-SPDS.dwg")
    both_pages = save("QA-Two-SPDS.dxf",settle=True)
    for name,w,h in [("Layout1",210,297),("План",420,297)]:
        regular = inspect(out/"QA-Two.dxf",name,w,h)
        assert not regular.dxf_layout.dxf.current_style_sheet
        assert tuple(regular.dxf_layout.dxf.limmax) == (w,h,0)
        assert sum(len(b.attribs) for b in regular.query("INSERT")) == 49
        blanks = [a.dxf for b in regular.query("INSERT") for a in b.attribs
                  if not a.dxf.text and a.dxf.halign==1 and a.dxf.valign==2 and not a.has_embedded_mtext_entity]
        assert len(blanks) == 8
        reset = []
        for a in blanks:
            angle = radians(a.rotation)
            expected = a.align_point + (sin(angle)*a.height/2, -cos(angle)*a.height/2, 0)
            if not a.insert.isclose(expected, abs_tol=1e-6, rel_tol=0):
                assert a.insert.isclose(a.align_point, abs_tol=1e-6, rel_tol=0), a.tag
                reset.append(a.tag)
        print(name, "Пустые поля без отступа после обычной записи", reset, flush=True)
        if os.getenv("SPDS_STRICT_SAVE") == "1":
            assert not reset, (name, reset)
        sheet = inspect(both_pages,name,w,h)
        assert not sheet.dxf_layout.dxf.current_style_sheet
        empty = [a.dxf for b in sheet.query("INSERT") for a in b.attribs
                 if not a.dxf.text and a.dxf.halign==1 and a.dxf.valign==2 and not a.has_embedded_mtext_entity]
        assert len(empty)==8
        for a in empty:
            assert abs(a.insert.distance(a.align_point)-a.height/2)<1e-6
    print("Копия двух листов для обмена OK",flush=True)
    open_page(out / "QA-Two.dwg")
    render("QA-First",210,297)
    inspect(out/"QA-First.dxf","План",420,297)
    act("layout_activate", name="Model")
    save("QA-Model.dwg", settle=True)
    print("Два независимых листа OK", flush=True)
    report = start("TABLE")
    assert report["columns"]["Table"][0][1] == "Формат"
    field("source=3")
    result = field("button=add_property")
    assert result["values"]["columns"]["Table"][-1][1]=="Лист чертежа", result["values"]["columns"]
    submit()
    point((5,90))
    fresh(save("QA-Report.dwg",settle=True))
    dxf = ezdxf.readfile(save("QA-Report.dxf",settle=True))
    table, = dxf.modelspace().query("ACAD_TABLE")
    cells = [tag.value for tag in table.xtags.get_subclass("AcDbTable") if tag.code==1]
    assert {"A4","A3","План","Layout1"} <= set(cells), cells
    print("Отчёт по форматам двух листов OK",flush=True)

    if both := os.environ.get("SPDS_SHEETS_RETURNED"):
        open_page(both)
        dxf = save("QA-BothBack.dxf", settle=True)
        a4 = inspect(dxf,"Layout1",210,297)
        a3 = inspect(dxf,"План",420,297)
        assert len(a3.query("VIEWPORT")) == 2
        assert "Проверка 1:1" == a4.query("MTEXT")[0].text
        def frame_on(layout):
            frame, = layout.query("LWPOLYLINE")
            return frame
        def raw(layout):
            return frame_on(layout).get_extension_dict()["spds.net.format"].tags[0].value
        def edit_layout(layout):
            clear()
            act("select",handles=[frame_on(layout).dxf.handle])
            return start("FORMAT_EDIT")
        assert "|cb4|" in raw(a4) and "|cb|" in raw(a3)
        assert edit_layout(a4)["copier"]["Text"]=="4"
        submit("copier=5")
        a4_returned=render("QA-BothEdited",210,297)
        assert "|cb5|" in raw(a4_returned)
        a3_returned=inspect(out/"QA-BothEdited.dxf","План",420,297)
        assert raw(a3_returned)==raw(a3)
        act("layout_activate",name="План")
        assert edit_layout(a3_returned)["copier"]["Text"]==""
        field("cancel")
        print("Независимая правка А4 и А3 после СПДС.NET OK",flush=True)

    if resized := os.environ.get("SPDS_RESIZED_RETURNED"):
        open_page(resized,"План")
        before = save("QA-ResizedInAutoCAD.dxf",settle=True)
        inspect(before,"Layout1",210,297)
        tab = ezdxf.readfile(before).layouts.get("План")
        frame, = tab.query("LWPOLYLINE")
        original = frame.get_extension_dict()["spds.net.format"].tags[0].value
        assert "|fv2|or1|mt1|" in original and "|nmАльбомный А3|" in original
        assert tab.dxf_layout.dxf.paper_height == 420
        act("select",handles=[frame.dxf.handle])
        editor = start("FORMAT_EDIT")
        assert editor["size"]["Choice"]["index"] == 2 and editor["sync_page"]["Bool"]
        submit()
        a2 = render("QA-A2",594,420,"План")
        inspect(out/"QA-A2.dxf","Layout1",210,297)
        fixed, = a2.query("LWPOLYLINE")
        assert fixed.get_extension_dict()["spds.net.format"].tags[0].value == original
        assert len(a2.query("VIEWPORT"))==2
        open_page(out / "QA-A2.dwg", "План")
        wait_graphics(act)
        act("run", cmd="SPDS_FORMAT_EXPORT")
        open_page(out / "QA-A2-SPDS.dwg", "План")
        exported = save("QA-A2-SPDS.dxf",settle=True)
        page = inspect(exported,"План",594,420)
        assert not page.dxf_layout.dxf.current_style_sheet
        assert tuple(page.dxf_layout.dxf.limmax) == (594,420,0)
        inspect(exported,"Layout1",210,297)
        open_page(out / "QA-A2.dwg", "План")
        act("select",handles=[fixed.dxf.handle])
        start("FORMAT_EDIT")
        submit("size=0")
        back = render("QA-BackA3",420,297,"План")
        restored, = back.query("LWPOLYLINE")
        assert restored.get_extension_dict()["spds.net.format"].tags[0].value == original.replace("|fv2|","|fv3|")
        inspect(out/"QA-BackA3.dxf","Layout1",210,297)
        print("А3 → А2 в СПДС.NET, совмещение А2 и возврат на А3 OK",flush=True)

    if a2_returned := os.environ.get("SPDS_A2_RETURNED"):
        open_page(a2_returned, "План")
        verified = save("QA-A2-Returned.dxf",settle=True)
        page = inspect(verified,"План",594,420)
        assert tuple(page.dxf_layout.dxf.limmax) == (594,420,0)
        assert not page.dxf_layout.dxf.current_style_sheet
        inspect(verified,"Layout1",210,297)
        print("Пределы листа А2 после AutoCAD OK",flush=True)
        if os.getenv("SPDS_ACTIVE_TEST"):
            clear()
            act("select",handles=[page.query("LWPOLYLINE")[0].dxf.handle])
            assert start("FORMAT_EDIT")["copier"]["Text"]=="6"
            submit("copier=7", "size=0")
            wait_graphics(act)
            current = save("QA-LivePages.dwg", settle=True)
            fresh(current)
            path = save("QA-LivePages.dxf",settle=True)
            a3 = inspect(path,"План",420,297)
            frame,=a3.query("LWPOLYLINE")
            assert "|cb7|" in frame.get_extension_dict()["spds.net.format"].tags[0].value
            assert a3.block_record.dxf.name=="*Paper_Space"
            assert tuple(a3.dxf_layout.dxf.limmax)==(420,297,0)
            a4=inspect(path,"Layout1",210,297)
            assert a4.query("MTEXT")[0].text=="Проверка 1:1"
            wait_graphics(act)
            act("plot",layout="План",path=str(out/"QA-LivePages.pdf"))
            print("СПДС.NET → 6, Open SPDS → 7 и А3, активная вкладка и А4 OK",flush=True)
            if returned := os.getenv("SPDS_LIVE_RETURNED"):
                fresh(returned)
                path=save("QA-LiveReturned.dxf",settle=True)
                tab=inspect(path,"План",420,297)
                assert tab.block_record.dxf.name=="*Paper_Space"
                assert tuple(tab.dxf_layout.dxf.limmax)==(420,297,0)
                assert not tab.dxf_layout.dxf.current_style_sheet
                assert len(tab.query("VIEWPORT"))==2
                inspect(path,"Layout1",210,297)
                frame,=tab.query("LWPOLYLINE")
                assert "|cb7|" in frame.get_extension_dict()["spds.net.format"].tags[0].value
                act("layout_activate",name="План")
                clear()
                act("select",handles=[frame.dxf.handle])
                assert start("FORMAT_EDIT")["copier"]["Text"]=="7"
                submit("size=2","copier=8")
                a2=render("QA-LiveAgain",594,420,"План")
                assert "|cb8|" in a2.query("LWPOLYLINE")[0].get_extension_dict()["spds.net.format"].tags[0].value
                print("Возврат А3 из AutoCAD, вторая правка А2 → 8 OK",flush=True)

    open_page(os.environ["SPDS_FORMATS_BASE"])
    start("FRAME")
    submit("type=4","size=0","sync_page=false","scale=2")
    point((111,23))
    open_page(save("QA-Manual.dwg",settle=True))
    manual=ezdxf.readfile(save("QA-Manual.dxf",settle=True)).layouts.get("Layout1")
    frame, = manual.query("LWPOLYLINE")
    assert list(frame.get_points("xy")) == [(111,23),(111,617),(951,617),(951,23),(111,23)]
    assert manual.dxf_layout.dxf.paper_size != "ISO_full_bleed_A3_(297.00_x_420.00_MM)"
    print("Ручной режим не меняет бумагу OK",flush=True)


if __name__ == "__main__":
    out.mkdir(parents=True, exist_ok=False)
    run(lambda p,t: check(p,t,scenario))
