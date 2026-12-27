"""Обозначения. Ввод, владельцы, выбор, обмен, восстановление и первая печать."""
import json
import os
from pathlib import Path
import time
import uuid
import xml.etree.ElementTree as ET
from compatibility import run, wait_graphics

def check(proc, tmp, scenario=None):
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

    def clear():
        act("select", clear=True)

    def pick(*handles):
        clear()
        act("select", handles=list(handles))

    def clear_before_undo():
        # При восстановлении владелец сохраняет дескриптор, а у ручек
        # нет ревизии. Дожидаемся снятия старых ручек до смены геометрии.
        clear()
        for _ in range(120):
            if not send("grips",protocol=1)["plugin_grips"]:
                return
            time.sleep(.01)
        raise AssertionError("active grips before undo")

    def grips(h, required=(100, 101)):
        pick(h)
        for _ in range(80):
            gs = {g["grip_id"]:g["point"] for g in send("grips", protocol=1)["plugin_grips"]
                  if g["handle"] == h}
            if all(key in gs for key in required):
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

    def point(p, k=1):
        if p is None:
            act("input", kind="enter")
        else:
            act("input", kind="point", point=[p[0]*k,p[1]*k,0])

    def save(name, *, settle=False):
        clear()
        if settle:
            wait_graphics(send)
        path = out/name
        assert send("save",path=str(path))["dropped_on_save"] == 0
        return path


    def model():
        return {r['handle']:r for r in send("query")["entities"]}

    def plot(name,k=1,minimum=10,window=None,**settings):
        window=window or [0,0,320*k,160*k]
        clear()
        wait_graphics(send)
        for ext in ("svg","pdf"):
            path=out/(name+"."+ext)
            act("plot",path=str(path),paper="A3",orientation="Landscape",layout="Model",
                area="window",window=window,center=True,scale=f"1:{k}",**settings)
            assert path.stat().st_size>1000
        act("capture",layout="Model",renderer="cpu",bounds=window,view="region",
            aspect_fit=True,max_dimension=1600,include_spatial=False,path=str(out/(name+".png")))
        labels=[e.text for e in ET.parse(out/(name+".svg")).iter("{http://www.w3.org/2000/svg}text")]
        print(name,labels,flush=True)
        assert len(labels)>=minimum,labels
        return labels

    def edit(h,*values):
        pick(h)
        data=start("SIGN_EDIT")
        if values:
            submit(*values)
        else:
            field("cancel")
        clear()
        return data

    def verify(hs):
        for h in hs:
            grips(h)
            assert "source_style" in edit(h)

    def build(k):
        fresh()
        act("run",cmd="SETVAR INSUNITS 4")
        act("run",cmd=f"CANNOSCALE 1:{k}")
        for command,points in [
            ("LINE",[(20,100),(95,125)]),("LINE",[(120,110),(182,110)]),
            ("LINE",[(210,100),(246,135)]),("CIRCLE",[(290,115),12]),
            ("RECTANG",[(170,15),(240,72)])]:
            args=" ".join(f"{p[0]*k},{p[1]*k}" if isinstance(p,tuple) else str(p*k) for p in points)
            act("run",cmd=command+" "+args)
        assert len(model())==5
        hs=[]
        for cmd,args,pts in [
            ("NODE",["nn=7","sn=2"],[(41,81)]),
            ("SLOPE",None,[(50,110),(50,130)]),
            ("END_MARK",None,[(135,110)]),
            ("FRAGMENT",["fv=Фрагмент 1"],[(65,88),(114,88),(86,70)]),
            ("CHANGE",["tv=2.1"],[(132,70),(146,86)]),
            ("MARKER",["sh=2","tv=11"],[(183,88),(199,88),None]),
            ("RANGE",None,[(228,117.5),(216,130),(243,102)]),
            ("ROOM",None,[(34,17),(135,17),(135,59),(34,59),None,(72,26)]),
            ("ROOM_POINT",None,[(200,36),(194,31)]),
            ("HOLE",None,[(271,53)]),
            ("HOLE_CIRCLE",None,[(278,115)])]:
            before=model()
            if args is None:
                act("start",cmd="SPDS_"+cmd)
            else:
                start(cmd)
                submit(*args)
            for p in pts:
                point(p,k)
            if cmd=="END_MARK":
                field("button=end_st_20")
                selected=field("button=end_et_16")["values"]
                assert [selected[side]["Choice"]["index"] for side in ("st","et")]==[20,16]
                submit()
            if cmd.startswith("ROOM"):
                submit("on=3","rm=4" if cmd=="ROOM_POINT" else "rm=0")
            after=model()
            new=sorted(set(after)-set(before),key=lambda h:int(h,16))
            if cmd=="HOLE_CIRCLE":
                assert set(before)==set(after)
                new=[r["handle"] for r in before.values() if r.get("center")==[290*k,115*k,0]]
            print(cmd,new,flush=True)
            assert len(new)==(2 if cmd=="MARKER" else 1),(cmd,send("history",protocol=1)["entries"][-6:])
            hs.extend(new)
        return hs

    def cancel_and_styles():
        fresh()
        for cmd in ("NODE","FRAGMENT","MARKER","CHANGE"):
            start(cmd)
            field("cancel")
            assert not model()
        for cmd in ("SLOPE","END_MARK","RANGE","ROOM","ROOM_POINT","HOLE","HOLE_CIRCLE"):
            act("start",cmd="SPDS_"+cmd)
            act("cancel")
            assert not model()
        for cmd in ("FRAGMENT","MARKER","CHANGE"):
            start(cmd)
            submit()
            point((40,10))
            act("cancel")
            assert not model()
        start("STYLE")
        field("style_page=5")
        field("button=sign_copy")
        field("sign_nm=Временный")
        field("button=sign_delete")
        field("cancel")
        start("STYLE")
        field("style_page=5")
        for i in range(9):
            field(f"sign_kind={i}")
            field("button=sign_copy")
            field(f"sign_nm=Образец {i}")
            field("button=sign_default")
        field("style_page=4")
        field("style_page=5")
        submit()
        act("undo")
        assert start("NODE")["source_style"]["Choice"]["index"]==0
        field("cancel")
        act("redo")
        assert start("NODE")["source_style"]["Choice"]["text"]=="Образец 0"
        submit("nn=А")
        point((50,50))
        h,=model()
        start("STYLE")
        field("style_page=5")
        submit("sign_nm=Узел А")
        assert edit(h)["source_style"]["Choice"]["text"]=="Узел А"
        fresh(save("signs-styles.dwg"))
        assert edit(h)["source_style"]["Choice"]["text"]=="Узел А"
        print("Cancel, nine style catalogs, default, rename, undo and redo OK",flush=True)

    def advanced(hs):
        before=model()
        for i in range(24):
            pick(hs[i%12])
        for batch in (hs[:1],hs[5:7],hs,[]):
            pick(*batch) if batch else clear()
            for _ in range(80):
                props=send("properties",protocol=1)
                groups=[g for values in props.values() if isinstance(values,list) for g in values
                        if isinstance(g,dict) and g.get("title","").startswith("СПДС · ") and "signs" in str(g)]
                gs=send("grips",protocol=1)["plugin_grips"]
                if not batch and not groups and not gs:
                    break
                if batch and groups and len(groups[0].get("targets",batch))==len(batch):
                    if (len(batch)==1)==bool(gs) and ("source_style" in str(groups))==(len(batch)<3):
                        break
                time.sleep(.025)
            else:
                raise AssertionError((batch,str(props)[-700:]))
        print("Rapid selections OK",flush=True)
        # После Undo повторяем цикл. Пока палитра не получила выбор,
        # редактор может выполнить обе точки раньше уведомления плагина.
        for cmd,p in [("MOVE",(10,20)),("ROTATE",(0,50))]*3:
            pick(*hs)
            for _ in range(120):
                pr=send("properties",protocol=1)
                if any(isinstance(g,dict) and g.get("title")=="СПДС · Обозначения" and "signs" in str(g)
                       for v in pr.values() if isinstance(v,list) for g in v):
                    break
                time.sleep(.01)
            else:
                raise AssertionError(str(pr)[-560:])
            act("start",cmd=cmd)
            point((0,0))
            point(p)
            clear()
            assert all(model()[h]!=before[h] for h in hs)
            verify(hs)
            target=(60,150) if cmd=="MOVE" else (-130,50)
            tip=grips(hs[1])[99]
            assert max(abs(x-y) for x,y in zip(tip,target))<1e-7,(cmd,tip)
            clear_before_undo()
            act("undo")
            assert model()==before,cmd
        print("Move and rotate owners 6/6, one undo per transform OK",flush=True)
        # Выбор копии сразу после COPY не должен менять источник,
        # даже если её дескриптор уже виден к моменту обработки события.
        for dy in (180,200,220):
            assert grips(hs[1])[99][:2]==[50,130]
            act("start",cmd="COPY")
            point((0,0))
            point((0,dy))
            point(None)
            copy,=set(model())-set(before)
            tip=grips(copy)[99]
            assert abs(tip[1]-130-dy)<1e-7,(dy,copy,tip)
            clear_before_undo()
            act("undo")
            assert model()==before
        print("Immediate selection of copied slope 3/3 OK",flush=True)
        for i,h in enumerate(hs):
            gs=grips(h)
            x,y,_=gs[100]
            act("grip_drag",plugin="local.spds",grip_id=100,point=[x-2,y+2,0])
            assert model()[h]!=before[h],(h,gs)
            act("undo")
            assert model()==before,h
            act("redo")
            assert model()[h]!=before[h]
            act("undo")
            grips(h)
            act("start",cmd="COPY")
            point((0,0))
            point((0,180))
            point(None)
            copy,=set(model())-set(before)
            if i==1:
                tip = grips(copy)[99]
                assert abs(tip[1]-310)<1e-7, (h, copy, tip)
            original=edit(h)
            edit(copy,"us=1.5")
            assert edit(h)==original and edit(copy)["us"]["Number"]==1.5
            pick(copy)
            act("start",cmd="ERASE")
            assert model()==before
            act("undo")
            assert copy in model()
            act("redo")
            assert copy not in model()
        print("All grips, edits of independent copies, undo, redo OK",flush=True)
        pick(*hs)
        act("start",cmd="ERASE")
        assert set(model()).isdisjoint(hs)
        act("run",cmd="OOPS")
        assert sorted(plot("signs-oops"))==sorted(labels)
        fresh(save("signs-oops.dwg"))
        verify(hs)
        print("OOPS, first print and reopen OK",flush=True)

    assert json.loads(proc.stdout.readline())["ready"]
    out=Path(os.environ.get("SPDS_QA_OUTPUT",str(tmp)))
    out.mkdir(exist_ok=True,parents=True)
    doc=None
    if scenario:
        return scenario(fresh,act,start,field,submit,point,save,model,plot,edit,grips,verify,clear)
    if os.environ.get("SPDS_SIGNS"):
        fresh(os.environ["SPDS_SIGNS"])
        hs=[format(h,"X") for h in (240,244,248,256,260,264,268,272,276,284,288,152)]
        labels=plot("signs-reference")
        assert {"4,217 м²","3,990 м²"}.issubset(labels)
        assert any(s in ("1:3.00", "\ue9491:3.00") for s in labels)
        verify(hs)
        for h,val in zip(hs,["sn=9","vt=2","et=17","fv=План","tv=3.1","tv=12","tv=13",
                              "fe=22","on=8","on=9","th=1","q1=1"]):
            edit(h,val)
        plot("signs-edited")
        fresh(save("signs-edited.dwg"))
        verify(hs)
    for key,name in (("SPDS_SIGNS_BACK","signs-back"),("SPDS_SIGNS_EDITED","signs-exchange")):
        if os.environ.get(key):
            fresh(os.environ[key])
            returned=plot(name)
            hs=[r["handle"] for r in model().values() if ("vertices" in r or r["type"]=="Circle")
                and r["handle"]!="99"]
            assert len(hs)==12,(name,hs)
            verify(hs)
            if name=="signs-back":
                assert {"8","Помещение","А"}.issubset(returned)
            else:
                assert {"План","3.1","12","13"}.issubset(returned)
    cancel_and_styles()
    if os.environ.get("SPDS_SIGNS_100"):
        fresh(os.environ["SPDS_SIGNS_100"])
        hs=[r["handle"] for r in model().values() if ("vertices" in r or r["type"]=="Circle")
            and r["handle"]!="99"]
        assert len(hs)==12
        verify(hs)
        assert {"39900,000 м²","42420,000 м²"}.issubset(plot("signs-return-100",100))
    for k in (50,100,1):
        hs=build(k)
        assert len(hs)==12
        owners=model()
        assert owners[hs[5]]["radius"]==12*k
        assert owners[hs[10]]["radius"]==5 and owners[hs[11]]["radius"]==12
        assert owners[hs[0]]["vertices"][1][0]==41*k+6
        for i,r in [(0,6),(5,6),(10,5),(11,12)]:
            g=grips(hs[i])
            assert abs(g[101][0]-g[100][0]-r*k)<1e-6
        labels=plot(f"signs-{k}",k)
        assert {"7","2","11","12","Фрагмент 1","2.1"}.issubset(labels)
        for ext in ("dwg","dxf"):
            fresh(save(f"signs-{k}."+ext))
            verify(hs)
        print(k,"DWG, DXF and edit OK",flush=True)

        if k==1:
            originals=hs
    # Две копии с одинаковыми вершинами и содержимым XRECORD.
    # Выбрать источник по совпадению строк невозможно. В API 104 известен
    # дескриптор результата и преобразование, применённое редактором.
    def duplicate(source, dy):
        before = set(model())
        pick(source)
        act("start", cmd="COPY")
        point((0, 0))
        point((0, dy))
        point(None)
        new, = set(model()) - before
        return new

    fresh(out/"signs-1.dwg")
    slope = originals[1]
    assert grips(slope)[99][:2] == [50, 130]
    twin = duplicate(slope, 0)
    assert model()[slope]["vertices"] == model()[twin]["vertices"]
    fresh(save("identical-slopes.dwg"))
    wait_graphics(send)
    copy = duplicate(twin, 180)
    assert grips(copy)[99][:2] == [50, 310]
    for h in (slope, twin):
        assert grips(h)[99][:2] == [50, 130]
    clear_before_undo()
    act("undo")
    assert copy not in model() and {slope, twin}.issubset(model())
    act("redo")
    assert grips(copy)[99][:2] == [50, 310]
    fresh(save("copied-slope.dwg"))
    assert grips(copy)[99][:2] == [50, 310]
    print("Identical slopes, COPY, Undo, Redo and DWG reopen OK", flush=True)
    fresh(out/"signs-1.dwg")
    advanced(originals)

if __name__=="__main__":
    run(check)
