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
        "POINT": "location",
        "SOLID": "vtx0 vtx1 vtx2 vtx3",
        "INSERT": "name insert rotation xscale yscale zscale",
        "MTEXT": ("style insert char_height width rect_width rect_height attachment_point "
                  "flow_direction line_spacing_factor line_spacing_style bg_fill box_fill_scale "
                  "bg_fill_color bg_fill_true_color"),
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
        # Сравниваем примитивы в порядке прорисовки, без имён блоков и дескрипторов.
        block = e.get_geometry_block()
        assert block and len(block.query("MTEXT")) == 1, e.dxf.handle
        assert block.name.startswith("*D") and block.block.dxf.flags & 1, block.name
        attrs["block_base"] = tuple(block.block.dxf.base_point)
        attrs["members"] = len(block)
        for i, member in enumerate(block):
            for key, value in signature(member).items():
                attrs[f"block[{i}].{key}"] = value
    if kind == "MTEXT":
        attrs["text"] = e.text
        angle = math.radians(e.get_rotation())
        attrs["direction"] = (math.cos(angle), math.sin(angle))
    if kind == "INSERT":
        # Вложенная засечка _Oblique должна ссылаться на ту же геометрию.
        tick = e.block()
        assert tick and len(tick) == 1 and tick[0].dxftype() == "LINE", e
        attrs["tick_base"] = tuple(tick.block.dxf.base_point)
        attrs["tick"] = tuple(signature(tick[0]).items())
    return attrs


def close(a, b):
    if isinstance(a, tuple):
        return isinstance(b, tuple) and len(a) == len(b) and all(map(close, a, b))
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return math.isclose(a, b, rel_tol=0, abs_tol=1e-6)
    return a == b


def compare(reference, candidate):
    target, actual = group(reference), group(candidate)
    for drawing in (target, actual):
        dims = [e for code in (33, 34) for e in drawing[code] if e.dxftype() == "DIMENSION"]
        assert len(dims) == len({e.dxf.geometry.casefold() for e in dims}) == 14
        counts = Counter(m.dxftype() for e in dims for m in e.get_geometry_block())
        assert counts == Counter(LINE=39, ARC=3, POINT=45, SOLID=20, INSERT=8, MTEXT=14), counts
    print("14 dimension blocks, 129 members", dict(counts))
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
            assert distance <= 1e-9, (key, p, q, distance)
            offsets.append(distance)
    print(f"A3 1:100 SVG labels {len(offsets)}, max offset {max(offsets):.4f} mm")


