# First SVG plot with asynchronous plugin graphics

This diagnostic uses OpenCADStudio 2026.52 at [66a6ea7](https://github.com/HakanSeven12/OpenCADStudio/commit/66a6ea7ef589772f7602a15c89427801c8c79af9) on Windows x64, Plugin API 102 and Open SPDS 0.3.1-dev. The sample drawing is generated locally by [the leaders test](../leaders.py). No external DWG is needed.

From the Open-SPDS repository root with Rust, Python 3 and a matching OpenCADStudio build, run the following in PowerShell. Use a new output directory.

```powershell
.\build.ps1
$env:SPDS_OCS_EXE = 'C:\OpenCADStudio\OpenCADStudio.exe'
python -X utf8 tests/repro/oops_svg.py "$env:TEMP\ocs-svg-$([guid]::NewGuid())" 10
```

Each row comes from a new `--serve` process and a temporary profile. The test opens a generated DWG containing seven leaders, reads the owner handles and, except in `open`, erases three, saves, undoes, saves, redoes, saves and runs OOPS. It then exports a fixed window to SVG. The script records the first export even if it is incomplete. In each process it also checks the seven original handles, runs the plugin command `SPDS_REGEN` and plots the same window as a control. The equality column compares the sorted SVG text, including duplicates.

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
