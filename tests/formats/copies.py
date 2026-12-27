"""Ссылки после COPY, отмены и обмена с оригиналом."""
import os
from pathlib import Path
import sys
import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from compatibility import wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"]).resolve()


def frames(path, count):
    doc = ezdxf.readfile(path)
    space = doc.modelspace()
    assert len(space.query("LINE")) == 2
    result = {}
    seen = set()
    for frame in space.query("LWPOLYLINE"):
        raw = frame.get_extension_dict()["spds.net.format"].tags[0].value
        data = {part[:2]: part[2:] for part in raw.split("|")}
        x = round(frame[0][0], 6)
        assert x not in result
        w, h = (420, 297) if data["fv"] == "3" else (594, 420)
        assert list(frame.get_points("xy")) == [(x,0),(x,h),(x+w,h),(x+w,0),(x,0)]
        positions = {"b":(w-5,5), "l":(20,5), "t":(20,h-5), "r":(w-5,h-292)}
        for side, (dx,dy) in positions.items():
            ref = f'{int(data["h"+side]):X}'
            assert ref not in seen, (ref, raw)
            seen.add(ref)
            block = doc.entitydb[ref]
            assert block.dxf.name == f'ACAD_SPDS_TB_{int(data["s"+side]):02}'
            assert block.dxf.owner == frame.dxf.owner and block.dxf.insert.isclose((x+dx,dy,0))
            if side == "b":
                attr = block.get_attrib("ОБОЗНАЧЕНИЕ_ДОКУМЕНТА")
                text = attr.virtual_mtext_entity().text
                result[x] = (frame.dxf.handle, data["cb"], text, w)
    assert len(result)==count and len(space.query("INSERT"))==4*count
    return result


def scenario(fresh,act,start,field,submit,point,save,model,plot,edit,grips,verify,clear):
    def edit_frame(handle):
        clear()
        act("select",handles=[handle])
        return start("FORMAT_EDIT")

    def snapshot(name,n):
        return frames(save(name+".dxf",settle=True),n)

    fresh(os.environ["SPDS_FORMATS_BASE"])
    start("FRAME")
    submit("code=SRC", "top=1", "right=true")
    point((0,0))
    src=snapshot("QA-Original",1)[0]
    assert src[2]=="SRC" and src[3]==420,src
    ids=[h for h,o in model().items() if o["space"]=="*Model_Space" and o["type"] in ("Polyline","Block Reference")]
    assert len(ids)==5
    act("select",handles=ids)
    act("start",cmd="COPY")
    point((0,0))
    point((700,0))
    point((1400,0))
    point(None)
    wait_graphics(act)
    after=snapshot("QA-Copies",3)
    assert after[0]==src and after[700][2:]==after[1400][2:]==src[2:]
    act("run",cmd="UNDO 1")
    assert snapshot("QA-Undo",1)=={0:src}
    act("run",cmd="REDO")
    assert snapshot("QA-Redo",3)==after
    print("Две копии, четыре стороны, UNDO и REDO OK",flush=True)
    edit_frame(after[700][0])
    submit("size=2","copier=6","stamp1_0=COPY-1")
    again=snapshot("QA-Edit",3)
    assert again[0]==src and again[1400]==after[1400]
    assert again[700][1:]==("6","COPY-1",594),again
    normal=save("QA-Copied.dwg",settle=True)
    fresh(normal)
    assert snapshot("QA-Reopen",3)==again
    print("Независимая правка А3 → А2 после COPY, чтение DWG OK",flush=True)
    edit_frame(after[1400][0])
    submit("stamp1_0=COPY-2")
    before=normal.read_bytes()
    target=out/"QA-Copies-SPDS.dwg"
    wait_graphics(act)
    start("FORMAT_SAVE")
    field(f"file={normal}")
    assert "существует" in str(field("submit")["values"]["spds_hint"])
    submit(f"file={target}")
    assert normal.read_bytes()==before and target.exists()
    fresh(save("QA-Current.dwg",settle=True))
    result=snapshot("QA-Current",3)
    fresh(target)
    assert snapshot("QA-Exact",3)==result
    assert result[0]==src and result[700]==again[700] and result[1400][2]=="COPY-2"
    print("Копия текущих изменений, защита от перезаписи OK",flush=True)
    if path:=os.getenv("SPDS_COPIES_RETURNED"):
        fresh(path)
        got=snapshot("QA-CopiesBack",3)
        assert got[0]==result[0] and got[1400]==result[1400]
        assert got[700]==(*result[700][:3],420),got
        edit_frame(got[0][0])
        submit("stamp1_0=BACK")
        changed=snapshot("QA-BackEdit",3)
        assert changed[0][2]=="BACK" and changed[700]==got[700] and changed[1400]==got[1400]
        print("12 независимых вставок после AutoCAD, правка исходника OK",flush=True)

    # Воспроизводим старый DWG, где обе копии получили исходные ссылки.
    # Меняем только десятичные номера у рамок, все 12 вставок остаются.
    import re
    doc=ezdxf.readfile(out/"QA-Exact.dxf")
    def record(x):
        return doc.entitydb[result[x][0]].get_extension_dict()["spds.net.format"]
    links=dict(re.findall(r"(h[btlr])(\d+)",record(0).tags[0].value))
    assert len(links)==4
    for x in [700,1400]:
        item=record(x)
        raw=re.sub(r"(h[btlr])\d+",lambda m:m[1]+links[m[1]],item.tags[0].value)
        item.reset([(1,raw)])
    legacy=out/"QA-Shared.dxf"
    doc.saveas(legacy)
    fresh(legacy)
    wait_graphics(act)
    fixed=out/"QA-Relinked.dwg"
    start("FORMAT_SAVE")
    submit(f"file={fixed}")
    assert fixed.exists()
    edit_frame(result[700][0])
    field("cancel")
    raw=ezdxf.readfile(save("QA-Cancel.dxf",settle=True))
    assert raw.entitydb[result[700][0]].get_extension_dict()["spds.net.format"].tags[0].value==record(700).tags[0].value
    edit_frame(result[700][0])
    submit("stamp1_0=FIX")
    changed=snapshot("QA-RelinkedEdit",3)
    assert changed[700][2]=="FIX" and changed[0]==result[0] and changed[1400]==result[1400]
    fresh(fixed)
    assert snapshot("QA-Relinked",3)==result
    print("Старые общие ссылки, отмена диалога, исправление при правке и в копии OK",flush=True)


if __name__=="__main__":
    out.mkdir(parents=True,exist_ok=False)
    run(lambda p,t: check(p,t,scenario))
