"""Масштаб обозначений СПДС при координатах модели в миллиметрах."""
import json
import uuid
from compatibility import run


def check(proc, tmp):
    def send(op, **params):
        proc.stdin.write(json.dumps(dict(op=op, **params)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:450])
        return result

    def cmd(op, **params):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **params)["state"]

    def field(value):
        return cmd("action", name="plugin_dialog", value=value)

    def verify():
        refs = sorted(send("query", type="INSERT")["entities"], key=lambda r: r["position"][1])
        assert [r["attributes"]["LEVEL"] for r in refs] == ["+0,000", "+1,200", "+12,000"]
        lines = send("query", type="LINE")["entities"]
        for r in refs:
            text, = [a for a in r["attribute_children"] if a["tag"] == "LEVEL"]
            assert text["height"] == 500, text
            ends = [l["end"] for l in lines if l["space"] == r["block"]]
            assert [1700, 0, 0] in ends and [1500, 600, 0] in ends, ends

    print(json.loads(proc.stdout.readline())["version"])
    for units in (6, 4):
        send("new")
        doc = send("state", protocol=1)["document_id"]
        for c in (f"SETVAR INSUNITS {units}", "LINE 0,0 0,1200", "LINE 500,0 500,12000",
                  "CANNOSCALE 1:100"):
            cmd("run", cmd=c)
        header = send("header")
        print("INSUNITS", header["insertion_units"], "CANNOSCALEVALUE", header["annotation_scale_value"])
        assert header["insertion_units"] == units
        cmd("start", cmd="SPDS_LEVEL_OPEN")
        for y in (0, 1200, 12000):
            for p in ([0,y,0], [1500,y,0], [1500,y+100,0]):
                cmd("input", kind="point", point=p)
        cmd("input", kind="enter")
        verify()
        for ext in ("dwg", "dxf"):
            path = str(tmp / f"levels-{units}.{ext}")
            assert not send("save", path=path)["dropped_on_save"]
            send("open", path=path)
            doc = send("state", protocol=1)["document_id"]
            verify()
        for scale in (50, 1, 100):
            cmd("run", cmd=f"CANNOSCALE 1:{scale}")
            cmd("start", cmd="SPDS_LEVEL_OPEN")
            values = cmd("input", kind="enter")["plugin_dialog"]["values"]
            assert values["scale"]["Number"] == scale, values
            field("cancel")
        # Исправление старого масштаба 0.1 через настройки одного блока.
        ref = send("query", type="INSERT")["entities"][0]
        for scale, height in ((0.1, 0.5), (100, 500)):
            cmd("select", handles=[ref["handle"]])
            cmd("start", cmd="SPDS_LEVEL_SETTINGS")
            field(f"scale={scale}")
            field("submit")
            edited, = [e for e in send("query", type="INSERT")["entities"] if e["handle"] == ref["handle"]]
            text, = [a for a in edited["attribute_children"] if a["tag"] == "LEVEL"]
            assert abs(text["height"] - height) < 1e-8
        verify()
        print("500 mm, overrun 200 mm, three values, DWG/DXF, scale changes OK")


if __name__ == "__main__":
    run(check)
