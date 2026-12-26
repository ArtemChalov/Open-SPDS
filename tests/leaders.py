"""Семь выносок. Необязательные внешние DWG содержат только эталонный набор."""
import json
import math
import os
from pathlib import Path
import time
import uuid
import xml.etree.ElementTree as ET
from compatibility import run

COMMANDS = ("POSITION", "LEADER", "LINEAR_MARK", "DETAIL_LEADER", "COMB", "CHAIN", "CUT_LEADER")
FIELDS = ("t1", "layers", "t1", "nn", "t1", "t1", "nn")
POINTS = (
    [(15, 85), (40, 112)],
    [(80, 85), (105, 103)],
    [(137, 89), (185, 115), (151, 105)],
    [(215, 85), (230, 94), (250, 114)],
    [(15, 15), (50, 50), (36, 15), (59, 20), None],
    [(115, 15), (135, 22), (148, 32), None, (175, 36)],
    [(215, 16), (237, 16), (267, 40)],
)


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args))+"\n")
        proc.stdin.flush()
        r = json.loads(proc.stdout.readline())
        assert r["ok"], (op, args, str(r)[:500])
        return r

    def act(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)

    def fresh(path=None):
        nonlocal doc
        send("new")
        if path:
            send("open", path=str(path))
        doc = send("state", protocol=1)["document_id"]

    def check_saved_records(count):
        result = send("records", protocol=1, collection="objects", limit=10000)
        assert result["next_offset"] is None
        entries = result["records"]
        dictionaries = [r for r in entries if r["type"].lower() == "dictionary"
                        and any(k.lower() == "spds.net.app" for k, _ in r["properties"]["entries"])]
        # A catalog and a leader payload can have the same key. Check their owners.
        owners = {int(r["handle"], 16) for r in dictionaries}
        names, payloads = [], []
        for record in entries:
            if record["type"].lower() != "xrecord":
                continue
            props = record["properties"]
            name = str(props.get("name", "")).lower()
            if name.startswith("spds.net."):
                (payloads if props["owner"] in owners else names).append(name)
        assert len(owners) == payloads.count("spds.net.app") == count, (count, payloads)
        assert len(payloads) == 2 * count and len(names) == 8, (payloads, names)
        for catalog in ("posleadstyle", "mtextstyle", "constructionmark", "nodalleader",
                        "crestedleader", "chainleader", "nodalsecantleader", "defstyles"):
            assert names.count("spds.net." + catalog) == 1, (catalog, names)

    def clear():
        act("select", clear=True)

    def pick(*handles):
        clear()
        act("select", handles=list(handles))

    def grips(h):
        pick(h)
        for _ in range(80):
            gs = {g["grip_id"]:g["point"] for g in send("grips", protocol=1)["plugin_grips"]
                  if g["handle"] == h}
            if 100 in gs and 101 in gs:
                return gs
            time.sleep(.035)
        raise AssertionError((h,gs))

    def start(cmd):
        state = act("start", cmd="SPDS_"+cmd)["state"]
        assert state["plugin_dialog"], (cmd, send("history", protocol=1)["entries"][-4:])
        return state["plugin_dialog"]["values"]

    def field(spec):
        return act("action", name="plugin_dialog", value=spec)["state"]["plugin_dialog"]

    def submit(*specs):
        for spec in specs:
            field(spec)
        left = field("submit")
        assert not left, {k:v for k,v in left["values"].items() if "hint" in k}

    def lines():
        return {r["handle"]:r["vertices"] for r in send("query",type="LWPOLYLINE")["entities"]}

    def point(p, k=1):
        if p is None:
            act("input", kind="enter")
        else:
            act("input", kind="point", point=[p[0]*k,p[1]*k,0])

    def save(name):
        clear()
        path = out/name
        assert send("save",path=str(path))["dropped_on_save"] == 0
        return path

    def plot(name, k=1, bounds=(0,0,290,135)):
        clear()
        act("start",cmd="SPDS_REGEN")
        for ext in ("svg","pdf"):
            path = out/(name+"."+ext)
            act("plot", path=str(path), paper="A3", orientation="Landscape",
                layout="Model",area="extents",center=True,scale=f"1:{k}")
            assert path.stat().st_size>1000
        act("capture",layout="Model",renderer="cpu",bounds=[x*k for x in bounds],
            view="region",aspect_fit=True,max_dimension=1600,include_spatial=False,path=str(out/(name+".png")))
        texts = list(ET.parse(out/(name+".svg")).iter("{http://www.w3.org/2000/svg}text"))
        labels = [t.text for t in texts]
        print(name, labels, flush=True)
        assert len(labels)>=7, labels
        if name in ("variants","variants-returned"):
            assert {"Ø16","±0,2","Угол 30°","У1","АС-20"}.issubset(labels),labels
        if name.startswith("leaders-"):
            assert len(labels)==14 and {"Плитка 10","АС-2","А-1","16"}.issubset(labels),labels

    def styles(cancel=False):
        start("STYLE")
        field("style_page=4")
        for i in range(7):
            field(f"lead_kind={i}")
            field("button=lead_copy")
            field("lead_nm=Линия "+str(i+1))
            field("lead_oh=2")
            field("button=lead_default")
        field("style_page=0")
        field("style_page=4")
        if cancel:
            field("cancel")
        else:
            submit()

    def create(i,k):
        before=lines()
        values=start(COMMANDS[i])
        assert FIELDS[i] in values
        specs=[FIELDS[i]+"="+str(10+i)]
        if i==0:
            specs+=["t2=А-1"]
        if i==1:
            specs=["line_text=Бетон 120", "button=replace_row", "line_text=Стяжка 50", "button=insert",
                   "line_text=Плитка 10", "button=insert"]
        if i in (3,6):
            specs+=["sn=7","na=АС-2"]
        submit(*specs)
        for p in POINTS[i]:
            point(p,k)
        new=set(lines())-set(before)
        assert len(new)==1,(COMMANDS[i],lines(),send("history",protocol=1)["entries"][-4:])
        return new.pop()

    def edit(h,i,change=None):
        pick(h)
        values=start("LEADER_EDIT")
        key=FIELDS[i]
        assert key in values,(h,i,list(values))
        val=values[key]["Table" if i==1 else "Text"]
        if change is not None:
            if i==1:
                submit("line_text="+change, "button=replace_row")
            else:
                submit(key+"="+change)
        else:
            field("cancel")
        clear()
        return val

    def properties(handles):
        pick(*handles)
        for _ in range(75):
            result=send("properties",protocol=1)
            for sections in result.values():
                if isinstance(sections,list):
                    for section in sections:
                        if isinstance(section,dict) and section.get("title")=="СПДС · Выноски":
                            if len(section.get("targets",handles))==len(handles):
                                return str(section)
            time.sleep(.04)
        raise AssertionError(str(result)[-450:])

    def switch_selection(hs):
        # Между выбором и началом команды нет паузы. После каждой серии
        # проверяем владельца ручек, вид свойств и снятие выделения.
        for batch in range(6):
            for j in range(9):
                pick(hs[(batch+j)%len(hs)])
                if j%3==0:
                    start("LEADER_EDIT")
                    field("cancel")
            end=([hs[batch]], hs[3:5], [])[batch%3]
            if end:
                pick(*end)
            else:
                clear()
            for _ in range(90):
                props=send("properties",protocol=1)
                sections=[s for group in props.values() if isinstance(group,list)
                          for s in group if isinstance(s,dict) and s.get("title")=="СПДС · Выноски"]
                points=send("grips",protocol=1)["plugin_grips"]
                if len(end)==1:
                    ok=(len(sections)==1 and "source_style" in str(sections[0])
                        and {g["handle"] for g in points}==set(end)
                        and {100,101}<={g["grip_id"] for g in points})
                elif end:
                    ok=(len(sections)==1 and "Выравнивание текста" in str(sections[0])
                        and "source_style" not in str(sections[0]) and not points)
                else:
                    ok=not sections and not points
                if ok:
                    break
                time.sleep(.015)
            else:
                raise AssertionError((end,sections,points))
        print("Rapid single, group and cleared selections OK",flush=True)

    def transformations(hs):
        before=lines()
        for command,point2 in (("MOVE",(10,20)),("ROTATE",(0,50)),("MIRROR",(0,50))):
            pick(*hs)
            act("start",cmd=command)
            point((0,0))
            point(point2)
            if command=="MIRROR":
                point(None)
            clear()
            after=lines()
            changed=sorted(set(after)-set(before),key=lambda h:int(h,16)) if command=="MIRROR" else hs
            assert len(changed)==7,(command,after)
            for h in hs:
                x,y=before[h][0]
                target={"MOVE":(x+10,y+20),"ROTATE":(-y,x),"MIRROR":(-x,y)}[command]
                found=[o for o in changed if math.dist(after[o][0],target)<1e-7]
                assert len(found)==1,(command,h,after)
                grips(found[0])
                edit(found[0],hs.index(h))
            clear()
            act("undo")
            assert lines()==before
            print(command,"owners editable, undo OK",flush=True)

    def variations(hs):
        for i,h in enumerate(hs):
            pick(h)
            start("LEADER_EDIT")
            if i==0:
                submit("tr=30","at=2","t1=%%c16","t2=%%p0,2","tools=1")
                point((34,80))
                assert 200 in grips(h)
            elif i==1:
                submit("button=down","ta=0","at=3")
                assert edit(h,i)==[["Стяжка 50"],["Плитка 10"],["Бетон 120"]]
            elif i==2:
                submit("t2=Угол 30%%d")
                grips(h)
                act("grip_drag",plugin="local.spds",grip_id=102,point=[161,102,0])
            elif i==3:
                submit("nn=У1","na=АС-17")
                grips(h)
                act("grip_drag",plugin="local.spds",grip_id=102,point=[225,95,0])
            elif i==4:
                submit("ls=2","at=6","tools=3")
                assert 200 in grips(h) and 201 not in grips(h)
            elif i==5:
                submit("at=7","tools=1")
                point((158,30))
                assert 202 in grips(h)
            else:
                submit("ht=1","na=АС-20")
        plot("variants")
        assert "%%c16"==edit(hs[0],0)
        fresh(save("variants.dwg"))
        verify(hs)
        assert 200 in grips(hs[0]) and 202 in grips(hs[5])
        pick(hs[0])
        v=start("POSITION_TOOLS")
        assert v["tr"]["Number"]==30
        field("cancel")
        before=lines()
        pick(hs[0])
        act("start",cmd="SPDS_POSITION_MOVE")
        point((48,110))
        assert lines()!=before
        act("undo")
        assert lines()==before
        pick(hs[0])
        act("start",cmd="SPDS_POSITION_FLIP")
        assert lines()[hs[0]][1][0]==-10
        act("undo")
        assert lines()==before
        print("Variants, extra grips and position tools OK",flush=True)

    def verify(handles):
        assert len(lines())==7 and not send("query",type="INSERT")["entities"]
        for i,h in enumerate(handles):
            grips(h)
            edit(h,i)

    def sample(var, name, change=False):
        path=Path(os.environ.get(var,""))
        if not path.is_file():
            return
        fresh(path)
        hs=sorted(lines(),key=lambda h:int(h,16))
        print(var, hs, flush=True)
        verify(hs)
        if var in ("SPDS_LEADERS_RETURN","SPDS_LEADERS_STYLE","SPDS_LEADERS_100"):
            assert edit(hs[1],1)==[["Плитка 10"],["Стяжка 50"],["Бетон 120"]]
            if var=="SPDS_LEADERS_STYLE":
                pick(hs[0])
                assert start("POSITION_ANGLE")["tr"]["Number"]==30
                field("cancel")
                plot("updated-style")
            if var=="SPDS_LEADERS_100":
                assert abs(send("header")["annotation_scale_value"]-.01)<1e-10
                plot("returned-100",100)
        if var=="SPDS_LEADERS_VARIANTS":
            assert edit(hs[0],0)=="%%c16"
            tip=grips(hs[0])[200]
            assert math.dist(tip[:2],(50.1032981438183,86.242092233491))<1e-8,tip
            assert len([n for n in grips(hs[5]) if n>=200])==3
            plot("variants-returned")
        if change:
            plot("reference",1,(120,30,410,170))
            for i,h in enumerate(hs):
                edit(h,i,str(31+i))
            for i,h in enumerate(hs):
                val=edit(h,i)
                assert (val[0][0] if i==1 else val)==str(31+i),val
            plot("edited",1,(120,30,410,170))
        fresh(save(name+".dwg"))
        verify(hs)

    assert json.loads(proc.stdout.readline())["ready"]
    out=Path(os.environ.get("SPDS_QA_OUTPUT",str(tmp)))
    out.mkdir(exist_ok=True,parents=True)
    doc=None
    sample("SPDS_LEADERS","edited",True)
    sample("SPDS_LEADERS_EXTRA","extra")
    sample("SPDS_LEADERS_RETURN","returned-check")
    sample("SPDS_LEADERS_BACK","back-check")
    sample("SPDS_LEADERS_STYLE","style-check")
    sample("SPDS_LEADERS_100","scale-check")
    sample("SPDS_LEADERS_VARIANTS","variants-check")
    for k in (1,100):
        fresh()
        act("run",cmd="SETVAR INSUNITS 4")
        act("run",cmd=f"CANNOSCALE 1:{k}")
        act("run",cmd="REGEN")
        for cmd in COMMANDS:
            start(cmd)
            field("cancel")
            start(cmd)
            submit()
            point((0,0))
            act("cancel")
            assert not lines()
        styles(True)
        assert start("POSITION")["source_style"]["Choice"]["index"]==0
        field("cancel")
        styles()
        act("undo")
        assert start("POSITION")["source_style"]["Choice"]["index"]==0
        field("cancel")
        act("redo")
        assert start("POSITION")["source_style"]["Choice"]["index"]==1
        field("cancel")
        hs=[create(i,k) for i in range(7)]
        verify(hs)
        assert edit(hs[1],1)==[["Плитка 10"],["Стяжка 50"],["Бетон 120"]]
        plot("leaders-"+str(k),k)
        for ext in ("dwg","dxf"):
            fresh(save(f"leaders-{k}."+ext))
            verify(hs)
        print(k,"creation, styles, DWG, DXF and edit OK",flush=True)
        if k==1:
            p=properties(hs)
            assert "Выравнивание текста" in p and "source_style" not in p,p
            assert "source_style" in properties(hs[:1])
            switch_selection(hs)
            transformations(hs)
            for i,h in enumerate(hs):
                before=lines()
                gs=grips(h)
                x,y,_=gs[100]
                act("grip_drag",plugin="local.spds",grip_id=100,point=[x-2,y+2,0])
                assert lines()[h]!=before[h], (h,gs)
                act("undo")
                assert lines()==before
                act("redo")
                assert lines()[h]!=before[h]
                act("undo")
                pick(h)
                act("start",cmd="COPY")
                point((0,0))
                point((0,165))
                point(None)
                copy,=set(lines())-set(before)
                original=edit(h,i)
                edit(copy,i,"К"+str(i))
                assert edit(h,i)==original and edit(copy,i)!=original
                pick(copy)
                act("start",cmd="ERASE")
                assert lines()==before
                act("undo")
                assert copy in lines()
                act("redo")
                assert copy not in lines()
            fresh(save("after-erase.dwg"))
            verify(hs)
            check_saved_records(7)
            print("Grips, copies, ERASE, undo and redo OK",flush=True)
            fresh(out/"leaders-1.dwg")
            variations(hs)
            fresh(out/"leaders-1.dwg")
            pick(*hs)
            act("start",cmd="ERASE")
            assert not lines()
            act("run",cmd="OOPS")
            # Первую печать нельзя предварять опросом палитры или ручек.
            act("start",cmd="SPDS_REGEN")
            restored=out/"oops-first.svg"
            act("plot",path=str(restored),paper="A3",orientation="Landscape",
                layout="Model",area="window",window=[0,0,290,135],center=True,scale="1:1")
            def labels(svg):
                return sorted(t.text for t in ET.parse(svg).iter("{http://www.w3.org/2000/svg}text"))
            assert labels(restored)==labels(out/"leaders-1.svg"),labels(restored)
            verify(hs)
            pick(*hs)
            act("start",cmd="ERASE")
            assert not lines()
            act("start",cmd="SPDS_REGEN")
            act("plot",path=str(out/"erased.svg"),paper="A3",orientation="Landscape",
                layout="Model",area="window",window=[0,0,290,135],center=True,scale="1:1")
            assert "Плитка" not in (out/"erased.svg").read_text(encoding="utf-8")
            fresh(save("erased.dwg"))
            assert not lines()
            check_saved_records(0)
            print("ERASE, OOPS, dictionaries and style catalogs in reopened DWG OK",flush=True)


if __name__=="__main__":
    run(check)
