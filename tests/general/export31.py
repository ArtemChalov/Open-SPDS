"""Экспорт двух контрольных DWG с 31 владельцем. Эталон создаёт СПДС.NET в AutoCAD.
См. tests/general.md. Проверяем DWG через общее чтение Open CAD Studio и DXF.
"""
from collections import Counter, defaultdict
from pathlib import Path
import hashlib
import json
import math
import os
import sys
import uuid
import xml.etree.ElementTree as ET

import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from compatibility import run, wait_graphics

STEMS = ("Large", "Small")
CODES = set(range(1, 19)) | set(range(23, 36))


def owners(path):
    result = {}
    for e in ezdxf.readfile(path).modelspace():
        if not e.has_extension_dict or "spds.net.app" not in e.get_extension_dict():
            continue
        records = e.get_extension_dict()
        code = records["spds.net.app"].tags[0].value
        assert e.dxf.layer == f"QA{code:02d}" and code not in result
        entries = [(k, tuple(v.tags)) for k, v in records.items() if v.dxftype() == "XRECORD"]
        geom = ((tuple(e.dxf.center), e.dxf.radius) if e.dxftype() == "CIRCLE"
                else (e.closed, e.dxf.const_width, tuple(map(tuple, e.get_points()))))
        result[code] = (e.dxf.handle, e.dxftype(), tuple(sorted(entries)),
                        tuple(e.get_xdata("SPDS.NET")), geom)
    return result


def group(folder):
    result = defaultdict(list)
    for stem in STEMS:
        path = folder / (stem + ".dxf")
        assert not owners(path), path
        for e in ezdxf.readfile(path).modelspace():
            assert not e.has_xdata("SPDS.NET"), (path, e)
            layer = e.dxf.layer
            if layer.startswith("QA"):
                code = int(layer[2:])
            elif layer == "0" and stem == "Large" and e.dxftype() == "DIMENSION":
                # В этих двух образцах стили размеров полярного и прямоугольного массивов различны.
                code = 34 if e.dxf.dimstyle == "SPDS_mm" or e.dimtype == 5 else 33
            else:
                assert (layer, stem, e.dxftype()) == ("0", "Small", "LWPOLYLINE")
                code = 29
            result[code].append(e)
    assert set(result) == CODES, (folder, set(result) ^ CODES)
    return result


def signature(e):
    """Проверяем численные данные отдельно, без округления на границе разрядов."""
    kind, d = e.dxftype(), e.dxf
    keys = {
        "LINE": "start end",
        "TEXT": "text style insert height rotation oblique halign valign width text_generation_flag",
        "ARC": "center radius start_angle end_angle",
        "CIRCLE": "center radius",
        "LWPOLYLINE": "flags const_width elevation",
        "DIMENSION": ("dimtype dimstyle text attachment_point actual_measurement "
                      "defpoint defpoint2 defpoint3 text_midpoint text_rotation"),
        "HATCH": ("pattern_name solid_fill associative hatch_style pattern_type "
                  "pattern_angle pattern_scale pattern_double elevation"),
    }
    attrs = dict(kind=kind)

    def attr(key):
        value = d.get_default(key)
        if key in ("start_angle", "end_angle", "rotation"):
            angle = math.radians(value)
            return (math.cos(angle), math.sin(angle))
        return tuple(value) if hasattr(value, "x") else value

    for key in ("layer color true_color linetype lineweight ltscale invisible transparency "
                + keys[kind]).split():
        attrs[key] = attr(key)
    if d.is_supported("extrusion"):
        attrs["extrusion"] = attr("extrusion")
    if kind == "LWPOLYLINE":
        attrs["vertices"] = tuple(map(tuple, e.get_points("xyseb")))
    if kind == "HATCH":
        attrs["loops"] = tuple((p.path_type_flags, p.is_closed, tuple(p.vertices)) for p in e.paths)
        if e.pattern:
            attrs["pattern"] = tuple((p.angle, tuple(p.base_point), tuple(p.offset),
                                      tuple(p.dash_length_items)) for p in e.pattern.lines)
    if kind == "DIMENSION":
        if e.dimtype == 5:
            attrs["defpoint4"] = attr("defpoint4")
        attrs["overrides"] = tuple((t.code, t.value) for t in e.get_xdata("ACAD"))
        # Open CAD Studio #6070. У TEXT и MTEXT с одной точкой привязки различается центрирование.
        label, = e.get_geometry_block().query("TEXT MTEXT")
        assert label.dxftype() == "MTEXT", (e.dxf.handle, label.dxftype())
        text = label.dxf.text.removeprefix(r"\A1;").replace(r"\U+00B0", "°")
        angle = math.radians(label.get_rotation())
        attrs["label"] = (text, label.dxf.char_height, label.dxf.style,
                          label.dxf.attachment_point, tuple(label.dxf.insert),
                          math.cos(angle), math.sin(angle))
    return attrs


def close(a, b):
    if isinstance(a, tuple):
        return isinstance(b, tuple) and len(a) == len(b) and all(map(close, a, b))
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return math.isclose(a, b, rel_tol=0, abs_tol=1e-6)
    return a == b


