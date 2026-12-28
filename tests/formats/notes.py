"""Оба диалога, вставка и повторное чтение всех встроенных надписей без XML."""
from collections import Counter
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from compatibility import ROOT, run
from signs import check


def exercise(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    entries = json.loads((ROOT / "src/extra/notes.json").read_text(encoding="utf-8"))
    assert len(entries) == 108
    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    start("LIBRARY")
    for i, (_, group, title, body) in enumerate(entries):
        values = field(f"source={i}")["values"]
        assert values["source"]["Choice"]["text"] == f"{title} · {group}", i
        values = field("button=import")["values"]
        assert [values[k]["Text"] for k in ("category", "title", "body")] == [group, title, body], i
        assert values["preset"]["Choice"]["index"] == 0 and not values["delete"]["Bool"]
    field("cancel")
    print("SPDS_LIBRARY: 108/108, category, title and full text OK", flush=True)

    def verify_text():
        entities = [o for o in model().values() if o["space"] == "*Model_Space"]
        assert len(entities) == 108 and all(o["type"] == "MText" for o in entities)
        actual = Counter(o["text"] for o in entities)
        expected = Counter(e[3] for e in entries)
        assert actual == expected, (expected - actual, actual - expected)

    for i, (_, group, title, body) in enumerate(entries):
        start("NOTE")
        values = field(f"preset={i + 1}")["values"]
        assert values["preset"]["Choice"]["text"] == f"{title} · {group}", i
        if i % 2:
            assert field("button=append")["values"]["body"]["Text"] == body, i
        submit()
        point(((i % 9) * 145, (11 - i // 9) * 90))
        clear()
    verify_text()
    print("SPDS_NOTE: 108/108, direct and appended MTEXT OK", flush=True)
    for ext in ("dwg", "dxf"):
        fresh(save("notes108." + ext, settle=True))
        verify_text()
        print(ext, "108/108 round trip OK", flush=True)

    fresh()
    act("run", cmd="CANNOSCALE 1:1")
    start("LIBRARY")
    field("source=75")
    field("button=import")
    submit("title=Тест тяги")
    start("NOTE")
    field("preset=1")
    assert field("button=append")["values"]["body"]["Text"] == entries[75][3]
    for index in (82, 88, 98):
        field(f"preset={index + 2}")
        values = field("button=append")["values"]
    text = "\n".join([entries[75][3]] + [entries[i][3] for i in (82, 88, 98)])
    assert values["body"]["Text"] == text
    submit()
    point((20, 130))
    fresh(save("mixed.dwg", settle=True))
    assert any(o.get("text") == text for o in model().values())
    labels = plot("mixed", minimum=4)
    # Редактор может выводить слова и знаки препинания отдельными элементами SVG.
    assert "".join(text.split()) == "".join("".join(labels).split()), labels
    start("LIBRARY")
    field("preset=1")
    assert field("button=load")["values"]["title"]["Text"] == "Тест тяги"
    submit("delete=true")
    start("NOTE")
    field("preset=76")
    assert field("button=append")["values"]["body"]["Text"] == entries[75][3]
    field("cancel")
    print("Personal copy, combined note, SVG/PDF/PNG and delete OK", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O")
    run(lambda proc, tmp: check(proc, tmp, exercise))
