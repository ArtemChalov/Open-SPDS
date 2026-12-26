"""Reproduce the timing of the first SVG plot in OpenCADStudio --serve.

Run from the Open-SPDS root after build.ps1, with SPDS_OCS_EXE set:
    python -X utf8 tests/repro/oops_svg.py output-directory 10

Creates a new output directory. No input drawing or external test samples
are required. The diagnostic records incomplete plots instead of retrying.
"""

import csv
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import uuid
import xml.etree.ElementTree as ET

TESTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TESTS))
from compatibility import run, wait_graphics


def generate_fixture(out):
    env = {k: v for k, v in os.environ.items() if not k.startswith("SPDS_LEADERS")}
    env["SPDS_QA_OUTPUT"] = str(out)
    with (out / "generate.log").open("w", encoding="utf-8") as log:
        subprocess.run([sys.executable, "-X", "utf8", str(TESTS / "leaders.py")],
                       env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    return out / "leaders-1.dwg"


def labels(svg):
    return sorted(t.text for t in ET.parse(svg).iter("{http://www.w3.org/2000/svg}text"))


def trial(proc, tmp, fixture, out, mode, index):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        if not result["ok"]:
            raise RuntimeError((op, result.get("error")))
        return result

    def act(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)

    def save(name):
        assert send("save", path=str(tmp / (name + ".dwg")))["dropped_on_save"] == 0

    def plot(name):
        svg = out / f"{mode}-{index}-{name}.svg"
        act("plot", path=str(svg), paper="A3", orientation="Landscape",
            layout="Model", area="window", window=[0, 0, 290, 135],
            center=True, scale="1:1")
        return labels(svg)

    ready = json.loads(proc.stdout.readline())
    assert ready["ready"]
    send("new")
    send("open", path=str(fixture))
    doc = send("state", protocol=1)["document_id"]
    handles = sorted((e["handle"] for e in send("query", type="LWPOLYLINE")["entities"]),
                     key=lambda h: int(h, 16))
    assert len(handles) == 7
    if mode == "warm":
        act("start", cmd="SPDS_REGEN")
        assert len(plot("before")) == 14
    if mode not in ("open", "wait-open", "named-open"):
        act("select", clear=True)
        act("select", handles=[handles[i] for i in (0, 3, 6)])
        act("start", cmd="ERASE")
        act("select", clear=True)
        save("partial")
        act("undo")
        save("undo")
        act("redo")
        save("redo")
        act("run", cmd="OOPS")
    if mode in ("named-open", "named-oops"):
        wait_graphics(send)
    elif mode in ("wait-open", "wait-oops"):
        barrier = send("plugin_wait", quiet_ms=250, timeout_ms=5000)
        assert barrier["settled"], barrier
        print("plugin_wait", barrier["waited_ms"], flush=True)
    elif mode == "sleep":
        time.sleep(1.6)
    elif mode == "pump":
        for _ in range(12):
            send("state", protocol=1)
            time.sleep(.012)
    elif mode == "regen":
        act("start", cmd="SPDS_REGEN")
    first = plot("first")
    live = send("query", type="LWPOLYLINE")["entities"]
    assert sorted(e["handle"] for e in live) == sorted(handles)
    act("start", cmd="SPDS_REGEN")
    control = plot("control")
    assert len(control) == 14
    if mode.startswith("named-"):
        assert first == control, (mode, index, first, control)
    return (ready["version"], mode, index, len(live), len(first), len(control), first == control)


def main():
    if len(sys.argv) not in (2, 3):
        raise SystemExit("usage: oops_svg.py NEW_OUTPUT_DIRECTORY [TRIALS_PER_MODE]")
    out = Path(sys.argv[1]).resolve()
    trials = int(sys.argv[2]) if len(sys.argv) == 3 else 10
    if trials < 1:
        raise SystemExit("TRIALS_PER_MODE must be positive")
    # compatibility.run reads its optional package argument from argv.
    sys.argv[1:] = []
    out.mkdir(parents=True)
    fixture = generate_fixture(out)
    with (out / "results.csv").open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(("ocs", "mode", "trial", "owners", "first_text", "control_text", "equal"))
        for mode in ("oops", "open", "warm", "pump", "regen", "sleep", "wait-open", "wait-oops",
                     "named-open", "named-oops"):
            for index in range(1, trials + 1):
                def check(proc, tmp):
                    result = trial(proc, tmp, fixture, out, mode, index)
                    writer.writerow(result)
                    stream.flush()
                    print(*result, flush=True)
                run(check)


if __name__ == "__main__":
    main()
