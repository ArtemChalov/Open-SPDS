"""Быстрое преобразование 12 обозначений из signs-1.dwg без ожидания палитры."""
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from compatibility import run
from signs import check


def stress(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    fresh(Path(os.environ["SPDS_QA_OUTPUT"]) / "signs-1.dwg")
    before = model()
    slope, = [h for h, obj in before.items() if obj.get("vertices") == [[20, 100], [95, 125]]]
    # Контур поиска помещения и владелец марки имеют одинаковые вершины.
    walls = [[170, 15], [240, 15], [240, 72], [170, 72]]
    boundary, room = sorted((h for h, obj in before.items() if obj.get("vertices") == walls),
                            key=lambda h: int(h, 16))
    owners = [h for h, obj in before.items() if obj["type"] != "Line" and h != boundary]
    assert len(owners) == 12 and room in owners
    for i in range(25):
        for command, p, expected in (("MOVE", (10, 20), (60, 150)), ("ROTATE", (0, 50), (-130, 50))):
            clear()
            act("select", handles=owners)
            act("start", cmd=command)
            point((0, 0))
            point(p)
            clear()
            after = model()
            assert all(after[h] != before[h] for h in owners)
            marker = grips(slope)[99]
            assert max(abs(x-y) for x, y in zip(marker, expected)) < 1e-7, (i, command, marker)
            clear()
            act("undo")
            assert model() == before
    print("50/50 MOVE, ROTATE, Undo")


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, stress))
