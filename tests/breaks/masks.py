"""Пересечение маски с TEXT, MTEXT, INSERT и HATCH. Для исходного DXF нужен ezdxf."""
from functools import partial
from pathlib import Path
import os
import sys
import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run


def seed(path):
    doc = ezdxf.new("R2018", units=4)
    doc.styles.new("QA_Arial", dxfattribs={"font": "arial.ttf"})
    block = doc.blocks.new("QA_DETAIL")
    block.add_circle((0, 0), 9)
    block.add_line((-11, -7), (11, 7))
    block.add_line((-11, 7), (11, -7))
    m = doc.modelspace()
    m.add_lwpolyline([(0, 0), (260, 0), (260, 160), (0, 160)], close=True)
    for i in range(10):
        x = i * 26 + 2
        m.add_text("CAD", height=5, dxfattribs={"style": "QA_Arial", "insert": (x, 141)})
        m.add_mtext(r"ABCD\P1234", dxfattribs={"style": "QA_Arial", "char_height": 5,
                                             "insert": (x, 126), "width": 24})
        m.add_blockref("QA_DETAIL", (x+11, 89), dxfattribs={"rotation": i*15})
    for y in (16, 48):
        h = m.add_hatch(color=7)
        if y == 48:
            h.set_pattern_fill("ANSI31", color=7, scale=1.2)
        h.paths.add_polyline_path([(2, y), (258, y), (258, y+22), (2, y+22)], is_closed=True)
    doc.saveas(path)


def scenario(out, fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    source = out/"QA-Scene.dxf"
    seed(source)
    fresh(source)
    act("run", cmd="CANNOSCALE 1:1")
    original = model()
    assert len(original) == 36, [(h, v["type"]) for h,v in original.items()]
    window = [-5, -5, 265, 165]
    plot("plain", 1, 0, window, lineweights=False)
    for command, x, y in (("GAP", 21, 64), ("WAVE_GAP", 109, 145), ("CYLINDER", 234, 264)):
        act("start", cmd="SPDS_"+command)
        for p in [(x, 150), (x, 10), (y, 85)]:
            point(p)
    owners = list(set(model())-set(original))
    assert len(owners)==3
    act("run", cmd="LINE 4,75 256,75")
    dwg = save("QA-Masks.dwg")
    fresh(dwg)
    verify(owners)
    assert len(model())==40
    before=save("QA-Masks.dxf")
    def gpu(name):
        if os.environ.get("SPDS_QA_GPU") == "1":
            act("capture", layout="Model", renderer="gpu", bounds=window, view="region",
                aspect_fit=True, max_dimension=1600, include_spatial=False, path=str(out/(name+"-gpu.png")))

    labels = plot("masks", 1, 0, window, lineweights=True)
    # Подложка остаётся в документе, маски передаются только в графике.
    assert not list(ezdxf.readfile(before).modelspace().query("WIPEOUT"))
    gpu("masks")
    plot("masks-thin", 1, 0, window, lineweights=False)
    act("select", handles=owners)
    act("start", cmd="ERASE")
    assert len(model())==37
    assert plot("unmasked", 1, 0, window, lineweights=False).count("CAD") == 10
    gpu("unmasked")
    after=save("QA-Unmasked.dxf")

    def snapshot(file):
        doc=ezdxf.readfile(file)
        import ezdxf.lldxf.tagwriter as tw
        return {e.dxf.handle: list(tw.TagCollector.dxftags(e))
                for group in [doc.modelspace(),doc.blocks["QA_DETAIL"]] for e in group
                if e.dxftype() in {"INSERT","HATCH","TEXT","MTEXT","LINE","CIRCLE"}}
    a,b=snapshot(before),snapshot(after)
    assert len(a)==36 and a==b, (len(a),len(b))
    act("undo")
    assert plot("mask-undo", 1, 0, window, lineweights=False) == labels
    gpu("mask-undo")
    h = next(h for h in owners if edit(h)["ft"]["Choice"]["index"] == 0)
    grips(h)
    act("grip_drag", plugin="local.spds", grip_id=104, point=[-65, 80, 0])
    clear()
    plot("mask-moved", 1, 0, window, lineweights=False)
    gpu("mask-moved")
    act("undo")
    plot("mask-returned", 1, 0, window, lineweights=False)
    gpu("mask-returned")
    print("Scene with TEXT, MTEXT, rotated INSERT, patterned and solid HATCH preserved",flush=True)


if __name__ == "__main__":
    def test(proc,tmp):
        out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
        check(proc, tmp, partial(scenario, out))
    run(test)
