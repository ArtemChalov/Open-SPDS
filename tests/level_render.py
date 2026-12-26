"""Display provider on API 104, using private copies only. See README for the environment variables."""
import json
import os
from pathlib import Path
import shutil
import time
import uuid
import xml.etree.ElementTree as ET

from compatibility import run, wait_graphics


SEVEN = {"2F4": "0,000", "2F8": "+3,509", "2FC": "+4,100", "300": "+9,764",
         "304": "+11,606", "30C": "+7,454", "310": "+8,108"}
TWELVE = {"2EF": "0,000", "2F3": "0,000", "2F7": "+2,529", "2FB": "+4,641",
          "2FF": "+6,525", "303": "+8,409", "308": "0,000", "30C": "+2,529",
          "310": "+4,504", "314": "+5,473", "323": "0,000", "327": "+1,239"}


def probes(row, count, scale):
    """Known sample geometry in paper mm. There is one non-standard rise."""
    h = row["handle"]
    x, y = row["vertices"][1]
    sign = -1 if row["vertices"][0][0] > x else 1
    up = h == "2F4" if count == 7 else h not in ("2F7", "2FB", "2FF", "303")
    rise = 6.792708638509114 if count == 12 and h == "30C" else 7
    side = 1 if up else -1
    for part, dx, dy, tol in (
        ("shelf", 4.7 * sign, rise * side, 0.14),
        ("wing", -1.6 * sign, 1.6 * side, 0.12),
        ("overrun", 1.2 * sign, 0, 0.09),
        ("text", 6.9 * sign, rise * side + 2.8, 0.75),
    ):
        yield part, x + dx * scale, y + dy * scale, tol * scale


def check(proc, tmp, name, file, expected, coincident):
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

    def rows():
        return send("query", type="LWPOLYLINE")["entities"]

    def window(x, y, d):
        # Avoid a 45-degree arrow passing through opposite corners.
        send("select", clear=True, crossing=True, window=[x-d, y-.8*d, x+d, y+.8*d])
        return state()["selection"]

    def wait_shelf(row, scale):
        _, x, y, d = next(probes(row, len(expected), scale))
        for _ in range(120):
            sel = window(x, y, d)
            if sel == [row["handle"]]:
                return
            time.sleep(.04)
        raise AssertionError((name, row["handle"], scale, "shelf", sel))

    def verify(scale):
        wait_graphics(send)
        wait_shelf(objects[0], scale)
        for row in objects:
            for part, x, y, d in probes(row, len(expected), scale):
                selected = window(x, y, d)
                assert selected == [row["handle"]], (name, scale, row["handle"], part, selected)
        send("select", clear=True)
        assert not send("query", type="INSERT")["entities"]
        assert rows() == objects
        print(name, scale, len(expected) * 4, "selections OK", flush=True)

    def output(label, scale):
        out = Path(os.environ.get("SPDS_RENDER_DIR", tmp))
        out.mkdir(exist_ok=True, parents=True)
        bounds = [2430, 100, 7740, 13100] if len(expected) == 7 else [1050, -180, 9560, 9760]
        if "SPDS_RENDER_DIR" in os.environ:
            act("capture", path=str(out / (label + ".png")), layout="Model", view="region",
                bounds=bounds, aspect_fit=True, renderer="gpu", max_dimension=1080)
        svg = out / (label + ".svg")
        act("plot", path=str(svg), layout="Model", area="extents", fit=True, center=True)
        plot = ET.parse(svg)
        # Both drawings have a 12000-unit reference line. Normalize paper
        # coordinates against it, allowing for SVG rounding to 0.001 mm.
        verticals = []
        for path in plot.iter("{http://www.w3.org/2000/svg}path"):
            cmd = path.attrib["d"].split()
            if len(cmd) == 6 and cmd[0] == "M" and cmd[3] == "L" and cmd[1] == cmd[4]:
                length = abs(float(cmd[2]) - float(cmd[5]))
                if length:
                    verticals.append(length)
        verticals.sort()
        assert len(verticals) == len(expected) + 1
        factor = 12000 / verticals.pop()
        heights = sorted(6.792708638509114 if len(expected) == 12 and h == "30C" else 7
                         for h in expected)
        for actual, height in zip(verticals, heights):
            assert abs(actual * factor - height * scale) < .1, (label, actual * factor, height)
        texts = ["".join(el.itertext()).strip() for el in plot.iter()
                 if el.tag.split("}")[-1] == "text"]
        print(label, "plotted", sorted(texts), flush=True)
        assert sorted(texts) == sorted(expected.values()), (label, texts)

    assert json.loads(proc.stdout.readline())["ready"]
    path = tmp / (name + ".dwg")
    shutil.copyfile(file, path)
    assert send("open", path=str(path))["total"] == len(expected) + 1
    initial = state()
    doc = initial["document_id"]
    objects = rows()
    assert {r["handle"] for r in objects} == set(expected)
    assert sum(a == b for a, b in (r["vertices"] for r in objects)) == coincident
    verify(75)
    output(name, 75)
    assert state()["revision"] == initial["revision"]
    assert not next(d for d in state()["documents"] if d["id"] == doc)["dirty"]
    for ext in ("dwg", "dxf"):
        target = tmp / (name + "-saved." + ext)
        assert send("save", path=str(target))["dropped_on_save"] == 0
        assert send("open", path=str(target))["total"] == len(expected) + 1
        doc = state()["document_id"]
        orig = {r["handle"]: r["vertices"] for r in objects}
        objects = rows()
        assert len(objects) == len(expected)
        for r in objects:
            vs = orig[r["handle"]]
            assert len(vs) == len(r["vertices"]) == 2
            assert all(abs(a - b) < 1e-6 for v, w in zip(vs, r["vertices"])
                       for a, b in zip(v, w))
        verify(75)
        print(name, "roundtrip", ext, "OK", flush=True)
    # Exercise the original DWG, independently of the DXF writer.
    assert send("open", path=str(path))["total"] == len(expected) + 1
    doc = state()["document_id"]
    objects = rows()
    verify(75)
    act("run", cmd="CANNOSCALE 1:100")
    assert abs(send("header")["annotation_scale_value"] - .01) < 1e-10
    # The editor caches wires of polylines until a full regeneration.
    act("run", cmd="REGEN")
    verify(100)
    output(name + "-100", 100)
    act("run", cmd="CANNOSCALE 1:75")
    act("run", cmd="REGEN")
    verify(75)
    assert path.read_bytes() == Path(file).read_bytes()


if __name__ == "__main__":
    samples = [("seven", os.environ["SPDS_NET_SAMPLE"], SEVEN, 0),
               ("twelve", os.environ["SPDS_POINT_SAMPLE"], TWELVE, 2)]
    if os.environ.get("SPDS_CURRENT_SAMPLE"):
        samples.append(("current", os.environ["SPDS_CURRENT_SAMPLE"], TWELVE, 1))
    # --serve reuses a single tab, including its dirty state after CANNOSCALE.
    for sample in samples:
        run(lambda proc, tmp: check(proc, tmp, *sample))
    print("All drawings OK")
