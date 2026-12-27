"""Правка всех ручек через API редактора и проверка после повторного открытия."""
import math
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run


def scenario(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    cases = {}

    def drag(h, gid, p):
        grips(h)
        act("grip_drag", plugin="local.spds", grip_id=gid, point=[*p, 0])
        clear()

    def compare(h, expected):
        for _ in range(25):
            current = grips(h)
            if set(current) == set(expected) and all(
                    math.dist(current[i][:2], p) < 1e-7 for i, p in expected.items()):
                return
            clear()
            time.sleep(.025)
        raise AssertionError((h, current, expected))

    for row, name in enumerate(["BREAK", "GAP", "WAVE", "WAVE_GAP", "CYLINDER", "BREAK_AREA"]):
        area = name == "BREAK_AREA"
        for col in range(8 if area else 6):
            def xy(x, y):
                return (20 + 70*col + x, 320 - row*60 + y)

            before = set(model())
            act("start", cmd="SPDS_"+name)
            point(xy(0, 0))
            point(xy(30, 18 if area else 0))
            if not area:
                point(xy(10, -12 if name == "CYLINDER" else 12))
            h, = set(model()) - before
            if area:
                a, b, x, y = 0, 0, 30, 18
                mx, my = 10, 10
                if col == 0:
                    a, b = -3, -4
                elif col == 1:
                    x, y = 33, 22
                elif col == 2:
                    x, b = 33, -4
                elif col == 3:
                    a, y = -3, 22
                elif col < 6:
                    mx = 14
                else:
                    my = 13
                local = [(a, b), (x, y), (x, b), (a, y), (a-mx, (b+y)/2),
                         (x+mx, (b+y)/2), ((a+x)/2, b-my), ((a+x)/2, y+my)]
                target = local[col]
            else:
                target = [(-6, -15), (36, 15), (-4, 22), (38, 17), (18, 5), (24, -12)][col]
                a, b, x, y = 0, 0, 30, 0
                offset, width, length = 0, 12, 30
                if col == 0:
                    a, b = target
                elif col == 1:
                    x, y = target
                elif col == 2:
                    offset, length = -4, 34
                elif col == 3:
                    length = 38
                elif col == 4:
                    a, b, x, y = 3, 5, 33, 5
                else:
                    width = 15
                ux, uy = (12/13, 5/13) if col < 2 else (1, 0)
                c, d = a+ux*offset-uy*width, b+uy*offset+ux*width
                local = [(a, b), (x, y), (c, d), (c+ux*length, d+uy*length),
                         ((a+x)/2, (b+y)/2), (c+ux*length/2, d+uy*length/2)]
            drag(h, 100+col, xy(*target))
            cases[h] = {i: xy(*p) for i, p in enumerate(local, 100)}
            compare(h, cases[h])
        print(name, "OK", flush=True)
    clear()
    act("undo")
    compare(h, {**cases[h], 106: xy(15, -10), 107: xy(15, 28)})
    clear()
    act("redo")
    compare(h, cases[h])
    fresh(save("QA-Grips.dwg"))
    assert set(model()) == set(cases)
    for h, expected in cases.items():
        compare(h, expected)
    save("QA-Grips.dxf")
    plot("grips", 2, 0, [-5, -5, 570, 360], lineweights=True)
    print("38 grip drags, undo/redo and DWG reopen OK", flush=True)


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, scenario))
