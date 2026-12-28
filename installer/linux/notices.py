"""Build the Linux license inventory from the locked native dependency graph."""
import json
from pathlib import Path
import re
import sys

fallback = Path(__file__).parents[1] / "NOTICES.txt"
extra = {s.strip().splitlines()[0]: s.strip()
         for s in re.split(r"\n-{76}\n", fallback.read_text(encoding="utf-8"))}
print(f"Open SPDS {sys.argv[1]} for Linux. See LICENSE, LICENSE-MIT and assets/ocs/NOTICE.txt.")
print(f"https://github.com/ArtemChalov/Open-SPDS/tree/v{sys.argv[1]}")
for p in sorted(json.load(sys.stdin)["packages"], key=lambda item: item["name"]):
    if p["name"] == "spds":
        continue
    key = f"{p['name']} {p['version']}"
    print("\n" + "-" * 76 + "\n")
    if key in extra:
        print(extra[key])
        continue
    src = p["source"]
    if src.startswith("git+"):
        link = src[4:].split("?")[0].removesuffix(".git") + "/tree/" + src.split("#")[1]
    else:
        link = f"https://crates.io/crates/{p['name']}/{p['version']}"
    print(key, link, p["license"], sep="\n")
    directory = Path(p["manifest_path"]).parent
    files = sorted(f for f in directory.iterdir() if f.is_file() and
                   f.name.lower().startswith(("license", "licence", "copying", "notice",
                                               "third_party_notice", "copyright")))
    if p["name"] == "ocs_plugin_api":
        print("See LICENSE in this directory.")
    elif not files:
        raise RuntimeError(f"Missing license for {key}")
    for f in files:
        print("", f.name, f.read_text(encoding="utf-8-sig").strip(), sep="\n")
