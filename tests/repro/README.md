# First SVG plot with asynchronous plugin graphics

For API 104 the additional modes `named-open` and `named-oops` send `{"op":"plugin_wait","plugins":["local.spds"],"timeout_ms":20000}`. Both require a settled response with no waiting plugins and compare the first plot with the regenerated control. The other modes remain timing diagnostics.

With API 103 at [b75466b](https://github.com/HakanSeven12/OpenCADStudio/commit/b75466b8c794cff0af0844c1b8f0ad4b878b92b6), the script also runs `wait-open` and `wait-oops`. It requires the editor to support `plugin_wait` and checks `settled` after a quiet interval of 250 ms with a 5000 ms timeout. A quiet interval can end before the first publication. The archived results below predate these two cases.

The original diagnostic used OpenCADStudio 2026.52 at [66a6ea7](https://github.com/HakanSeven12/OpenCADStudio/commit/66a6ea7ef589772f7602a15c89427801c8c79af9) on Windows x64, Plugin API 102 and Open SPDS 0.3.1-dev. The sample drawing is generated locally by [the leaders test](../leaders.py). No external DWG is needed.

From the Open-SPDS repository root with Rust, Python 3 and a matching OpenCADStudio build, run the following in PowerShell. Use a new output directory.

```powershell
.\build.ps1
$env:SPDS_OCS_EXE = 'C:\OpenCADStudio\OpenCADStudio.exe'
python -X utf8 tests/repro/oops_svg.py "$env:TEMP\ocs-svg-$([guid]::NewGuid())" 10
```

Each row comes from a new `--serve` process and a temporary profile. The test opens a generated DWG containing seven leaders, reads the owner handles and, except in `open`, `wait-open` and `named-open`, erases three, saves, undoes, saves, redoes, saves and runs OOPS. It then exports a fixed window to SVG. The script records the first export even if it is incomplete. In each process it also checks the seven original handles, runs the plugin command `SPDS_REGEN` and plots the same window as a control. The equality column compares the sorted SVG text, including duplicates.

| Mode | Difference in sequence | First export with all 14 labels |
| --- | --- | ---: |
| `oops` | Plot immediately after OOPS | 0/10 |
| `open` | Plot after opening and querying handles, no edits | 0/10 |
| `warm` | Run SPDS_REGEN and verify one complete plot before ERASE | 10/10 |
| `pump` | Send 12 state requests 12 ms apart after OOPS | 10/10 |
| `regen` | Run SPDS_REGEN after OOPS | 10/10 |
| `sleep` | Sleep 1.6 s after OOPS with no requests | 4/10 |

All 60 controls contained 14 labels. The symptom depends on timing. These measurements do not establish that OOPS damages any drawing data. SPDS_REGEN republishes model graphics synchronously. A fixed delay or number of state requests is not a readiness guarantee.

[Measurements](results.csv) · [First SVG](oops-1-first.svg) · [Control SVG from the same process](oops-1-control.svg)
