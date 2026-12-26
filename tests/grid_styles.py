"""Две коллекции стилей массивов в общем редакторе. Синтетические данные и необязательные DWG."""
import json
import os
from pathlib import Path
import uuid
import shutil
import time
import xml.etree.ElementTree as ET
from compatibility import run, wait_graphics


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args))+"\n")
        proc.stdin.flush()
        r = json.loads(proc.stdout.readline())
        assert r["ok"], (op, args, str(r)[:300])
        return r

    def act(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)["state"]

    def field(spec):
        return act("action", name="plugin_dialog", value=spec)["plugin_dialog"]

    def start(cmd="SPDS_STYLE"):
        form = act("start", cmd=cmd)["plugin_dialog"]
        assert form, send("history", protocol=1)["entries"][-4:]
        return form["values"]

    def submit():
        form = field("submit")
        assert not form, {k:v for k,v in form["values"].items() if "hint" in k}

    def fresh(path=None):
        send("new")
        if path:
            send("open", path=str(path))
        return send("state", protocol=1)["document_id"]

    def names():
        v = start()
        field("cancel")
        return [v[k]["Text"] for k in ("nm","rect_nm","polar_nm","name")]

    def draft():
        start()
        for spec in ("button=copy", "nm=Ось 25", "rd=6", "th=4", "button=default",
                     "style_page=2", "button=rect_copy", "rect_nm=Сетка 25", "rect_as=1",
                     "rect_dfa=31", "rect_dpd=12", "rect_da=false", "rect_dmi=3",
                     "button=rect_default", "style_page=1", "style=1", "name=Высоты",
                     "style_page=3", "button=polar_copy", "polar_nm=Сектор 25", "polar_ma=8",
                     "polar_dfd=26", "polar_dc=false", "button=polar_default"):
            v = field(spec)["values"]
        assert v["rect_as"]["Choice"]["index"] == 1 and v["rect_dfa"]["Number"] == 31
        assert v["name"]["Text"] == "Высоты" and v["polar_ma"]["Number"] == 8

    def lines():
        return {e["handle"]:e["vertices"] for e in send("query",type="LWPOLYLINE")["entities"]}

    def grid(polar, x, expect):
        before = lines()
        v = start("SPDS_POLAR_GRID" if polar else "SPDS_GRID")
        for group in ("", "letter_"):
            assert [v[group+k]["Bool"] for k in ("chain","total")] == expect, v
        submit()
        act("input", kind="point", point=[x,0,0])
        h, = set(lines())-set(before)
        return h

    def properties(handles):
        act("select",clear=True)
        act("select",handles=handles)
        for _ in range(60):
            result = send("properties",protocol=1)
            for sections in result.values():
                if isinstance(sections,list):
                    for section in sections:
                        if isinstance(section,dict) and section.get("title")=="СПДС · Массивы осей":
                            return str(section)
            time.sleep(.04)
        raise AssertionError(str(result)[-400:])

    def save(name):
        dst = out/name
        assert send("save",path=str(dst))["dropped_on_save"] == 0
        return dst

    assert json.loads(proc.stdout.readline())["ready"]
    out = Path(os.environ.get("SPDS_QA_OUTPUT",str(tmp)))
    out.mkdir(exist_ok=True,parents=True)
    doc = fresh()
    act("run",cmd="SETVAR INSUNITS 4")
    act("run",cmd="CANNOSCALE 1:100")
    act("run",cmd="REGEN")
    base = names()
    old = grid(False,0,[True,True])
    start()
    for spec in ("style_page=2","button=rect_copy","rect_nm=А|Б"):
        field(spec)
    assert field("submit")["values"]["rect_hint"]["Text"]
    field("cancel")
    start()
    for spec in ("button=copy","nm=Ссылка","style_page=2","button=rect_copy",
                 "rect_as=1","style_page=0","button=delete"):
        v=field(spec)["values"]
    assert v["nm"]["Text"]=="Ссылка"
    field("cancel")
    start()
    field("style_page=3")
    field("button=polar_copy")
    assert field("button=polar_delete")["values"]["polar_nm"]["Text"]==base[2]
    act("cancel")
    assert names()==base
    draft()
    field("cancel")
    assert names() == base
    draft()
    submit()
    expected = ["Ось 25","Сетка 25","Сектор 25","Высоты"]
    assert names() == expected, names()
    act("undo")
    assert names() == base, names()
    act("redo")
    assert names() == expected
    rect = grid(False,24000,[True,False])
    polar = grid(True,65000,[False,True])
    print("Drafts, defaults, old/new, undo and redo OK",flush=True)
    act("select",clear=True)
    pv=properties([rect])
    assert "Сетка 25" in pv and "Сектор 25" not in pv and "grid_style" in pv
    pv=properties([polar])
    assert "Сетка 25" not in pv and "Сектор 25" in pv and "dsr" in pv
    assert "grid_style" not in properties([rect,polar])
    assert "grid_style" in properties([old,rect])
    act("select",clear=True)
    wait_graphics(send)
    for ext in ("svg","pdf"):
        path = out/("styles-grid."+ext)
        act("plot", path=str(path), paper="A1", orientation="Landscape",
            layout="Model",area="extents",center=True,scale="1:100")
        assert path.stat().st_size>1000
    texts = list(ET.parse(out / "styles-grid.svg").iter("{http://www.w3.org/2000/svg}text"))
    assert [t.text for t in texts if t.get("fill")=="#00ff00"] == ["5000.00"] * 4
    assert [t.text for t in texts if t.text and "°" in t.text] == ["90°"]
    act("capture",layout="Model",renderer="cpu",bounds=[-8000,-7000,69000,24500],
        view="region",aspect_fit=True,max_dimension=1600,include_spatial=False,path=str(out/"styles-grid.png"))
    layout = lines()
    dst = save("styles-grid.dwg")
    doc = fresh(dst)
    assert names()==expected, names()
    assert layout==lines()
    for h,flags in [(old,[True,True]),(rect,[True,False]),(polar,[False,True])]:
        act("select",clear=True)
        act("select",handles=[h])
        v=start("SPDS_AXIS_EDIT")
        assert [v[k]["Bool"] for k in ("chain","total")]==flags
        field("cancel")
    act("select",clear=True)
    start()
    for spec in ("style_page=2","rect_nm=Сетка 26","rect_dfa=36","style_page=3","polar_ma=10"):
        field(spec)
    submit()
    assert names()[1]=="Сетка 26"
    act("undo")
    assert names()==expected
    dxf=save("styles-grid.dxf")
    doc=fresh(dxf)
    assert names()==expected, names()
    assert len(lines())==3
    print("DWG and DXF styles, print, rename OK",flush=True)
    doc=fresh()
    assert names()==base
    start()
    for spec in ("style_page=3", "button=polar_copy", "polar_nm=Без аннотаций",
                 "polar_an=false", "polar_us=25", "button=polar_default"):
        field(spec)
    submit()
    assert names()==[base[0],base[1],"Без аннотаций",base[3]]
    h=grid(True,0,[True,True])
    pv=properties([h])
    assert "Без аннотаций" in pv and 'value: "25"' in pv and 'value: "Нет"' in pv
    act("select",clear=True)
    doc=fresh(save("polar-scale.dwg"))
    assert names()==[base[0],base[1],"Без аннотаций",base[3]]
    print("Independent drawings, non-annotative scale OK",flush=True)
    for var, count in (("SPDS_GRID_NATIVE",10),("SPDS_GRID_STYLES",3),("SPDS_GRID_MIXED",16)):
        if not os.environ.get(var):
            continue
        source=Path(os.environ[var])
        sample=tmp/(var+".dwg")
        shutil.copyfile(source,sample)
        doc=fresh(sample)
        assert len(lines())==count,(var,len(lines()))
        v=start()
        if var!="SPDS_GRID_MIXED":
            assert v["rect_nm"]["Text"]=="Сетка 25" and v["polar_nm"]["Text"]=="Сектор 25"
            assert v["rect_dfa"]["Number"]==31 and v["polar_ma"]["Number"]==8
            if var=="SPDS_GRID_STYLES":
                assert v["polar_as"]["Choice"]["text"]=="Ось 25"
                assert v["rect_dmi"]["Choice"]["index"]==3
            else:
                assert v["polar_dma"]["Choice"]["text"]=="SPDS_Angular"
            field("style_page=2")
            field("rect_styles=0")
            field("button=rect_default")
            field("rect_styles=1")
            assert field("button=rect_delete")["values"]["rect_nm"]["Text"]=="Сетка 25"
            field("cancel")
        else:
            field("style_page=2")
            field("button=rect_copy")
            field("rect_nm=Тест 16")
            field("button=rect_default")
            submit()
        original=lines()
        for h in original:
            act("select",clear=True)
            act("select",handles=[h])
            start("SPDS_AXIS_EDIT")
            field("cancel")
        act("select",clear=True)
        path=save(var+".dwg")
        doc=fresh(path)
        assert original==lines()
        if count==16:
            assert names()[1]=="Тест 16"
        else:
            assert names()[1:3]==expected[1:3]
        assert source.read_bytes()==sample.read_bytes()
        print(var,count,"objects, editable, reopen OK",flush=True)


if __name__=="__main__":
    run(check)
