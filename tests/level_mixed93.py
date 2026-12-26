"""Read existing level marks, add new ones and verify the DWG round trip."""
import json
import os
import shutil
import time
import uuid
from pathlib import Path
from compatibility import run


def check(proc, tmp):
    def send(op, **args):
        proc.stdin.write(json.dumps(dict(op=op, **args))+"\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:450])
        return result

    def cmd(op, **args):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **args)

    def objects(kind):
        return {r["handle"]: r for r in send("query", type=kind)["entities"]}

    def lines():
        return {k: v["vertices"] for k, v in objects("LWPOLYLINE").items()
                if len(v["vertices"]) == 2}

    def settle():
        for _ in range(10):
            time.sleep(.04)
            send("state", protocol=1)

    def read_value(h):
        cmd("select", clear=True)
        cmd("select", handles=[h])
        state = cmd("start", cmd="SPDS_LEVEL_SETTINGS")["state"]
        assert state.get("plugin_dialog"), (h, str(state)[-350:])
        text = state["plugin_dialog"]["values"]["value"]["Text"]
        cmd("action", name="plugin_dialog", value="cancel")
        cmd("select", clear=True)
        return float(text)

    def check_blocks():
        current = objects("INSERT")
        assert current.keys() == blocks.keys()
        for h, row in blocks.items():
            assert current[h]["block"] == row["block"]
            assert current[h]["attributes"] == row["attributes"]
            assert all(abs(a - b) < 1e-6 for a, b in zip(current[h]["position"], row["position"]))

    def output(label):
        nonlocal doc
        cmd("select", clear=True)
        settle()
        before = lines()
        send("capture", protocol=1, request_id=uuid.uuid4().hex, document_id=doc, layout="Model",
             view="extents", renderer="gpu", max_dimension=1200, path=str(out/(label+".png")))
        for ext in (".dxf", ".dwg"):
            target = out/(label+ext)
            assert send("save", path=str(target))["dropped_on_save"] == 0
            if ext == ".dxf":
                text = target.read_text(encoding="utf-8").splitlines()
                assert text.count("spds.net.app") == len(before)
                assert sum(t.startswith("xd10|") for t in text) == len(before)
        send("open", path=str(target))
        doc = send("state", protocol=1)["document_id"]
        check_blocks()
        after = lines()
        assert before.keys() == after.keys()
        assert all(abs(x-y) < 1e-6 for h, vs in before.items()
                   for v, w in zip(vs, after[h]) for x, y in zip(v, w))
        vals = {h: read_value(h) for h in lines()}
        (out/(label+".json")).write_text(json.dumps({"lines": after, "values": vals}), encoding="utf-8")
        print(label, vals, flush=True)
        return vals

    assert json.loads(proc.stdout.readline())["ready"]
    out = Path(os.environ.get("SPDS_QA_OUTPUT", str(tmp)))
    out.mkdir(exist_ok=True, parents=True)
    file = Path(os.environ["SPDS_MIXED_SAMPLE"])
    original = tmp/"initial.dwg"
    shutil.copyfile(file, original)
    send("open", path=str(original))
    doc = send("state", protocol=1)["document_id"]
    settle()
    originals = lines()
    blocks = objects("INSERT")
    assert set(originals) == {"325", "329", "32D", "331", "339"} and len(blocks) == 5
    assert read_value("329") == 1.815
    vals = output("initial-levels")
    assert set(vals) == set(originals)
    assert [vals[h] for h in ("325","339","331")] == [0.,0.,6.]
    # Modify a real mark without replacing its handle. Add a series on another zero.
    cmd("select", handles=["329"])
    cmd("start", cmd="SPDS_LEVEL_SETTINGS")
    for arg in ("value=1.800", "submit"):
        cmd("action", name="plugin_dialog", value=arg)
    assert read_value("329") == 1.8
    cmd("start", cmd="SPDS_LEVEL")
    for x, y in [(16000,600), (17400,600), (17400,1150),
                 (16250,3500), (17700,3500), (17700,2800),
                 (19000,4800), (19000,4800), (19000,5500)]:
        cmd("input", kind="point", point=[x,y,0])
    cmd("input", kind="enter")
    assert len(lines()) == len(originals) + 3, len(lines())
    check_blocks()
    changed = output("roundtrip-levels")
    fresh = sorted(set(changed)-set(vals), key=lambda h: lines()[h][0][1])
    assert [changed[h] for h in fresh] == [0., 2.9, 4.2] and changed["329"] == 1.8
    assert original.read_bytes() == file.read_bytes()
    print("API 104 mixed sample: native edit, new series, unchanged inserts, DWG reopen OK")


if __name__ == "__main__":
    run(check)