def mixed_spaces(output, opened, act, save):
    """Совпадение имени служебного блока, выделенный сторонний размер и активный лист."""
    name = "_SPDS_DIM_1"
    drawing = ezdxf.readfile(output / "Large-source.dxf")
    block = drawing.blocks.new(name)
    block.add_line((1, 2), (3, 4))
    model = drawing.modelspace()
    model.add_blockref(name, (80, 80))
    model.add_linear_dim(base=(0, 500), p1=(100, 100), p2=(2000, 100), dimstyle="Standard").render()
    path = output / "mixed-input.dxf"
    drawing.saveas(path)
    opened(path)
    act("layout_create", name="QA", viewport=False)
    act("layout_activate", name="QA")

    def command(cmd, *options):
        act("start", cmd=cmd)
        for option in (*options, "submit"):
            state = act("action", name="plugin_dialog", value=option)["state"]
        assert not state["plugin_dialog"]

    command("SPDS_GRID", "screen=false", "x=9000", "y=4000", "rotation=30")
    before = ezdxf.readfile(save(output / "mixed-before.dxf"))
    existing, = before.modelspace().query("DIMENSION")
    act("select", clear=True, handles=[existing.dxf.handle])
    command("SPDS_EXPORT_ACAD", "confirm=true")

    def verify(path):
        result = ezdxf.readfile(path)
        model = result.modelspace().query("DIMENSION")
        paper = result.layouts.get("QA").query("DIMENSION")
        assert result.layouts.active_layout().name == "QA"
        assert len(model) == 15 and len(paper) == 6
        assert {b.name for b in result.blocks if b.name.startswith("_SPDS_DIM_")} == {name}
        assert result.blocks.get(name)[0].dxf.start == (1, 2, 0)
        assert result.entitydb.get(existing.dxf.handle).dxf.defpoint == existing.dxf.defpoint
        for dim in [*model, *paper]:
            if dim.dxf.handle != existing.dxf.handle:
                assert dim.dxf.geometry.startswith("*D")
                assert len(dim.get_geometry_block()) in (9, 10)

    verify(save(output / "mixed-export.dxf"))
    act("undo")
    undo = ezdxf.readfile(save(output / "mixed-undo.dxf"))
    assert {b.name for b in undo.blocks} == {b.name for b in before.blocks}
    assert len(undo.modelspace()) == len(before.modelspace())
    act("redo")
    verify(save(output / "mixed-redo.dxf"))
    print("Model, paper, 30°, unrelated dimension and block, Undo/Redo OK")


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

    doc = None

    def opened(path):
        nonlocal doc
        send("open", path=str(path))
        wait_graphics(send)
        doc = send("state", protocol=1)["document_id"]

    def plot_geometry(folder):
        # Один редактор и одно окно печати для эталона и заново открытого DWG.
        path = folder / "Large.svg"
        wait_graphics(send)
        act("plot", path=str(path), layout="Model", paper="A3", orientation="Landscape",
            area="window", window=[-5500, -7900, 27000, 19700], center=True, scale="1:100")
        labels = defaultdict(list)
        svg = ET.parse(path)
        paths = Counter(e.attrib["d"] for e in svg.iter("{http://www.w3.org/2000/svg}path"))
        assert paths
        for e in svg.iter("{http://www.w3.org/2000/svg}text"):
            x, y = e.attrib["x"], e.attrib["y"]
            transform = e.get("transform", "")
            if transform:
                # Поворот должен происходить вокруг начала этой же надписи.
                assert transform.startswith("rotate(") and transform.endswith(f" {x} {y})"), transform
            labels[e.text, transform.removeprefix("rotate(").split(" ")[0], e.get("font-size")].append((float(x), float(y)))
        assert {"10000.00", "15000.00", "90°"} <= {key[0] for key in labels}
        return labels, paths

    def digest():
        return [hashlib.sha256((folder / (stem + ".dwg")).read_bytes()).digest()
                for folder in (source, ref) for stem in STEMS]

    assert json.loads(proc.stdout.readline())["ready"]
    initial = digest()
    send("new")
    seen = set()
    for stem in STEMS:
        opened(ref / (stem + ".dwg"))
        save(oracle / (stem + ".dxf"))
        if stem == "Large":
            expected, paths = plot_geometry(oracle)
        opened(source / (stem + ".dwg"))
        before = save(output / (stem + "-source.dxf"))
        original = owners(before)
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
        undo = ezdxf.readfile(restored)
        assert len(undo.modelspace()) == len(original)
        assert {b.name for b in undo.blocks} == {b.name for b in ezdxf.readfile(before).blocks}
        print(stem, "Undo OK", flush=True)
        opened(dwg)
        exported = ezdxf.readfile(save(output / (stem + ".dxf")))
        assert {b.name for b in exported.blocks if not b.name.startswith("*D")} == {
            b.name for b in undo.blocks if not b.name.startswith("*D")}
        if stem == "Large":
            actual, result = plot_geometry(output)
            assert result == paths, (paths - result, result - paths)
            print("A3 1:100 SVG paths", sum(paths.values()), "OK")
            compare_labels(expected, actual)
    assert seen == CODES and digest() == initial
    compare(oracle, output)
    mixed_spaces(output, opened, act, save)


if __name__ == "__main__":
    if sys.argv[1] == "--compare":
        compare(Path(sys.argv[2]), Path(sys.argv[3]))
    else:
        run(scenario)
