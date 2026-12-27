"""Один шов в четырёх видах, в том числе с разными масштабами вида и аннотаций."""
import os
from pathlib import Path
import xml.etree.ElementTree as ET

import ezdxf
from panel import run, check, records, wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"])
views = [(110, 204, 50, 50), (310, 204, 100, 100),
         (110, 91, 50, 100), (310, 91, 100, 50)]
tab = "Швы"


def add_views(path):
    doc = ezdxf.readfile(path)
    sheet = doc.layouts.get(tab)
    for old in list(sheet.query("VIEWPORT")):
        if old.dxf.id != 1:
            sheet.delete_entity(old)
    for i, (x, y, zoom, anno) in enumerate(views, 2):
        vp = sheet.add_viewport(center=(x,y), size=(170,62), view_center_point=(3000,0),
                                view_height=62*zoom, status=i)
        vp.dxf.id = i
        vp.dxf.flags = 32864
        scale = doc.rootdict["ACAD_SCALELIST"][f"1:{anno}"].dxf.handle
        vp.new_extension_dict().add_xrecord("ASDK_XREC_ANNOTATION_SCALE_INFO").reset([(340,scale)])
    doc.saveas(out/"views.dxf")


def measure(svg, height):
    lines = []
    for p in ET.parse(svg).iter("{http://www.w3.org/2000/svg}path"):
        d = p.get("d").split()
        if len(d) == 6 and d[0] == "M" and d[3] == "L":
            lines.append(tuple(float(d[i]) for i in (1,2,4,5)))
    result = []
    for x, y, zoom, anno in views:
        group = [(a,b,c,d) for a,b,c,d in lines if abs(a-x)<75 and abs(b-(297-y))<0.01]
        ticks = [round(b-d,3) for a,b,c,d in group if a == c]
        result.append((len(ticks), set(ticks)))
        assert any(abs(c-a-6000/zoom)<0.01 for a,b,c,d in group), (x,y,group)
        assert len(ticks) == 6000//(5*anno)-1 and set(ticks)=={height*anno/zoom}, (x,y,result)
    print(svg.stem,result,flush=True)


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def render(stem, height):
        act("layout_activate",name=tab)
        for ext in ("svg","pdf"):
            wait_graphics(act)
            act("plot",layout=tab,path=str(out/(stem+"."+ext)))
        wait_graphics(act)
        act("capture",layout=tab,view="region",bounds=[0,0,420,297],renderer="cpu",
            max_dimension=1450,aspect_fit=True,include_spatial=False,path=str(out/(stem+".png")))
        measure(out/(stem+".svg"),height)

    fresh()
    act("run",cmd="SETVAR INSUNITS 4")
    act("run",cmd="CANNOSCALE 1:100")
    start("WELD")
    submit("tp=0","sh=4","ss=5","sd=1")
    point((0,0))
    point((6000,0))
    point(None)
    clear()
    act("layout_create",name=tab,viewport=False)
    act("layout_activate",name=tab)
    start("FRAME")
    submit("type=0","size=0","code=QA-6054")
    add_views(save("base.dxf",settle=True))
    fresh(out/"views.dxf")
    act("layout_activate",name=tab)
    fresh(save("QA-Views.dwg",settle=True))
    before = records(save("before.dxf",settle=True))
    h, = before
    render("opened",4)
    for k in (50,100):
        act("layout_activate",name="Model")
        act("run",cmd=f"CANNOSCALE 1:{k}")
        act("start",cmd="SPDS_REGEN")
        render(f"model-{k}",4)
    act("layout_activate",name="Model")
    edit(h,"sh=6")
    render("changed",6)
    fresh(save("QA-ViewsEdit.dwg",settle=True))
    render("reopened",6)
    after = records(save("after.dxf",settle=True))
    assert after == {h:(before[h][0].replace("|sh4|","|sh6|"),before[h][1])}
    print("One owner, four viewports, DWG and edit OK",flush=True)


if __name__ == "__main__":
    run(lambda proc,tmp: check(proc,tmp,scenario))
