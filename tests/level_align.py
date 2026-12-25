"""Перенос начала линии и пересчёт двух независимых серий через --serve."""
import json
import uuid
from compatibility import run


def check(proc, tmp):
    def send(op, **params):
        proc.stdin.write(json.dumps(dict(op=op, **params)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:500])
        return result

    def cmd(op, **params):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **params)["state"]

    def points(*pairs):
        for x, y in pairs:
            cmd("input", kind="point", point=[x, y, 0])
        assert not cmd("input", kind="enter")["command"]

    def align(name):
        cmd("start", cmd=name)
        # Выбор за стрелку, на середине горизонтали и за стойку.
        points((30, 0), (50, 1500), (230, -250))

    def refs():
        return sorted(send("query", type="INSERT")["entities"], key=lambda r: r["position"][1])

    def tips():
        lines = send("query", type="LINE")["entities"]
        return [r["position"][0] + next(l["start"][0] for l in lines
                if l["space"] == r["block"] and l["start"][0] == l["end"][0]) for r in refs()]

    assert json.loads(proc.stdout.readline())["ready"]
    send("new")
    doc = send("state", protocol=1)["document_id"]
    cmd("start", cmd="SPDS_LEVEL_OPEN")
    points((0, 0), (30, 0), (30, 10))
    cmd("start", cmd="SPDS_LEVEL_OPEN")
    points((100, 1500), (20, 1500), (20, 1510), (200, -250), (230, -250), (230, -260))
    original = refs()
    assert tips() == [230, 30, 20]
    align("SPDS_LEVEL_BASE")
    assert [r["position"][0] for r in refs()] == [0, 0, 0]
    assert tips() == [230, 30, 20]
    cmd("undo")
    assert refs() == original
    cmd("redo")
    assert tips() == [230, 30, 20]
    assert [r["position"][0] for r in refs()] == [0, 0, 0]
    before = refs()
    cmd("start", cmd="SPDS_LEVEL_ALIGN")
    points((30, 0), (20, 1500), (230, -250))
    assert [r["attributes"]["LEVEL"] for r in refs()] == ["-0,250", "+0,000", "+1,500"]
    assert tips() == [230, 30, 20]
    cmd("undo")
    assert refs() == before
    print("Two series, baseline, fixed tips, recalc, grouped undo and redo OK")


if __name__ == "__main__":
    run(check)
