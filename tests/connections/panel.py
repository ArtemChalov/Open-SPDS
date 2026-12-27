"""Соединения. Ввод с ленты, сохранение DWG, чтение, печать и правка."""
from pathlib import Path
import os
import sys
import time
import xml.etree.ElementTree as ET
import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from compatibility import wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"])
assembly = ["WELD_RODS","WELD_ROD_PLATE","WELD_LAP","WELD_BUTT","WELD_BUTT_DOUBLE","WELD_BUTT_V","WELD_BUTT_X","WELD_TEE","WELD_CORNER","WELD_BEVEL"]
joints = ["JOINT_WELD","JOINT_SOLDER","JOINT_GLUE","JOINT_STITCH","JOINT_STAPLE","JOINT_ANGLE"]
keys = ["spds.net."+k for k in ("weldjoint", "weldleg", "weldassembly", "deadjoint")]


def records(path, layout="Model"):
    doc = ezdxf.readfile(path)
    table = doc.rootdict["spds.net.defstyles"].tags[0].value.split("|")
    data = {}
    for p in doc.layouts.get(layout).query("LWPOLYLINE"):
        if not p.has_extension_dict:
            continue
        ext = p.get_extension_dict()
        for code, key in enumerate(keys, 23):
            if key not in ext:
                continue
            assert p.get_xdata("SPDS.NET")[0].value == "SPDS.NET"
            assert [(t.code,t.value) for t in ext["spds.net.app"].tags] == [(90,code)]
            raw, = ext[key].tags
            assert raw.code == 1 and raw.value.startswith("xd"+str(code)+"|")
            assert ("|vr2|" in raw.value) == (code == 24)
            ids = {s.value.split("|")[1][2:] for s in doc.rootdict[key].tags}
            assert table[code] in ids and any("|si"+s+"|" in raw.value for s in ids)
            data[p.dxf.handle] = (raw.value, list(p.get_points("xyb")))
    return data


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def init(k=1):
        fresh()
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd=f"CANNOSCALE 1:{k}")

    def write(stem, layout="Model"):
        fresh(save(stem+".dwg", settle=True))
        data = records(save(stem+".dxf", settle=True), layout)
        if layout != "Model":
            act("layout_activate", name=layout)
        return data

    def add(cmd, pts, args=None, k=1):
        clear()
        before = set(model())
        if args is None:
            act("start", cmd="SPDS_"+cmd)
        else:
            start(cmd)
            submit(*args)
        for p in pts:
            point(p, k)
        created = set(model())-before
        assert len(created)==1, (cmd, pts, created)
        return created.pop()

    if samples := os.environ.get("SPDS_CONNECTION_SAMPLES"):
        for path in sorted(Path(samples).glob("*.dwg")):
            fresh(path)
            data = records(save(path.stem+"-read.dxf", settle=True))
            assert data
            for h, (raw, _) in data.items():
                current = edit(h)
                assert "source_style" in current
                if raw.startswith("xd23"):
                    edit(h, "sd="+str(1-current["sd"]["Choice"]["index"]))
                if raw.startswith("xd24"):
                    edit(h, "cl=7")
                if raw.startswith("xd26"):
                    edit(h, "nm=18")
            saved = write(path.stem+"-edit")
            for h in saved:
                assert edit(h)
            plot(path.stem+"-check", 1, 0)
            print("SPDS.NET",path.name,len(data),flush=True)
        return

    for k in (1, 100):
        init(k)
        for i in range(16):
            x, y = 10+80*(i//4), 141-17*(i%4)
            params = [f"tp={i}"]
            if i == 1:
                params.append("al=8")
            add("WELD", [(x,y),(x+60,y),None], params, k)
        for i, cmd in enumerate(joints):
            x, y = 10+100*(i%3), 48-38*(i//3)
            args = [f"nm={i+1}"]
            if not i:
                args.extend(["cl=true","mn=true","ds=С2","ls=5","js=20","jk=1","st=50"])
            add(cmd, [(x,y),(x+18,y+21)], args, k)
        data = write(f"QA-Seams-{k}")
        assert len(data)==22
        for i,(h,(raw,_)) in enumerate(data.items()):
            fields = edit(h)
            if i<16:
                assert f"|tp{i}|" in raw and fields["tp"]["Choice"]["index"]==i
            else:
                assert f"|ot{i-16}|" in raw and fields["ot"]["Choice"]["index"]==i-16
        plot(f"seams-{k}",k,12)
        print("16 seams and 6 labels", k, flush=True)

    init()
    def cmd(c):
        act("run",cmd=c)
    for c in ["LINE 0,0 0,150","LINE 0,0 295,0","CIRCLE 25,125 8","CIRCLE 41,125 8",
              "CIRCLE 88,125 8","RECTANG 66,109 111,117","PLINE 175,125 225,125 245,138"]:
        cmd(c)
    def plate(x,y,w,h):
        cmd(f"RECTANG {x},{y} {x+w},{y+h}")
    plate(10,83,30,8)
    plate(30,75,30,8)
    for x in (80,132,184,236):
        plate(x,78,20,10)
        plate(x+22,78,20,10)
    plate(20,40,44,8)
    plate(38,18,8,22)
    plate(87,40,30,8)
    plate(117,16,8,24)
    plate(165,40,30,8)
    plate(195,16,8,32)
    leg=add("WELD_LEG", [(10,0),(0,10)])
    parts = [[(17,125),(49,125),(33,141)],[(88,133),(100,117)],[(17,91),(50,75),(51,93)]]
    for x in (80,132,184,236):
        parts.append([(x+20,83),(x+22,83),(x+30,91)])
    parts.extend([[(30,48),(38,24),(28,29)],[(92,48),(125,22),(130,52)],[(171,48),(203,24)]])
    hs = [add(command, pts) for command, pts in zip(assembly, parts)]
    act("start", cmd="SPDS_WELD_POLY")
    point((190,125))
    submit("tp=15")
    data = write("QA-Parts")
    assert len(data)==12
    assert data[leg][1]==[(0,0,0),(5,0,0),(0,5,0),(0,0,0)]
    for h, tp, wt in zip(hs,[0,1,2,3,3,3,3,4,5,5],[0,0,0,1,2,3,4,1,1,1]):
        raw = data[h][0]
        assert f"|tp{tp}|" in raw and raw.endswith(f"|wt{wt}")
        assert edit(h)
    plot("parts", 1, 0, [-5,-5,300,155])
    print("Leg, conversion and all 10 assemblies OK",flush=True)
    clear()
    act("select",handles=[hs[0]])
    assert "sr" in start("CONNECTION_EDIT")
    submit("sr=true")
    clear()
    edit(hs[2], "op=true")
    edit(hs[3], "wt=3")
    edit(hs[7], "sr=true")
    data = write("QA-Changed")
    assert "|sl1|sr1|" in data[hs[0]][0] and "|sl1|sr1|" in data[hs[7]][0]
    assert "|op1|" in data[hs[2]][0]
    assert len(data[hs[3]][1]) == 7 and data[hs[3]][0].endswith("wt4")
    plot("changed", 1, 0, [-5,-5,300,155])

    # Отдельные точки стержня в XRecord записаны в координатах модели.
    rod=hs[1]
    for operation, p, expected in [
            ("MOVE",(20,30),(108,155,108,147)),
            ("ROTATE",(0,50),(-125,88,-117,88)),
            ("COPY",(20,30),(108,155,108,147))]:
        clear()
        act("select",handles=[rod])
        act("start",cmd=operation)
        point((0,0))
        point(p)
        if operation=="COPY":
            point(None)
        moved=records(save("QA-Rod-"+operation+".dxf",settle=True))
        target=rod
        if operation=="COPY":
            target,=set(moved)-set(data)
            assert moved[rod]==data[rod]
        actual=[float(v[4:]) for v in moved[target][0].split("|") if v.startswith(("p1x2","p1y2"))]
        assert len(actual)==4 and all(abs(x-y)<1e-8 for x,y in zip(actual,expected)), (operation,actual)
        act("undo")
        assert records(save("QA-Undo-"+operation+".dxf",settle=True))[rod]==data[rod]
    print("Rod and plate MOVE, ROTATE, COPY and undo keep both auxiliary points OK",flush=True)

    init()
    start("STYLE")
    field("style_page=10")
    for i, specs in enumerate([["hr=3","wt=4"],["cl=6"],[],["jn=71","gt=ГОСТ 5264","sm=Р","cw=1"]]):
        field(f"conn_kind={i}")
        field("button=conn_copy")
        field(f"conn_nm=Проверка {i}")
        for spec in specs:
            field("conn_"+spec)
        field("button=conn_default")
    submit()
    seam = add("WELD", [(15,100),(64,135),(115,113),None], [])
    label = add("JOINT_WELD", [(120,35),(104,62)], ["ex=false","se=1","sn=3","jk=2","r1=2","r2=3.2","r3=3","ls=5","st=60","js=15"])
    cmd("LINE 155,40 220,40")
    cmd("LINE 155,40 175,100")
    angle=add("WELD_LEG", [(170,40),(165,70)])
    cmd("CIRCLE 225,112 10")
    cmd("CIRCLE 237,128 10")
    rods=add("WELD_RODS", [(215,112),(247,128),(220,135)])
    data=write("QA-Style")
    for i,h in enumerate([seam, angle, rods, label]):
        assert edit(h)["source_style"]["Choice"]["text"] == f"Проверка {i}"
    assert "|tp4|sh3|" in data[seam][0] and "|cl6|" in data[angle][0]
    assert "|nm71|" in data[label][0] and "|gsГОСТ 5264|" in data[label][0]
    assert "|se1|sn3|" in data[label][0] and "|r12|r23.2|r33|" in data[label][0]
    labels = plot("style",1,4)
    assert "3.2" in labels
    if "\ue944" in labels:
        # Точки вставки TEXT после преобразования отдельной копии в СПДС.NET.
        # Окно 320×160 по центру альбомного листа A3.
        actual = {t.text: (float(t.get("x"))-50, 228.5-float(t.get("y")))
                  for t in ET.parse(out/"style.svg").iter("{http://www.w3.org/2000/svg}text")}
        for text, x, y in [("\ue940",80.974848,62.9), ("\ue944",79.182424,57.853409),
                           ("3.2",89.04,67), ("ГОСТ 5264-Р-Р-\ue951",23.267273,57.586742)]:
            ax, ay = actual[text]
            assert max(abs(ax-x), abs(ay-y)) < 0.001, (text,ax,ay)
        print("Weld marks and finish match SPDS.NET within 0.001 mm",flush=True)
    print("4 custom styles, angles, sides, leaders and surface finish OK",flush=True)
    for h,grip,spec,key in [(seam,101,"tp=12","tp"),(angle,101,"cl=9","cl"),(label,101,"nm=7","nm"),(rods,100,"sr=true","sr")]:
        before = model()
        x,y,_=grips(h,(grip,))[grip]
        act("grip_drag",plugin="local.spds",grip_id=grip,point=[x+7,y+3,0])
        assert model()[h]!=before[h]
        clear()
        act("undo")
        assert model()==before
        act("redo")
        assert model()[h]!=before[h]
        grips(h,(grip,))
        act("start",cmd="COPY")
        point((0,0))
        point((0,165))
        point(None)
        twin,=set(model())-set(before)
        edit(twin,spec)
        assert edit(twin)[key]!=edit(h)[key], (h,twin,key)
    assert len(write("QA-Copies"))==8
    print("Grips, undo, redo, independent copies OK",flush=True)

    init(100)
    act("layout_create", name="Швы", viewport=False)
    act("layout_activate", name="Швы")
    start("FRAME")
    submit("type=0","size=0","code=QA-23")
    sw = add("WELD", [(30,110),(125,110),None],["tp=0"])
    sj = add("JOINT_SOLDER",[(32,40),(66,73)],["nm=24"])
    cmd("LINE 150,65 198,65")
    cmd("LINE 150,65 150,100")
    sk = add("WELD_LEG",[(160,65),(150,80)])
    cmd("CIRCLE 150,140 10")
    cmd("CIRCLE 170,140 10")
    sa = add("WELD_RODS",[(140,140),(180,140),(160,162)])
    data=write("QA-Sheet","Швы")
    assert set(data)=={sw,sj,sk,sa}
    for ext in ["pdf","svg"]:
        wait_graphics(act)
        act("plot",path=str(out/("sheet."+ext)),layout="Швы")
    act("capture",layout="Швы",view="region",bounds=[0,0,420,297],renderer="cpu",
        max_dimension=1200,aspect_fit=True,include_spatial=False,path=str(out/"sheet.png"))
    assert "№24" in (out/"sheet.svg").read_text(encoding="utf8")
    edit(sw,"sd=0")
    edit(sj,"nm=77")
    data=write("QA-SheetEdit","Швы")
    assert "|nm77|" in data[sj][0] and "|sd0|" in data[sw][0]
    print("Paper space, print and edit OK",flush=True)

    arcs = ezdxf.new("R2018", units=4)
    for i, bulge in enumerate((0.5,-0.5)):
        x = i*100+10
        arcs.modelspace().add_lwpolyline([(x,50,bulge),(x+80,50,0)],format="xyb")
    arcs.saveas(out/"arcs.dxf")
    fresh(out/"arcs.dxf")
    cmd("CANNOSCALE 1:1")
    owners=list(model())
    for i,h in enumerate(owners):
        clear()
        act("select",handles=[h])
        start("WELD_POLY")
        submit("tp=4",f"sd={i}")
        clear()
        act("undo")
        assert not ezdxf.readfile(save("undo-"+h+".dxf",settle=True)).entitydb[h].has_xdata("SPDS.NET")
        act("redo")
        assert edit(h)["sd"]["Choice"]["index"]==i
    data=write("QA-Arcs")
    assert set(data)==set(owners)
    assert sorted(pts[0][2] for raw,pts in data.values())==[-0.5,0.5]
    plot("arcs",1,0,[0,0,200,100])
    act("select",handles=owners)
    for _ in range(80):
        props=act("properties")
        if "Тип сварного шва" in str(props) and "Сторона" in str(props):
            break
        time.sleep(0.025)
    else:
        raise AssertionError(str(props)[-400:])
    clear()
    print("Preselected arcs, both directions, palette, undo, redo OK",flush=True)

    init()
    h=add("JOINT_WELD",[(30,10),(50,40)],["nm=51","ds=С3","wm=Р"])
    for kind in (1,2,3,4,5,0):
        edit(h,f"ot={kind}")
        fields=edit(h)
        assert fields["ot"]["Choice"]["index"]==kind and fields["nm"]["Text"]=="51"
        assert ("ds" in fields)==(kind==0)
    assert "|dsС3|wmР|" in write("QA-Type")[h][0]
    print("All leader type changes keep hidden parameters OK",flush=True)


if __name__ == "__main__":
    run(lambda proc,tmp:check(proc,tmp,scenario))
