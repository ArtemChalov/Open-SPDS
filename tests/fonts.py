"""Шрифты в профиле редактора, стили в чертеже, параметры СПДС и печать."""
import re
import xml.etree.ElementTree as ET

from compatibility import run
from signs import check

BASE = "GOST-2.304_Type-B"
STYLES = [BASE, BASE + "_italic", BASE + "_shrink"]


def read(path):
    with path.open(encoding="utf-8") as lines:
        tags = [(int(code), value.rstrip("\r\n")) for code, value in zip(lines, lines)]
    records = []
    for code, value in tags:
        if code == 0:
            records.append({0: value})
        elif records and code < 1000:
            records[-1][code] = value
    current = tags[tags.index((9, "$TEXTSTYLE")) + 1][1]
    styles = [r for r in records if r[0] == "STYLE" and r[2].lower().startswith(BASE.lower())]
    return current, {s[2]: s for s in styles}, [r.get(7) for r in records if r[0] == "TEXT"]


def exercise(fresh, act, start, field, submit, point, save, model, plot, edit, grips, verify, clear):
    fresh()
    act("run", cmd="SETVAR INSUNITS 4")
    act("run", cmd="CANNOSCALE 1:1")
    assert start("LEVEL_PLAN_OPEN")["font"]["Choice"]["text"] == BASE
    field("cancel")
    initial, styles, _ = read(save("empty.dxf", settle=True))
    assert not styles
    for i, name in enumerate(STYLES):
        values = start("LEVEL_PLAN_OPEN")
        assert values["font"]["Choice"]["text"] == STYLES[max(0, i - 1)], values
        submit("value=123.456", "height=5", "font=" + name, "scale=1")
        point((32, 46 - i * 18))
        if not i:
            current, styles, _ = read(save("first.dxf", settle=True))
            assert current == initial and set(styles) == set(STYLES), (current, styles)
    dwg = save("fonts.dwg", settle=True)
    fresh(dwg)
    assert start("LEVEL_PLAN_OPEN")["font"]["Choice"]["text"] == STYLES[2]
    field("cancel")
    dxf = save("fonts.dxf", settle=True)
    current, styles, labels = read(dxf)
    print("STYLE", [(s[2], s[3], s[41], s[50]) for s in styles.values()])
    assert current == initial and set(styles) == set(STYLES) == set(labels), (current, styles, labels)
    for i, name in enumerate(STYLES):
        style = styles[name]
        assert float(style[40]) == float(style[50]) == 0
        assert abs(float(style[41]) - (0.8 if i == 2 else 1)) < 1e-6
        suffix = "Italic" if i == 1 else "Regular"
        assert style[3] in ("GOST Common" + (" Italic" if i == 1 else "") + ".ttf",
                            f"GOSTTypeB-oSPDS-{suffix}.ttf"), style
    plot("fonts", minimum=3, window=[0, 0, 64, 56])
    texts = list(ET.parse(dxf.with_suffix(".svg")).iter("{http://www.w3.org/2000/svg}text"))
    assert len(texts) == 3
    for name, text in zip(STYLES, texts):
        family = "GOST Common" if styles[name][3].startswith("GOST Common") else "GOST Type B oSPDS"
        assert family in text.get("font-family", ""), text.attrib
    print("SVG", [t.get("font-family") for t in texts])

    # Изменённый пользователем прямой стиль и два стиля под другими именами.
    source = dxf.with_name("first.dxf").read_text(encoding="utf-8")
    source = source.replace(STYLES[1], "ExistingItalic").replace(STYLES[2], "ExistingShrink")
    source, count = re.subn(r"(\n" + re.escape(BASE) + r"\n\s*70\n[^\n]*\n\s*40\n[^\n]*\n\s*41\n)[^\n]*",
                            r"\g<1>0.67", source)
    assert count == 1
    custom = dxf.with_name("custom.dxf")
    custom.write_text(source, encoding="utf-8")
    fresh(custom)
    start("LEVEL_PLAN_OPEN")
    submit("value=7.1", "font=" + STYLES[1])
    point((32, 28))
    current, styles, _ = read(save("custom-out.dxf", settle=True))
    assert current == initial and set(styles) == set(STYLES)
    assert abs(float(styles[BASE][41]) - 0.67) < 1e-6 and float(styles[STYLES[2]][41]) == 0.8
    print("Existing width 0.67 preserved, missing styles added")
    print("Type B, italic, shrink, default, DWG and DXF OK", flush=True)


if __name__ == "__main__":
    run(lambda proc, tmp: check(proc, tmp, exercise))