def compare(reference, candidate):
    target, actual = group(reference), group(candidate)
    failures = []
    for code in sorted(CODES):
        left = [signature(e) for e in actual[code]]
        counts = Counter(e.dxftype() for e in target[code])
        for entity in target[code]:
            ref = signature(entity)
            diffs = [(i, [k for k in ref if not close(ref[k], row.get(k))])
                     for i, row in enumerate(left) if row["kind"] == ref["kind"]]
            if not diffs:
                failures.append((code, ref["kind"], "missing"))
                continue
            index, bad = min(diffs, key=lambda x: len(x[1]))
            found = left.pop(index)
            for k in bad:
                failures.append((code, ref["kind"], k, str(ref[k])[:90], str(found[k])[:90]))
        if left:
            failures.append((code, "extra", len(left)))
        print(f"QA{code:02d}", len(actual[code]), dict(counts))
    for failure in failures[:20]:
        print("DIFF", failure)
    assert not failures, len(failures)
    print("31/31", sum(map(len, actual.values())), "entities OK")


def compare_labels(expected, actual):
    """Сравниваем подписи в мм, независимо от порядка примитивов в SVG."""
    assert expected.keys() == actual.keys(), expected.keys() ^ actual.keys()
    offsets = []
    for key, points in expected.items():
        remaining = actual[key].copy()
        assert len(points) == len(remaining), key
        for p in points:
            q = min(remaining, key=lambda pt: math.dist(p, pt))
            remaining.remove(q)
            distance = math.dist(p, q)
            # У этих размеров в эталонном MTEXT есть код выравнивания \A1;
            # В 2026.53 разница в начале надписи достигает 0,006 мм на А3.
            limit = 0.006 if key[0] in {"5000.00", "10000.00", "15000.00", "90°"} else 0
            assert distance <= limit + 1e-9, (key, p, q, distance)
            offsets.append(distance)
    print(f"A3 1:100 SVG labels {len(offsets)}, max offset {max(offsets):.4f} mm")


def scenario(proc, tmp):
    source, ref = map(lambda arg: Path(arg).resolve(), sys.argv[2:4])
    output = Path(os.environ["SPDS_QA_OUTPUT"]).resolve()
    output.mkdir(parents=True, exist_ok=False)
    oracle = output / "oracle"
    oracle.mkdir()

    def send(op, **kw):
        proc.stdin.write(json.dumps(dict(op=op, **kw)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:300])
        return result

    def act(op, **kw):
        return send(op, protocol=1, request_id=uuid.uuid4().hex, document_id=doc, **kw)

    def save(path):
        wait_graphics(send)
        assert not send("save", path=str(path))["dropped_on_save"]
        return path

    def opened(path):
        send("open", path=str(path))
        wait_graphics(send)
        return send("state", protocol=1)["document_id"]

    def plot_labels(folder):
        # Один редактор и одно окно печати для эталона и заново открытого DWG.
        path = folder / "Large.svg"
        wait_graphics(send)
        act("plot", path=str(path), layout="Model", paper="A3", orientation="Landscape",
            area="window", window=[-5500, -7900, 27000, 19700], center=True, scale="1:100")
        labels = defaultdict(list)
        for e in ET.parse(path).iter("{http://www.w3.org/2000/svg}text"):
            x, y = e.attrib["x"], e.attrib["y"]
            transform = e.get("transform", "")
            if transform:
                # Поворот должен происходить вокруг начала этой же надписи.
                assert transform.startswith("rotate(") and transform.endswith(f" {x} {y})"), transform
            labels[e.text, transform.removeprefix("rotate(").split(" ")[0], e.get("font-size")].append((float(x), float(y)))
        assert {"10000.00", "15000.00", "90°"} <= {key[0] for key in labels}
        return labels

    def digest():
        return [hashlib.sha256((folder / (stem + ".dwg")).read_bytes()).digest()
                for folder in (source, ref) for stem in STEMS]

    assert json.loads(proc.stdout.readline())["ready"]
    initial = digest()
    send("new")
    seen = set()
    for stem in STEMS:
        doc = opened(ref / (stem + ".dwg"))
        save(oracle / (stem + ".dxf"))
        if stem == "Large":
            expected = plot_labels(oracle)
        doc = opened(source / (stem + ".dwg"))
        original = owners(save(output / (stem + "-source.dxf")))
        assert len(original) == (6 if stem == "Large" else 25)
        seen.update(original)
        act("start", cmd="SPDS_EXPORT_ACAD")
        for spec in ("confirm=true", "submit"):
            state = act("action", name="plugin_dialog", value=spec)["state"]
        assert not state["plugin_dialog"]
        dwg = save(output / (stem + ".dwg"))
        act("undo")
        restored = save(output / (stem + "-undo.dxf"))
        assert original == owners(restored)
        assert len(ezdxf.readfile(restored).modelspace()) == len(original)
        print(stem, "Undo OK", flush=True)
        doc = opened(dwg)
        save(output / (stem + ".dxf"))
        if stem == "Large":
            actual = plot_labels(output)
            compare_labels(expected, actual)
    assert seen == CODES and digest() == initial
    compare(oracle, output)


if __name__ == "__main__":
    if sys.argv[1] == "--compare":
        compare(Path(sys.argv[2]), Path(sys.argv[3]))
    else:
        run(scenario)
