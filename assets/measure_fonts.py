"""Regenerate the numeric stroke-font measurements from an OCS v2026.52 checkout.
Only bearings, advances and extents are stored. No font files or outlines are embedded.
"""
import json
import math
import re
import sys
from pathlib import Path

root = Path(sys.argv[1])
settings = (root / "crates/ocs_model/src/text/lff.rs").read_text("utf8")
aliases = dict(re.findall(r'\("(\w+)", "(\w+)"\)', settings.split("const ALIASES:")[1].split("];")[0]))
advance = {}
for name, data in re.findall(r'"(\w+)",\s*&\[(.*?)\]', settings.split("const SHX_ADVANCE:")[1].split("];")[0], re.S):
    advance[name.lower()] = {int(c): float(w) for c, w in re.findall(r'\((\d+), ([\d.]+)\)', data)}

def read(name):
    data = (root / f"assets/fonts/{name}.lff").read_text("utf8")
    def spacing(key, default):
        m = re.search(key+r'Spacing:\s*([\d.]+)',data)
        return float(m[1]) if m else default
    glyphs = {}
    refs = {}
    for code, lines in re.findall(r'^\[([0-9a-fA-F]+)\][^\n]*\n([^\[]*)',data,re.M):
        n = int(code,16)
        pts = glyphs[n] = []
        for line in lines.splitlines():
            if re.fullmatch('[Cc][0-9a-fA-F]+',line):
                refs.setdefault(n,[]).append(int(line[1:],16))
                continue
            last = None
            for s in line.split(";"):
                try:
                    x,y,*b = s.split(",")
                    p = complex(float(x),float(y))
                    arc = float(b[0].lstrip("Aa")) if b else 0
                except ValueError:
                    continue
                if last is not None and abs(arc)>1e-6:
                    theta = 4*math.atan(arc)
                    center = (last+p)/2 + 1j*(p-last)/(2*math.tan(theta/2))
                    count = max(2,math.ceil(abs(theta)*8/math.pi))
                    for j in range(1,count):
                        a = theta*j/count
                        pts.append(center+(last-center)*complex(math.cos(a),math.sin(a)))
                pts.append(p)
                last = p
    for _ in range(4):
        for c in list(refs):
            if all(other not in refs for other in refs[c]):
                for other in refs.pop(c):
                    glyphs[c].extend(glyphs.get(other,[]))
    return glyphs,spacing('Letter',3),spacing('Word',6.75)

fallback = read("unicode")[0]
fonts = {}
spaces = dict(txt=9, monotxt=9, simplex=9*19/21, romans=9, romand=9, romanc=9, complex=9, italic=9, gdt=9, isocp=3.6)
for name in 'txt monotxt standard iso iso3098 isocp simplex romans romand romanc complex italic cyrillic'.split():
    glyphs,letter,space = read(aliases.get(name.upper(),name))
    table = {}
    for code in [*range(33,127),*range(0x400,0x460),176,177,216,215,248,8960,8470,178,179,8211,8212,8709]:
        pts = glyphs.get(code) or fallback.get(code)
        if not pts:
            continue
        xs = [p.real for p in pts]
        pen = advance.get(name,{}).get(code,max(xs)+letter)
        table[chr(code)] = [round(a,4) for a in (min(xs),max(xs),pen)]
    table[" "] = [0,0,spaces.get(name,space)]
    fonts[name] = table
Path(__file__).with_name('font_metrics.json').write_text(json.dumps(fonts,ensure_ascii=False,separators=(',',':')),'utf8')
