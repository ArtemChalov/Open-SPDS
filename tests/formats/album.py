"""Все 48 листов в одном DWG, включая возврат из AutoCAD."""
import os
from pathlib import Path
import ezdxf
from sizes import catalog, check, check_output, run, wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"]).resolve()


def variants():
    for fv, portrait, landscape, short, long, first, widths in catalog:
        for multiple, x, y in [(1, short, long)] + [(m, long, z) for m, z in enumerate(widths, first)]:
            for index, w, h in [(portrait, x, y), (landscape, y, x)]:
                label = "Layout1" if (index, multiple) == (1, 1) else f"A{fv}x{multiple}-{w}x{h}"
                yield label, index, multiple, w, h, fv


def verify_album(path, active="A3x1-420x297"):
    doc = ezdxf.readfile(path)
    assert len(doc.layouts) == 49
    assert len(doc.modelspace().query("LINE")) == 2
    dimensions = {name: (w, h) for name, _, _, w, h, _ in variants()}
    assert tuple(doc.header["$PLIMMIN"])[:2] == (0, 0)
    assert tuple(doc.header["$PLIMMAX"])[:2] == dimensions[active], (active, doc.header["$PLIMMAX"])
    media = {}
    owners = set()
    order = set()
    for name, index, mt, w, h, fv in variants():
        tab = doc.layouts.get(name)
        page = tab.dxf_layout.dxf
        assert page.taborder > 0 and page.taborder not in order, name
        order.add(page.taborder)
        assert tab.block_record.dxf.handle not in owners
        owners.add(tab.block_record.dxf.handle)
        if name == active:
            assert tab.block_record.dxf.name == "*Paper_Space"
        assert (page.paper_width, page.paper_height) == (min(w,h), max(w,h)), name
        assert page.plot_rotation == int(w > h), name
        assert page.plot_paper_units == 1 and page.plot_type == 5
        assert page.scale_numerator == page.scale_denominator == 1
        assert (page.left_margin, page.bottom_margin, page.right_margin, page.top_margin,
                page.plot_origin_x_offset, page.plot_origin_y_offset) == (0,) * 6
        assert tuple(page.limmin) == (0,0,0) and tuple(page.limmax) == (w,h,0), (name,page.limmax)
        assert any(v.dxf.id == 1 for v in tab.query("VIEWPORT")), name
        frame, = tab.query("LWPOLYLINE")
        assert list(frame.get_points("xy")) == [(0,0),(0,h),(w,h),(w,0),(0,0)], name
        raw = frame.get_extension_dict()["spds.net.format"].tags[0].value
        assert f"|fv{fv}|or{int(w>h)}|mt{mt}|" in raw, (name,raw)
        windows = sorted((v.dxf.id, tuple(v.dxf.center), v.dxf.width, v.dxf.height)
                         for v in tab.query("VIEWPORT") if v.dxf.id != 1)
        media[name] = (page.plot_configuration_file, page.paper_size, page.taborder, windows)
        print(name, page.paper_size, "OK", flush=True)
    assert len(owners) == 48
    return media


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    source = out/"QA-Album.dwg"
    fresh(os.environ["SPDS_FORMATS_BASE"])
    for name, index, mt, w, h, fv in variants():
        if name != "Layout1":
            act("layout_create", name=name, viewport=False)
        act("layout_activate", name=name)
        assert start("FRAME")["sync_page"]["Bool"]
        submit("type=4", f"size={index}", f"multiple={mt-1}")
        wait_graphics(act)
    act("layout_activate", name="A3x1-420x297")
    wait_graphics(act)
    start("FORMAT_SAVE")
    submit(f"file={source}")
    assert source.is_file()
    fresh(source)
    media = verify_album(save("QA-Album.dxf", settle=True))
    print("48 вкладок, бумага, рамки и пределы OK", flush=True)
    if path := os.environ.get("SPDS_ALBUM_RETURNED"):
        fresh(path)
        active = os.environ.get("SPDS_ALBUM_ACTIVE", "A3x1-420x297")
        got = verify_album(save("QA-AlbumBack.dxf", settle=True), active)
        assert media == got, [name for name in media if media[name] != got[name]]
        print("48 вкладок после сохранения в AutoCAD OK", flush=True)
        for name, index, mt, w, h, fv in variants():
            act("layout_activate", name=name)
            check_output(act, name, "QA-Back-" + name, w, h, index, mt, fv)
            print(name, "SVG, PDF OK", flush=True)


if __name__ == "__main__":
    out.mkdir(parents=True, exist_ok=False)
    run(lambda p,t: check(p,t,scenario))
