"""Дуги и массивы. SPDS_AXIS_ARRAY — контрольный DWG с двумя дугами и двумя массивами."""
from pathlib import Path
import json
import math
import os
import shutil
import time
import uuid
import xml.etree.ElementTree as ET

from compatibility import run, wait_graphics


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:500])
        return result

    def state():
        return send("state", protocol=1)

    def act(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)

    def field(spec):
        return act("action", name="plugin_dialog", value=spec)["state"]

    def point(x, y):
        return act("input", kind="point", point=[x, y, 0])["state"]

    def lines():
        return {r["handle"]: r["vertices"] for r in send("query", type="LWPOLYLINE")["entities"]
                if len(r["vertices"]) == 2}

    def clear():
        act("select", clear=True)

    def grips(h, count, ready=lambda g: True):
        clear()
        act("select", handles=[h])
        for _ in range(90):
            g = {r["grip_id"]: r["point"] for r in send("grips", protocol=1)["plugin_grips"]
                 if r["handle"] == h}
            if len(g) == count and ready(g):
                return g
            time.sleep(.04)
        raise AssertionError((h, g))

    def marker(h, change=None):
        clear()
        act("select", handles=[h])
        form = act("start", cmd="SPDS_AXIS_EDIT")["state"]["plugin_dialog"]
        assert form, (h, lines())
        values = form["values"]
        if change:
            field("mark=" + change)
            field("submit")
        else:
            field("cancel")
        clear()
        return values["mark"]["Text"], values["both"]["Bool"]

    def hit(h, x, y, r=.25):
        for _ in range(65):
            send("select", clear=True, crossing=True, window=[x-r, y-r, x+r, y+r])
            if state()["selection"] == [h]:
                clear()
                return
            time.sleep(.05)
        raise AssertionError((h, x, y, state()["selection"]))

    def save(name):
        clear()
        dst = out / name
        assert send("save", path=str(dst))["dropped_on_save"] == 0
        return dst

    def reopen(dst):
        nonlocal doc
        send("new")
        send("open", path=str(dst))
        doc = state()["document_id"]

    def dialog(cmd, *fields):
        form = act("start", cmd=cmd)["state"]["plugin_dialog"]
        assert form, cmd
        for arg in fields:
            form = field(arg)["plugin_dialog"]
        return form["values"]

    def submit():
        form = field("submit")["plugin_dialog"]
        assert not form, str(form and form["values"])[:600]

    def plot(name):
        wait_graphics(send)
        clear()
        for ext in ("svg", "pdf"):
            path = out / (name+"."+ext)
            act("plot", path=str(path), paper="A1", orientation="Landscape",
                layout="Model", area="extents", center=True, scale="1:100")
            assert path.stat().st_size > 1000
        labels = ["".join(el.itertext()) for el in ET.parse(out / (name+".svg")).iter(
            "{http://www.w3.org/2000/svg}text")]
        print(name, labels, flush=True)
        for label in ["1", "2", "3", "А", "Б", "В", "Г", "45°", "90°", "10000.00", "15000.00"]:
            assert label in labels, (name, label)
        return sorted(labels)

    def form_at(h, *fields):
        clear()
        act("select", handles=[h])
        return dialog("SPDS_AXIS_EDIT", *fields)

    def new():
        nonlocal doc
        send("new")
        doc = state()["document_id"]
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd="CANNOSCALE 1:100")
        act("run", cmd="REGEN")

    assert json.loads(proc.stdout.readline())["ready"]
    out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
    out.mkdir(exist_ok=True, parents=True)
    doc = None
    original = os.environ.get("SPDS_AXIS_ARRAY")
    if original:
        source = tmp / "source.dwg"
        shutil.copyfile(original, source)
        reopen(source)
        assert len(lines()) == 4, lines()
        for h, mark in [("2EF","1"), ("2F3","2")]:
            assert marker(h) == (mark, False)
            grips(h, 5)
        for h, count in [("307",4),("316",3)]:
            v = form_at(h)
            assert len(v["letters"]["Table"]) == count, v
            field("cancel")
        hit("307", 10773.213 - 5200, 15390.9866, 20)
        expected = plot("arrays-source")
        assert source.read_bytes() == Path(original).read_bytes()
        v = form_at("307","group=1","button=delete")
        assert len(v["letters"]["Table"]) == 3, v
        submit()
        assert len(form_at("307")["letters"]["Table"]) == 3
        field("cancel")
        clear()
        act("undo")
        assert len(form_at("307")["letters"]["Table"]) == 4
        field("cancel")
        print("Original DWG, grips, markers, dialog, edit and undo OK", flush=True)

    new()
    dialog("SPDS_ARC_AXIS")
    submit()
    point(0,0)
    point(0,0)
    act("cancel")
    assert not lines()
    dialog("SPDS_ARC_AXIS")
    submit()
    point(0,0)
    point(6000,0)
    point(0,9000)
    point(900,3000)
    act("input", kind="enter")
    arc, inner = sorted(lines(), key=lambda h:-lines()[h][0][0])
    assert marker(arc) == ("1",False) and marker(inner) == ("2",False)
    assert math.dist(lines()[inner][1],[0,3000]) < 1e-5, lines()
    assert math.dist(lines()[arc][1],[0,6000]) < 1e-5
    hit(arc,-2500,6000,25)
    dialog("SPDS_GRID", "group=1")
    v = field("button=add")["plugin_dialog"]["values"]
    assert v["letters"]["Table"][-1][2:]==["Г","","15000","5000"], v
    submit()
    point(15000,0)
    rect, = set(lines()) - {arc,inner}
    dialog("SPDS_POLAR_GRID")
    submit()
    point(53000,0)
    polar, = set(lines()) - {arc,inner,rect}
    print("Created",lines(), flush=True)
    assert not any(send("query",type=t)["entities"] for t in ("LINE","INSERT","CIRCLE","TEXT"))
    hit(rect,9800,15000,15)
    hit(polar,32800,0,15)
    hit(polar,48000,-5200,15)
    created = plot("arrays-new")
    act("capture", layout="Model",renderer="cpu",bounds=[-4200,-7000,55500,21700],
        view="region",aspect_fit=True,max_dimension=1600,include_spatial=False,path=str(out/"arrays-view.png"))
    if original:
        # Размеры нового чертежа имеют стиль Standard. В образце
        # линейные размеры полярного массива оформлены по SPDS_mm.
        canonical=lambda labels:sorted(x.removesuffix(".00") for x in labels)
        assert canonical(created) == canonical(expected), (created,expected)
    reopen(save("arrays-new.dwg"))
    assert marker(inner)==("2",False)
    assert len(form_at(rect)["letters"]["Table"])==4
    field("cancel")
    assert form_at(polar)["numbers"]["Table"][2][-2:]==["90","45"]
    field("cancel")
    hit(rect,9800,15000,15)
    assert plot("arrays-reopened") == created
    g = grips(arc,5)
    assert math.dist(g[36],[0,0,0])<1e-5
    act("grip_drag",plugin="local.spds",grip_id=36,point=[-1000,0,0])
    assert math.dist(lines()[arc][0],[5000,0])<1e-5,lines()
    g = grips(rect,48)
    # Выступ цифровой группы меняется любой из её ручек, а наклон
    # остаётся индивидуальным. Буквенная группа не сдвигается.
    left = g[114]
    act("grip_drag", plugin="local.spds", grip_id=126, point=[22000, -5700, 0])
    g = grips(rect, 48, lambda points: points[125][0] > points[124][0])
    assert g[125][0] > g[124][0] and g[105][0] == g[104][0]
    act("grip_drag", plugin="local.spds", grip_id=124, point=[20000, -4700, 0])
    g = grips(rect, 48, lambda points: abs(points[124][1] + 4700) < 1e-6)
    assert g[114] == left
    assert all(abs(g[k][1]+4700) < 1e-6 for k in (104,124,144)), g
    assert g[125][0] > g[124][0]
    act("undo")
    g = grips(rect, 48, lambda points: abs(points[124][1] + 3700) < 1e-6)
    assert all(abs(g[k][1]+3700) < 1e-6 for k in (104,124,144)), g
    act("redo")
    reopen(save("arrays-bend.dwg"))
    g = grips(rect, 48, lambda points: abs(points[124][1] + 4700) < 1e-6)
    assert all(abs(g[k][1]+4700) < 1e-6 for k in (104,124,144)), g
    assert g[125][0] > g[124][0] and g[114] == left
    act("grip_drag",plugin="local.spds",grip_id=120,point=[21000,7700,0])
    assert form_at(rect)["numbers"]["Table"][1][-2:] == ["6000","6000"]
    field("cancel")
    g = grips(polar,39)
    act("grip_drag",plugin="local.spds",grip_id=120,point=[53000-5000*math.sqrt(3),5000,0])
    assert abs(float(form_at(polar)["numbers"]["Table"][1][-1])-30)<1e-6
    field("cancel")
    reopen(save("arrays-edited.dwg"))
    assert form_at(rect)["numbers"]["Table"][2][-1] == "4000"
    field("cancel")
    clear()
    print("Arcs, offsets, grids, plot, grip edits and DWG reopen OK",flush=True)

    new()
    dialog("SPDS_GRID","screen=false","x=9000","y=4000","rotation=30","chain=false","total=false","letter_chain=false","letter_total=false","index=true")
    submit()
    h, = lines()
    assert math.dist(lines()[h][0],[9000,4000]) < 1e-6
    assert math.dist(lines()[h][1],[9000+math.sqrt(3)*.5,4000.5]) < 1e-6
    hit(h, 9000-2500*math.cos(math.pi/6), 4000-1250, 20)
    v=form_at(h)
    assert not v["chain"]["Bool"] and not v["total"]["Bool"]
    assert v["numbers"]["Table"][0][0]=="1c" and v["letters"]["Table"][0][0]=="А",v
    field("cancel")
    print("Manual placement, indices, rotation and disabled dimensions OK",flush=True)
    v=form_at(h,"remove_number=1","button=delete")
    assert [r[2] for r in v["numbers"]["Table"]] == ["1","3"], v
    assert v["numbers"]["Table"][1][-1] == "10000"
    submit()
    assert len(form_at(h)["numbers"]["Table"])==2
    field("cancel")
    clear()
    act("select",handles=[h])
    act("start",cmd="COPY")
    point(0,0)
    point(25000,0)
    act("input",kind="enter")
    copied,=set(lines())-{h}
    v=form_at(copied,"button=add")
    assert len(v["numbers"]["Table"])==3
    submit()
    assert len(form_at(h)["numbers"]["Table"])==2
    field("cancel")
    assert len(form_at(copied)["numbers"]["Table"])==3
    field("cancel")
    print("Selected row deletion and independent array copy OK",flush=True)
    if os.environ.get("SPDS_GRID_RETURNED"):
        back=tmp/"returned.dwg"
        shutil.copyfile(os.environ["SPDS_GRID_RETURNED"],back)
        reopen(back)
        v=form_at("A7")
        assert [row[-1] for row in v["numbers"]["Table"]]==["0","30","60"],v
        field("cancel")
        hit("A7",53000-20200*math.sqrt(3)/2,10100,15)
        assert marker("98")==("1",False)
        v = form_at("A7","group=1","button=add")
        assert len(v["letters"]["Table"])==4
        submit()
        reopen(save("arrays-back.dwg"))
        hit("A7",53000-25200*math.sqrt(3)/2,12600,15)
        print("DWG 45+45 -> 30+60, edit and second reopen OK",flush=True)

    if os.environ.get("SPDS_GRID_INDEX"):
        index=tmp/"index.dwg"
        shutil.copyfile(os.environ["SPDS_GRID_INDEX"],index)
        reopen(index)
        v=form_at("10D")
        assert not v["chain"]["Bool"] and v["letter_chain"]["Bool"],v
        assert v["index"]["Bool"] and not v["letter_index"]["Bool"]
        assert v["numbers"]["Table"][0][0]=="1c"
        field("cancel")
        x,y=lines()["10D"][0]
        hit("10D", x,y-4500,20)
        hit("10D", x-5200,y,20)
        print("Separate dimension flags and indices from DWG OK",flush=True)


if __name__ == "__main__":
    run(check)
