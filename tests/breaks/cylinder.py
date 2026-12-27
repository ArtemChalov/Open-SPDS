"""Восемь направлений, обе стороны и три режима показа кромок."""
import math
import os
from functools import partial
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from signs import check, run


def scenario(out, fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    for x in range(0, 257, 4):
        act("run", cmd=f"LINE {x},0 {x},180")
    for y in range(0, 181, 5):
        act("run", cmd=f"LINE 0,{y} 256,{y}")

    cases = {}
    for row in range(6):
        side = 1 if row % 2 == 0 else -1
        for col in range(8):
            angle = col * math.pi / 4
            u, v = math.cos(angle), math.sin(angle)
            def xy(x, y):
                return (16 + col * 32 + x*u - y*v, 165 - row * 30 + x*v + y*u)

            before = set(model())
            act("start", cmd="SPDS_CYLINDER")
            for p in (xy(-11, -4*side), xy(11, -4*side), xy(0, -12*side)):
                point(p)
            h, = set(model()) - before
            if row >= 2:
                edit(h, f"fl={row//2}")
            cases[h] = (row, col, xy(-11, -4*side), xy(11, -4*side),
                        xy(-11, 4*side), xy(11, 4*side), xy(0, -4*side), xy(0, 4*side))

    fresh(save("QA-Cylinders.dwg"))
    assert len(model()) == 150
    for h, (row, col, *locations) in cases.items():
        data = edit(h)
        assert data["ft"]["Choice"]["index"] == 2
        assert data["sd"]["Choice"]["index"] == row % 2
        assert data["fl"]["Choice"]["index"] == row // 2
        g = grips(h)
        for i, p in enumerate(locations, 100):
            assert math.dist(g[i][:2], p) < 1e-8, (row, col, g, p)
    window = [-2, -2, 258, 182]
    plot("cylinders", 1, 0, window, lineweights=False)
    save("QA-Cylinders.dxf")
    print("48 cylinders, 288 grip coordinates OK", flush=True)


if __name__ == "__main__":
    def test(proc, tmp):
        out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
        check(proc, tmp, partial(scenario, out))
    run(test)
