"""Проверка загрузки Open SPDS в установленном редакторе с временным профилем."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import uuid


ROOT = Path(__file__).resolve().parents[1]
EXE = Path(os.environ["SPDS_OCS_EXE"])


def wait_graphics(send):
    """Дождаться публикации графики для последнего изменения чертежа."""
    reply = send("plugin_wait", plugins=["local.spds"], timeout_ms=20000)
    assert reply["settled"] and reply["waiting"] == [] and isinstance(reply["version"], int), reply
    print("plugin_wait", reply["version"], reply["waited_ms"], flush=True)
    return reply


def check(proc, tmp):
    def send(op, **params):
        proc.stdin.write(json.dumps(dict(op=op, **params)) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert result["ok"], (op, str(result)[:500])
        return result

    def command(op, **params):
        return send(op, protocol=1, document_id=doc, request_id=uuid.uuid4().hex, **params)

    def dialog(cmd, *fields, submit=True):
        state = command("start", cmd=cmd)["state"]
        assert state["plugin_dialog"]["plugin"] == "local.spds", cmd
        for field in [*fields, "submit" if submit else "cancel"]:
            command("action", name="plugin_dialog", value=field)

    def point(x, y):
        command("input", kind="point", point=[x, y, 0])

    ready = json.loads(proc.stdout.readline())
    assert ready["ready"]
    print("Open CAD Studio", ready["version"])
    send("new")
    doc = send("state", protocol=1)["document_id"]
    # Отсутствие команды проверяем и через диспетчер, помимо состава ленты.
    for name in ("SPDS_FIND", "SPDS_FRAME", "SPDS_WELD", "SPDS_BREAK"):
        req = dict(op="start", protocol=1, document_id=doc, request_id=uuid.uuid4().hex, cmd=name)
        proc.stdin.write(json.dumps(req) + "\n")
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())
        assert not result["ok"] and name in result["error"], (name, str(result)[:300])
    print("Unpublished commands unavailable OK")
    for cmd in ("SPDS_SECTION", "SPDS_SLICE", "SPDS_VIEW", "SPDS_SECTION_TITLE", "SPDS_VIEW_TITLE",
                "SPDS_POSITION", "SPDS_LEADER", "SPDS_LINEAR_MARK", "SPDS_DETAIL_LEADER",
                "SPDS_COMB", "SPDS_CHAIN", "SPDS_CUT_LEADER"):
        dialog(cmd, submit=False)
    dialog("SPDS_AXIS", "mark=А")
    point(0, 2000)
    point(1000, 2000)
    command("input", kind="enter")
    scenarios = [
        ("SPDS_ARC_AXIS", [], [(40, 260), (62, 260), (40, 282)]),
        ("SPDS_GRID", [], [(100, 256)]),
        ("SPDS_POLAR_GRID", [], [(210, 243)]),
    ]
    for cmd, fields, points in scenarios:
        dialog(cmd, *fields)
        for x, y in points:
            point(x, y)

        if cmd == "SPDS_ARC_AXIS":
            command("input", kind="enter")

    def verify():
        assert not send("query", type="INSERT")["entities"]
        assert len(send("query", type="LWPOLYLINE")["entities"]) == 4
        print("Single, arc, rectangular and polar axes OK")

    verify()
    for ext in ("dwg", "dxf"):
        path = str(tmp / ("axes." + ext))
        assert send("save", path=path)["dropped_on_save"] == 0
        send("open", path=path)
        verify()
        print(ext, "OK")


def run(check):
    package = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist" / "local.spds"
    with tempfile.TemporaryDirectory() as work:
        tmp = Path(work)
        for directory in ("plugins", "profile", "bundled", "local"):
            (tmp / directory).mkdir()
        shutil.copytree(package, tmp / "bundled" / "local.spds")
        env = dict(os.environ, OCS_PLUGINS_DIR=str(tmp / "plugins"),
                   OCS_BUNDLED_PLUGINS_DIR=str(tmp / "bundled"), APPDATA=str(tmp / "profile"),
                   LOCALAPPDATA=str(tmp / "local"))
        with subprocess.Popen([EXE, "--serve"], env=env, encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                check(proc, tmp)
            finally:
                proc.stdin.close()
                proc.wait(timeout=15)


if __name__ == "__main__":
    run(check)
