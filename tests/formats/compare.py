"""Один и тот же лист А3 после сохранения в Open SPDS и СПДС.NET.

Входные файлы используются только для чтения. См. tests/formats.md.
"""
from io import BytesIO
import os
from pathlib import Path
import subprocess
import sys

from PIL import Image, ImageChops

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run
from compatibility import wait_graphics


BOUNDS = [204.06026784979917, 55.99999982998645, 624.0602678497992, 352.99999982998645]


def render(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    fresh(Path(os.environ["SPDS_FORMATS_BASE"]))
    start("FRAME")
    submit("code=8")
    point(BOUNDS[:2])
    start("TABLE")
    submit()
    point((418.4874899233664, 291.63636345739883))
    start("SCHEDULE")
    submit()
    point((231.4103878810772, 329.42718411868896))
    start("LIBRARY")
    submit("title=9")
    start("NOTE")
    submit("preset=1")
    point((469.88988894658314, 265.44619949262574))
    plot("QA-Before", 1, 16, BOUNDS)
    live = Path(os.environ["SPDS_QA_OUTPUT"]).resolve() / "QA-Live.dwg"
    wait_graphics(act)
    start("FORMAT_SAVE")
    submit(f"file={live}")
    assert live.is_file(), act("history")["entries"][-4:]
    opened = save("QA-Matched.dwg", settle=True)
    fresh(opened)
    source = opened.read_bytes()
    wait_graphics(act)
    act("run", cmd="SPDS_FORMAT_EXPORT")
    exported = opened.with_name("QA-Matched-SPDS.dwg")
    assert exported.is_file(), act("history")
    data = exported.read_bytes()
    try:
        act("run", cmd="SPDS_FORMAT_EXPORT")
    except AssertionError as e:
        assert "Не удалось создать новую копию" in str(e), e
    else:
        raise AssertionError("Повторная запись по тому же пути")
    assert opened.read_bytes() == source and exported.read_bytes() == data
    inputs = {"QA-Live": live, "QA-Matched": opened, "QA-Matched-SPDS": exported, "QA-Reference": Path(os.environ["SPDS_FORMATS_REFERENCE"])}
    if "SPDS_FORMATS_RETURNED" in os.environ:
        inputs["QA-Returned"] = Path(os.environ["SPDS_FORMATS_RETURNED"])
    for name, path in inputs.items():
        fresh(path)
        save(name + ".dxf", settle=True)
        labels = plot(name, 1, 16, BOUNDS)
        assert {"Копировал", "Формат А3", "Формат", "8", "9", "A3"} <= set(labels), labels


def image(path):
    if path.suffix == ".pdf":
        data = subprocess.check_output(["pdftoppm", "-gray", "-r", "254", "-singlefile", str(path)])
        return Image.open(BytesIO(data)).convert("L")
    return Image.open(path).convert("RGB")


def rounded(point):
    return tuple(round(x, 6) for x in point)


def records(path):
    import ezdxf

    doc = ezdxf.readfile(path)
    space = doc.modelspace()
    frame, = space.query("LWPOLYLINE")
    assert not frame.closed and len(frame) == 5
    info = frame.get_extension_dict()
    assert info["spds.net.app"].tags[0].value == 19
    raw = info["spds.net.format"].tags[0].value
    fields = {s[:2]: s[2:] for s in raw.split("|")}
    lines = sorted((rounded(e.dxf.start), rounded(e.dxf.end)) for e in space.query("LINE"))
    assert len(lines) == 2
    data = {"lines": lines, "frame": list(map(rounded, frame.get_points("xy")))}
    blanks = {}
    counts = []
    for side in "btlr":
        # Дескрипторы DWG различаются. Сравниваем то, на что они указывают.
        handle = int(fields.pop("h" + side))
        if handle == -1:
            assert fields["s" + side] == "-1"
            continue
        ref = doc.entitydb[f"{handle:X}"]
        assert ref.dxftype() == "INSERT"
        info = ref.get_extension_dict()
        assert info["spds.net.app"].tags[0].value == 20
        name = ref.dxf.name
        assert name == f"ACAD_SPDS_TB_{int(fields['s' + side]):02}"
        note = info["spds.net.basicnotes"].tags[0].value.split("|fln")[0]
        data[name] = note, rounded(ref.dxf.insert), ref.dxf.xscale, ref.dxf.rotation
        counts.append(len(ref.attribs))
        for a in ref.attribs:
            prop = a.dxf
            key = name, prop.tag
            txt = a.virtual_mtext_entity().text if a.has_embedded_mtext_entity else prop.text
            assert key not in data
            data[key] = (rounded(prop.align_point or prop.insert), prop.height, prop.rotation,
                         prop.halign, prop.valign, prop.flags, prop.text, txt, prop.style)
            if (txt or prop.align_point is None or a.has_embedded_mtext_entity
                    or (prop.halign, prop.valign) != (1, 2)):
                data[key] += (rounded(prop.insert),)
            else:
                blanks[key] = rounded(prop.insert)
    assert sorted(counts) == [5, 44]
    data["fields"] = fields
    note, = space.query("MTEXT")
    data["note"] = (note.text, rounded(note.dxf.insert), note.dxf.char_height,
                    note.dxf.width, note.dxf.attachment_point, note.dxf.style)
    tables = []
    for entity in space.query("ACAD_TABLE"):
        tags = entity.xtags.get_subclass("AcDbTable")
        tables.append(tuple((t.code, round(t.value, 6) if isinstance(t.value, float) else t.value)
                            for t in tags if t.code in [141, 142, 1]))
    assert len(tables) == 2
    data["tables"] = sorted(tables)
    return data, blanks


def compare_records(out, names):
    expected, starts = records(out / "QA-Reference.dxf")
    for name in names:
        found, actual = records(out / (name + ".dxf"))
        assert expected.keys() == found.keys() and starts.keys() == actual.keys()
        for key in expected:
            assert expected[key] == found[key], (name, key, expected[key], found[key])
        changed = [key for key, pt in starts.items() if actual[key] != pt]
        print(name, "Записи, ссылки и выравнивание совпадают. Различия начала пустых полей", changed)
        strict = (name in ("QA-Matched-SPDS", "QA-Live")
                  or (name == "QA-Returned" and os.getenv("SPDS_STRICT_RETURN") == "1")
                  or (name == "QA-Matched" and os.getenv("SPDS_STRICT_SAVE") == "1"))
        if strict:
            assert not changed, (name, changed)
        for key in changed:
            # OpenCADStudio #6047. Допустим только сброс начала к точке выравнивания.
            align, height = expected[key][:2]
            assert actual[key] == align, (name, key, actual[key], align)
            delta = sum((a - b)**2 for a, b in zip(align, starts[key]))**0.5
            assert abs(delta - height/2) < 1e-6, (name, key, delta)


def compare(out):
    names = ["QA-Live","QA-Matched", "QA-Matched-SPDS"]
    if "SPDS_FORMATS_RETURNED" in os.environ:
        names.append("QA-Returned")
    compare_records(out, names)
    for ext in [".png", ".pdf"]:
        reference = image(out / ("QA-Reference" + ext))
        for name in names:
            candidate = image(out / (name + ext))
            assert candidate.size == reference.size, (name, ext, reference.size, candidate.size)
            diff = ImageChops.difference(candidate, reference)
            region = diff.getbbox()
            if region:
                diff.save(out / (name + ext + ".diff.png"))
            assert not region, (name, ext, region)
            print(name, ext, candidate.size, "совпадает")


if __name__ == "__main__":
    out = Path(os.environ["SPDS_QA_OUTPUT"]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    if any(out.glob("QA-*")):
        raise SystemExit("Для сравнения укажите новый каталог SPDS_QA_OUTPUT.")
    run(lambda p, t: check(p, t, render))
    compare(out)
