"""Run the built setup and uninstaller in throwaway Windows profiles.

python installer/test.py [--previous <RC2/local.spds>] [--editor <OpenCADStudio.exe>]
"""
from pathlib import Path
import argparse
import hashlib
import json
import os
import subprocess
import tempfile
import tomllib

DIST = Path(__file__).resolve().parents[1] / "dist"
PACKAGE = DIST / "local.spds"
VERSION = tomllib.loads((PACKAGE / "plugin.toml").read_text(encoding="utf-8"))["plugin"]["version"]
SETUP = DIST / f"Open-SPDS-{VERSION}-OpenCADStudio-2026.53-x64-Setup.exe"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def execute(exe, env, *args, fail=False):
    cmd = [exe, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", *args]
    result = subprocess.run(cmd, env=env, timeout=90)
    assert (result.returncode != 0) == fail, (exe, result.returncode)


def check_editor(editor, env):
    with subprocess.Popen([editor, "--serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8", env=env) as proc:
        def send(op, **args):
            proc.stdin.write(json.dumps(dict(op=op, **args)) + "\n")
            proc.stdin.flush()
            response = json.loads(proc.stdout.readline())
            assert response["ok"], (op, str(response)[:500])
            return response

        try:
            ready = json.loads(proc.stdout.readline())
            assert ready["ready"] and ready["version"] == "2026.53"
            send("new")
            doc = send("state", protocol=1)["document_id"]
            dialog = send("start", cmd="SPDS_ABOUT", protocol=1, document_id=doc,
                          request_id="about")["state"]["plugin_dialog"]
            assert dialog["plugin"] == "local.spds" and VERSION in json.dumps(dialog)
            assert "Plugin API 108" in json.dumps(dialog)
            send("action", name="plugin_dialog", value="cancel", protocol=1,
                 document_id=doc, request_id="cancel")
            assert send("plugin_wait", plugins=["local.spds"], timeout_ms=20000)["settled"]
        finally:
            proc.stdin.close()
            proc.wait(timeout=20)


def test(folder, custom, previous, editor):
    profile = folder / "Профиль пользователя"
    root = folder / "custom plugins" if custom else profile / "OpenCADStudio" / "plugins"
    env = dict(os.environ, APPDATA=str(profile), LOCALAPPDATA=str(folder / "local"),
               OCS_BUNDLED_PLUGINS_DIR=str(folder / "empty"))
    for d in (profile, root, folder / "local", folder / "empty"):
        d.mkdir(parents=True, exist_ok=True)
    env.pop("OCS_PLUGINS_DIR", None)
    if custom:
        env["OCS_PLUGINS_DIR"] = str(root)
    package = root / "local.spds"
    lock = root / "plugin.lock.json"
    other = root / "other" / "settings"
    other.parent.mkdir()
    other.write_bytes(b"keep")
    original = b'{"version":1,"plugins":{}}'
    lock.write_bytes(original)
    dll, manifest = package / "spds.dll", package / "plugin.toml"
    if custom:
        package.mkdir()
        manifest.write_text('[plugin]\nid = "other"\n')
        execute(SETUP, env, f"/EDITOR={editor}", fail=True)
        assert not dll.exists() and '"other"' in manifest.read_text()
        if previous:
            for file in (dll, manifest):
                file.write_bytes((previous / file.name).read_bytes())
        else:
            dll.write_bytes(b"old")
            manifest.write_text('[plugin]\nid = "local.spds"\nversion = "0.8.0"\n')
        before = (sha(dll), sha(manifest))
        execute(SETUP, env, f"/EDITOR={folder / 'missing' / 'OpenCADStudio.exe'}", fail=True)
        assert before == (sha(dll), sha(manifest))
    args = [f"/EDITOR={editor}"] if custom else []
    # The standard profile also exercises automatic detection of the installed editor.
    if editor != DEFAULT_EDITOR:
        args = [f"/EDITOR={editor}"]
    fonts = profile / "OpenCADStudio" / "fonts"
    files = sorted((DIST.parent / "assets" / "fonts").glob("GOSTTypeB-oSPDS-*"))
    assert len(files) == 3
    if custom:
        fonts.mkdir(parents=True, exist_ok=True)
        (fonts / files[0].name).write_bytes(b"keep")
    execute(SETUP, env, *args)
    expected = {p.name: b"keep" if custom and p == files[0] else p.read_bytes() for p in files}
    assert all((fonts / n).read_bytes() == data for n, data in expected.items())
    assert lock.read_bytes() == original and other.read_bytes() == b"keep"
    assert sha(dll) == sha(PACKAGE / dll.name) and sha(manifest) == sha(PACKAGE / manifest.name)
    (package / "user-settings.txt").write_bytes(b"local")
    # Simulate the editor's consent record only in this test profile.
    approved = json.dumps({"version": 1, "plugins": {"local.spds": {
        "version": VERSION, "library": dll.name, "sha256": sha(dll)}}}).encode()
    lock.write_bytes(approved)
    execute(SETUP, env, *args)
    assert lock.read_bytes() == approved and other.read_bytes() == b"keep"
    assert sha(dll) == sha(PACKAGE / dll.name)
    assert (package / "docs" / "THIRD-PARTY-NOTICES.txt").is_file()
    check_editor(editor, env)
    uninstall, = (package / "uninstall").glob("unins*.exe")
    execute(uninstall, env)
    assert not dll.exists() and not manifest.exists()
    assert all((fonts / n).read_bytes() == data for n, data in expected.items())
    assert lock.read_bytes() == approved and other.read_bytes() == b"keep"
    assert (package / "user-settings.txt").read_bytes() == b"local"
    print("OCS_PLUGINS_DIR" if custom else "APPDATA", VERSION, "OK", flush=True)


DEFAULT_EDITOR = Path(os.environ["ProgramFiles"]) / "Open CAD Studio" / "OpenCADStudio.exe"
if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--editor", type=Path, default=DEFAULT_EDITOR)
    options = parser.parse_args()
    if not __debug__:
        raise RuntimeError("Run installer tests without -O")
    for mode in (False, True):
        with tempfile.TemporaryDirectory(prefix="OpenSPDS-Setup-") as tmp:
            test(Path(tmp), mode, options.previous, options.editor)
