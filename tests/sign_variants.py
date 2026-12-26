"""Обозначения на криволинейных опорах, границы помещений и изменённые стили."""
from math import degrees
import os
from compatibility import run
from signs import check


def variants(fresh,act,start,field,submit,point,save,model,plot,edit,grips,verify,clear):
    def build(cmd, *pts, fields=None):
        before=set(model())
        act("start",cmd="SPDS_"+cmd)
        for p in pts:
            point(p)
        if fields is not None:
            submit(*fields)
        h,=set(model())-before
        return h

    def change_grip(h, grip_id, x, y):
        assert grip_id in grips(h)
        act("grip_drag",plugin="local.spds",grip_id=grip_id,point=[x,y,0])
        clear()

    areas={"3,814 м²","1,816 м²","1,925 м²"}
    if os.environ.get("SPDS_SIGN_PATHS"):
        fresh(os.environ["SPDS_SIGN_PATHS"])
        assert areas.issubset(plot("signs-boundary-reference",minimum=6))
        verify([format(h,"X") for h in (250,257,265)])
    if os.environ.get("SPDS_SIGN_VARIANTS"):
        fresh(os.environ["SPDS_SIGN_VARIANTS"])
        verify([format(h,"X") for h in (164,254,266,270,274,278,282,290,311,315)])
        labels=plot("signs-variants-reference",minimum=10,window=[-85,-25,335,200])
        assert labels.count("-")==2 and "7 м²" in labels
        assert abs(edit("A4")["rt"]["Number"]-degrees(.770126608397603))<1e-7
        edit("A4","rt=60")
        assert edit("137")["at"]["Choice"]["index"]==3
        fresh(save("signs-variants-edit.dwg"))
        assert abs(edit("A4")["rt"]["Number"]-60)<1e-7

    fresh()
    for c in ("SETVAR INSUNITS 4","CANNOSCALE 1:1",
              "ARC 10,85 40,115 70,85","LINE 70,85 70,45 10,45 10,85",
              "CIRCLE 120,80 34","LINE 120,36 120,126",
              "RECTANG 170,15 250,70","LINE 215,15 215,70",
              "LINE 8,15 72,20","LINE 95,20 150,20",
              "LINE 290,10 290,65","CIRCLE 276,112 18"):
        act("run",cmd=c)
    hs=[]
    for p,q in [((35,60),(30,55)),((104,80),(96,78)),((240,25),(220,32))]:
        hs.append(build("ROOM_POINT",p,q,fields=[]))
    assert areas.issubset(plot("signs-boundary",minimum=6))
    hs.append(build("SLOPE",(100,20),(112,30)))
    hs.append(build("SLOPE",(290,50),(300,56)))
    hs.append(build("RANGE",(120,114),(130,145),(125,125)))
    hs.append(build("RANGE",(40,115),(43,130),(41,95)))
    assert edit(hs[-2])["fe"]["Number"]==31
    assert edit(hs[-2])["se"]["Number"]==11
    change_grip(hs[-2],102,124,129)
    assert edit(hs[-2])["se"]["Number"]==15
    before=model()
    act("start",cmd="SPDS_HOLE_CIRCLE")
    point((294,112))
    assert set(model())==set(before)
    hole,=[h for h,r in before.items() if r.get("center")==[276,112,0]]
    hs.append(hole)
    change_grip(hole,97,262,126)
    assert edit(hole)["q1"]["Bool"]
    change_grip(hole,98,276,88)
    assert abs(edit(hole)["rt"]["Number"]-45)<1e-6
    act("undo")
    assert edit(hole)["rt"]["Number"]==0
    act("redo")
    assert abs(edit(hole)["rt"]["Number"]-45)<1e-6
    start("STYLE")
    field("style_page=5")
    for kind,name,key in [(4,"Изменение 45","as=3"),(7,"Точка","ds=1")]:
        field(f"sign_kind={kind}")
        field("button=sign_copy")
        field(f"sign_nm={name}")
        field("sign_"+key)
        field("button=sign_default")
    submit()
    assert start("CHANGE")["at"]["Choice"]["index"]==3
    submit("nt=8")
    before=set(model())
    point((170,88))
    point((210,98))
    mark,=set(model())-before
    hs.append(mark)
    a,b=model()[mark]["vertices"]
    assert abs(b[0]-a[0]-b[1]+a[1])<1e-7
    hs.append(build("ROOM_POINT",(184,41),(181,32),fields=["on=5"]))
    edit(hs[0],"tv=7")
    for ext in ("dwg","dxf"):
        fresh(save("signs-variants."+ext))
        verify(hs)
        labels=plot("signs-variants-"+ext,minimum=12)
        assert labels.count("-")==2
        assert {"7 м²","1,816 м²","1,925 м²","2.475 м²","1.1","8"}.issubset(labels)
    print("Curves, partitions, units, angles, hole grips and style defaults OK")


if __name__=="__main__":
    run(lambda proc,tmp: check(proc,tmp,variants))
