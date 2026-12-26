"""Виды, разрезы. Все пять команд, обмен, правка и восстановление."""
import os
from compatibility import run
from signs import check


def views(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    def inspect(hs):
        for h in hs:
            assert 100 in grips(h, (100,))
            assert edit(h)["sm"]["Text"]

    def add(cmd, fields, points, k=1):
        before = set(model())
        start(cmd)
        submit(*fields)
        for p in points:
            point(p, k)
        h, = set(model()) - before
        return h

    def drag(h, grip, x, y):
        grips(h, (grip,))
        act("grip_drag", plugin="local.spds", grip_id=grip, point=[x, y, 0])
        clear()

    fresh()
    for cmd in ("SECTION", "SLICE", "VIEW", "VIEW_TITLE", "SECTION_TITLE"):
        data = start(cmd)
        if cmd in ("SECTION", "SLICE"):
            assert not data["sm"]["Text"]
            assert field("submit")["values"]["spds_hint"]["Text"]
        field("cancel")
        assert not model()
    for cmd in ("SECTION", "SLICE", "VIEW"):
        start(cmd)
        submit("sm=1")
        point((10, 20))
        if cmd == "SECTION":
            point((50, 20))
            point(None)
        act("cancel")
        assert not model()

    start("STYLE")
    field("style_page=6")
    for i in range(3):
        field(f"view_kind={i}")
        field("button=view_copy")
        field(f"view_nm=Вариант {i}")
        field("view_th=5")
        if i != 2:
            field("view_al=14")
            field("view_as=3")
        if i == 0:
            field("view_m1=12")
            field("view_tn=1")
            field("view_ta=2")
        field("button=view_default")
    field("style_page=5")
    field("style_page=6")
    submit()
    act("undo")
    assert start("VIEW")["source_style"]["Choice"]["index"] == 0
    field("cancel")
    act("redo")
    styled = []
    for i, (cmd, pts) in enumerate([("SLICE", [(50, 90), (125, 90)]),
                                    ("VIEW", [(60, 35), (70, 35)]),
                                    ("SECTION_TITLE", [(140, 45)])]):
        h = add(cmd, ["sm=9", "sh=4"], pts)
        styled.append(h)
        data = edit(h)
        assert data["th1"]["Number"] == 5
        assert data["source_style"]["Choice"]["text"] == f"Вариант {i}"
    assert grips(styled[1])[101][0] == 74
    fresh(save("views-styles.dwg"))
    inspect(styled)
    plot("views-styles", minimum=7)
    print("Cancel, three catalog drafts, defaults, undo, redo, styles OK", flush=True)

    if os.getenv("SPDS_VIEWS"):
        fresh(os.environ["SPDS_VIEWS"])
        hs = [f"{i:X}" for i in (235, 247, 275, 301, 327, 355)]
        inspect(hs)
        assert edit("EB")["dr"]["Choice"]["index"] == 1
        assert edit("113")["pr"]["Text"] == "p"
        assert edit("147")["v2"]["Bool"]
        assert len(model()["163"]["vertices"]) == 4
        labels = plot("views-reference", window=[0, 0, 380, 160])
        assert labels.count("12-а") == 2 and "pА-А" in labels
        for ext in ("dwg", "dxf"):
            fresh(save("views-reference." + ext))
            inspect(hs)
            assert plot("views-reference-" + ext, window=[0, 0, 380, 160]) == labels
        fresh(os.environ["SPDS_VIEWS"])
        for h, arg in zip(hs, ["sm=5", "sh=8", "pr=V", "sm=Б", "sh=3", "dr=1"]):
            edit(h, arg)
        fresh(save("views-edited.dwg"))
        inspect(hs)
        plot("views-edited", window=[0, 0, 380, 160])

    if os.getenv("SPDS_VIEWS_100"):
        fresh(os.environ["SPDS_VIEWS_100"])
        owners = list(model())
        assert len(owners) == 20
        inspect(owners)
        assert edit("140")["sm"]["Text"] == "8"
        assert edit("12F")["source_style"]["Choice"]["text"] == "Вариант 1"
        plot("views-reference-100", 100, window=[0, 0, 39000, 22000])

    for k in (50, 100, 1):
        fresh()
        act("run", cmd="SETVAR INSUNITS 4")
        act("run", cmd=f"CANNOSCALE 1:{k}")
        hs = [add(cmd, args, points, k) for cmd, args, points in [
            ("SECTION", ["sm=1", "sh=7"], [(35, 122), (80, 122), (80, 97), (140, 97), None, (80, 72)]),
            ("SLICE", ["sm=2", "sh=5", "ss=0"], [(40, 45), (140, 45)]),
            ("VIEW", ["sm=Б", "sh=1"], [(195, 115), (225, 115)]),
            ("VIEW_TITLE", ["sm=Б", "sh=1"], [(265, 115)]),
            ("SECTION_TITLE", ["sm=1", "sh=7"], [(265, 48)]),
            ("SECTION", ["sm=3"], [(195, 38), (215, 58), None, (185, 48)]),
        ]]
        assert edit(hs[5])["dr"]["Choice"]["index"] == 1
        assert model()[hs[2]]["vertices"][1][0] == 195*k+1
        assert model()[hs[3]]["vertices"][1][0] == 265*k+2
        assert grips(hs[2])[101][0] == 205*k
        assert abs(grips(hs[0])[98][0] - (23*k+0.9)) < 1e-6
        labels = plot(f"views-{k}", k)
        assert {"1-1", "Б", "(1)", "(7)", "(5)"}.issubset(labels)
        for ext in ("dwg", "dxf"):
            fresh(save(f"views-{k}." + ext))
            inspect(hs)
            assert plot(f"views-{k}-{ext}", k) == labels
        print(k, "creation, edit, DWG, DXF, SVG, PDF, PNG OK", flush=True)

    before = model()
    for cmd, dest in [("MOVE", (10, 20)), ("ROTATE", (0, 50))]:
        clear()
        act("select", handles=hs)
        act("start", cmd=cmd)
        point((0, 0))
        point(dest)
        clear()
        assert all(model()[h] != before[h] for h in hs)
        inspect(hs)
        act("undo")
        assert model() == before
    for h in hs:
        x, y, _ = grips(h, (100,))[100]
        drag(h, 100, x+3, y-2)
        assert model()[h] != before[h]
        act("undo")
        assert model() == before
        act("redo")
        assert model()[h] != before[h]
        act("undo")
    drag(hs[0], 98, 18, 83)
    assert abs(edit(hs[0])["x1"]["Number"] + 5) < 1e-5
    act("undo")
    drag(hs[1], 1000, 90, 50)
    assert len(model()[hs[1]]["vertices"]) == 3
    drag(hs[1], 101, 40, 45)
    assert model() == before
    drag(hs[2], 101, 195, 85)
    assert model()[hs[2]]["vertices"][1] == [195, 114]
    act("undo")
    for h in hs:
        original = edit(h)
        grips(h, (100,))
        act("start", cmd="COPY")
        point((0, 0))
        point((10, 180))
        point(None)
        copy, = set(model()) - set(before)
        edit(copy, "sm=21")
        assert edit(copy)["sm"]["Text"] == "21" and edit(h) == original
        grips(copy, (100,))
        act("start", cmd="ERASE")
        assert model() == before
        act("undo")
        assert copy in model()
        act("redo")
        assert model() == before
    clear()
    act("select", handles=hs)
    act("start", cmd="ERASE")
    assert not model()
    act("run", cmd="OOPS")
    assert sorted(plot("views-oops")) == sorted(labels)
    fresh(save("views-oops.dwg"))
    inspect(hs)
    print("MOVE, ROTATE, grips, independent COPY, ERASE, Undo, Redo, OOPS and reopen OK")


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, views))
