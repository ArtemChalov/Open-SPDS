"""COPY после правки ручкой. Уклон, его двойник и все шесть видов обрывов."""
import math
import sys
from pathlib import Path

import ezdxf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run


def records(path):
    doc = ezdxf.readfile(path)
    result = {}
    for owner in doc.modelspace():
        if owner.dxftype() == "LINE":
            continue
        assert owner.dxftype() == "LWPOLYLINE" and len(owner) == 2
        assert owner.get_xdata("SPDS.NET") == [(1000, "SPDS.NET")]
        data = owner.get_extension_dict()
        code = data["spds.net.app"].tags[0]
        assert code in ((90, 13), (90, 27))
        key = "spds.net.dipkey" if code.value == 13 else "spds.net.break"
        text, = data[key].tags
        assert text.code == 1
        result[owner.dxf.handle] = (text.value, tuple(tuple(p[:2]) for p in owner.get_points()))
    return result


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def draw(cmd, *points):
        old = set(model())
        act("start", cmd="SPDS_" + cmd)
        for p in points:
            point(p)
        h, = set(model()) - old
        return h

    def begin_copy(owners):
        clear()
        act("select", handles=owners)
        act("start", cmd="COPY")
        point((0, 0))

    def drag_and_restore(h):
        before = model()
        x, y, z = grips(h)[100]
        act("grip_drag", plugin="local.spds", grip_id=100, point=[x-2, y+2, z])
        moved = model()
        assert moved[h] != before[h]
        for op, state in [("undo", before), ("redo", moved), ("undo", before)]:
            act(op)
            assert model() == state, (h, op)

    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    act("run", cmd="LINE 20,100 95,125")
    slope = draw("SLOPE", (50, 110), (50, 130))
    assert grips(slope)[99][:2] == [50, 130]
    old = set(model())
    begin_copy([slope])
    point((0, 0))
    point(None)
    twin, = set(model()) - old
    assert grips(twin)[99][:2] == [50, 130]
    owners = [slope]
    for i, cmd in enumerate(("BREAK", "GAP", "WAVE", "WAVE_GAP", "CYLINDER")):
        x = 35 + 65*i
        h = draw(cmd, (x, 50), (x+45, 59), (x+7, 33))
        edit(h, "ha=65", "hh=17", "hl=38")
        owners.append(h)
    owners.append(draw("BREAK_AREA", (140, 135), (216, 89)))
    fresh(save("QA-Copy-source.dwg", settle=True))
    original = records(save("QA-Copy-source.dxf"))
    assert original[slope] == original[twin]
    before = model()
    reference = {h: grips(h) for h in owners}

    # Первые показанные ручки копии уже должны быть верны.
    for h in owners:
        drag_and_restore(h)
        grips(h)
        act("start", cmd="COPY")
        point((0, 0))
        point((31, 180))
        point(None)
        new, = set(model()) - set(before)
        actual = grips(new)
        assert actual.keys() == reference[h].keys()
        for gid, (x, y, z) in reference[h].items():
            assert math.dist(actual[gid], (x+31, y+180, z)) < 1e-7, (h, new, gid, actual)
        clear()
        act("undo")
        assert model() == before
    print("7 immediate selections after drag, undo, redo, undo and COPY OK", flush=True)

    def verify_copies():
        assert set(model()) == set(before) | set(copies)
        for h, (src, dx, dy) in copies.items():
            actual = grips(h)
            assert actual.keys() == reference[src].keys()
            for gid, (x, y, z) in reference[src].items():
                assert math.dist(actual[gid], (x+dx, y+dy, z)) < 1e-7, (src, h, gid, actual)
        assert grips(slope) == grips(twin) == reference[slope]

    for label, undo_last in [("multiple", False), ("undo", True)]:
        fresh(save("QA-Copy-base-" + label + ".dwg", settle=True))
        before = model()
        drag_and_restore(slope)
        begin_copy(owners)
        offsets = [(31, 180), (-20, 365), (10, 555)]
        for p in offsets:
            point(p)
        if undo_last:
            act("input", kind="token", text="U")
            offsets.pop()
        point(None)
        # Сохранение сразу по подтверждению версии API 104, до выбора копий.
        dwg = save("QA-Copy-" + label + ".dwg", settle=True)
        after = model()
        copies = {}
        for h in set(after) - set(before):
            a, b = after[h]["vertices"]
            src, dx, dy = next((src, dx, dy) for src in owners for dx, dy in offsets
                               if all(math.dist((x+dx, y+dy), q) < 1e-7
                                      for (x, y), q in zip(original[src][1], (a, b))))
            copies[h] = (src, dx, dy)
        assert set(copies.values()) == {(h, *p) for h in owners for p in offsets}
        assert len(copies) == len(owners)*len(offsets)
        verify_copies()
        clear()
        act("undo")
        assert model() == before
        act("redo")
        verify_copies()
        fresh(dwg)
        verify_copies()
        saved = records(save("QA-Copy-" + label + ".dxf"))
        assert set(saved) == set(original) | set(copies)
        assert all(saved[h] == original[h] for h in original)
        for h, (src, dx, dy) in copies.items():
            expected = original[src][0]
            if src == slope:
                expected = expected.replace("|tpx50|tpy130|", f"|tpx{50+dx}|tpy{130+dy}|")
            assert saved[h][0] == expected, (h, expected, saved[h])
        print(label, len(copies), "copies, one undo, redo, DWG and records OK", flush=True)
        fresh(dwg.parent/"QA-Copy-source.dwg")


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, scenario))
