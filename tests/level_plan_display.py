"""API 100 replacement graphics on a six-mark plan DWG, plotted at two scales."""
from pathlib import Path
import json
import math
import os
import shutil
import time
import uuid
import xml.etree.ElementTree as ET

from compatibility import run


def check_plot(svg):
    tree = ET.parse(svg)
    labels = sorted("".join(el.itertext()) for el in tree.iter("{http://www.w3.org/2000/svg}text"))
    assert labels == sorted(["0,000", "0,000", "+3,000", "-2,800", "+3,600", "+3,000"]), labels
    lengths = []
    for path in tree.iter("{http://www.w3.org/2000/svg}path"):
        move, x, y, line, u, v = path.attrib["d"].split()
        assert (move, line) == ("M", "L")
        lengths.append(math.hypot(float(u) - float(x), float(v) - float(y)))
    print(svg.stem, labels, [round(v, 3) for v in sorted(lengths)], flush=True)
    # Paper millimetres. Two frames and two underlines, no carrier strokes.
    expected = [6.] * 4 + [12.825] * 4 + [15.275] * 2
    assert len(lengths) == len(expected), lengths
    assert all(abs(a - b) < .01 for a, b in zip(sorted(lengths), expected)), lengths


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

    def carriers():
        assert not send("query", type="INSERT")["entities"]
        rows = send("query", type="LWPOLYLINE")["entities"]
        assert len(rows) == 6
        result = {}
        for row in rows:
            a, b = row["vertices"]
            assert math.dist(b, [a[0] + 1, a[1]]) < 1e-6
            result[row["handle"]] = a
        return result

    def verify(scale, label):
        before = state()
        for h, (x, y) in carriers().items():
            # Hit the label away from the hidden 1 mm polyline.
            for _ in range(90):
                send("select", clear=True, crossing=True,
                     window=[x + 4*scale, y + scale, x + 5*scale, y + 2*scale])
                if state()["selection"] == [h]:
                    break
                time.sleep(.04)
            else:
                raise AssertionError((label, h, "label selection", state()["selection"]))
        send("select", clear=True)
        for ext in ("svg", "pdf"):
            target = out / (label + "." + ext)
            act("plot", path=str(target), paper="A4", orientation="Portrait", layout="Model",
                area="extents", center=True, scale=f"1:{scale}")
            if ext == "svg":
                check_plot(target)
            else:
                assert target.read_bytes().startswith(b"%PDF-")
        assert state()["revision"] == before["revision"]

    def move(h, x, y):
        act("select", clear=True, handles=[h])
        for _ in range(90):
            grips = send("grips", protocol=1)["plugin_grips"]
            if len(grips) == 1 and grips[0]["handle"] == h:
                break
            time.sleep(.04)
        assert len(grips) == 1 and grips[0]["handle"] == h and grips[0]["grip_id"] == 21, grips
        act("grip_drag", plugin="local.spds", grip_id=21, point=[x, y, 0])

    assert json.loads(proc.stdout.readline())["ready"]
    out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
    out.mkdir(exist_ok=True, parents=True)
    source = tmp / "plan-six.dwg"
    shutil.copyfile(os.environ["SPDS_PLAN_SIX"], source)
    assert send("open", path=str(source))["total"] == 6
    initial = state()
    doc = initial["document_id"]
    original = carriers()
    verify(1, "plan-1")
    assert state()["revision"] == initial["revision"]
    assert not next(d for d in state()["documents"] if d["id"] == doc)["dirty"]
    assert carriers() == original

    one = out / "plan-1.dwg"
    assert send("save", path=str(one))["dropped_on_save"] == 0
    send("new")
    assert send("open", path=str(one))["total"] == 6
    doc = state()["document_id"]
    loaded = carriers()
    assert all(math.dist(loaded[h], pt) < 1e-6 for h, pt in original.items())
    verify(1, "plan-1-reopened")

    # Space the insertion points for the same paper layout. Never scale the carriers.
    for h, (x, y) in original.items():
        move(h, (x - 2700) * 100, (y - 1570) * 100)
    act("select", clear=True)
    act("run", cmd="CANNOSCALE 1:100")
    assert abs(send("header")["annotation_scale_value"] - .01) < 1e-10
    act("run", cmd="REGEN")
    verify(100, "plan-100")
    moved = carriers()
    saved = out / "plan-100.dwg"
    assert send("save", path=str(saved))["dropped_on_save"] == 0
    send("new")
    assert send("open", path=str(saved))["total"] == 6
    doc = state()["document_id"]
    restored = carriers()
    assert all(math.dist(restored[h], pt) < 1e-6 for h, pt in moved.items())
    verify(100, "plan-100-reopened")
    assert source.read_bytes() == Path(os.environ["SPDS_PLAN_SIX"]).read_bytes()

    # A new text-only mark must hide its own carrier immediately. An ordinary
    # 1 mm polyline beside it must still print, even with identical geometry.
    send("new")
    doc = state()["document_id"]
    act("start", cmd="PLINE")
    for x in (20, 21):
        act("input", kind="point", point=[x, 0, 0])
    act("input", kind="enter")
    act("select", clear=True)
    act("start", cmd="SPDS_LEVEL_PLAN")
    for value in ("value=2,345", "border=2", "submit"):
        act("action", name="plugin_dialog", value=value)
    act("input", kind="point", point=[0, 0, 0])
    assert len(send("query", type="LWPOLYLINE")["entities"]) == 2
    svg = tmp / "new.svg"
    for _ in range(60):
        act("plot", path=str(svg), paper="A4", layout="Model", area="extents",
            center=True, scale="1:1")
        drawing = ET.parse(svg)
        if ["".join(el.itertext()) for el in drawing.iter("{http://www.w3.org/2000/svg}text")] == ["+2,345"]:
            break
        time.sleep(.04)
    else:
        raise AssertionError("Missing new text-only mark")
    paths = [el.attrib["d"] for el in drawing.iter("{http://www.w3.org/2000/svg}path")]
    print("New mark and ordinary polyline", paths, flush=True)
    assert len(paths) == 1, paths
    _, x, y, _, u, v = paths[0].split()
    assert y == v and abs(float(u) - float(x) - 1) < .001
    text = next(drawing.iter("{http://www.w3.org/2000/svg}text"))
    assert abs(float(x) - float(text.attrib["x"]) - 20) < .01


if __name__ == "__main__":
    run(check)
