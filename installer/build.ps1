#Requires -Version 7.0
param([string]$Compiler = 'ISCC.exe')

$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $iscc = (Get-Command $Compiler -CommandType Application).Source
    & ./build.ps1
    $json = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $packages = ($json | ConvertFrom-Json).packages
    $version = ($packages | Where-Object name -eq 'spds').version
    if ($version -notmatch '^(\d+\.\d+\.\d+)(?:-rc\.(\d+))?$') { throw "Unsupported version $version" }
    $fileVersion = $Matches[1] + '.' + ($Matches[2] ?? '0')
    $manifest = Get-Content 'dist/local.spds/plugin.toml' -Raw
    if (!$manifest.Contains(('version = "{0}"' -f $version)) -or !$manifest.Contains('api_version = 108')) {
        throw 'Unexpected plugin version or SDK'
    }

    # The five packages in NOTICES.txt omit the full license text from the crate.
    $missing = @{}
    foreach ($section in ((Get-Content "$PSScriptRoot/NOTICES.txt" -Raw) -split '\r?\n-{76}\r?\n')) {
        $missing[($section.Trim() -split '\r?\n')[0]] = $section.Trim()
    }
    $entries = @(
        "Open SPDS $version for Windows x64. Dependency notices including build tools."
        "Source and Cargo.lock at https://github.com/ArtemChalov/Open-SPDS/tree/v$version"
        "See LICENSE, LICENSE-MIT and assets/ocs/NOTICE.txt in this directory."
    ) -join [Environment]::NewLine
    $entries = @($entries)
    foreach ($package in ($packages | Sort-Object name, version)) {
        $name = $package.name
        if ($name -eq 'spds') { continue }
        $key = "$name $($package.version)"
        if ($missing.ContainsKey($key)) { $entries += $missing[$key]; continue }
        $url = "https://crates.io/crates/$name/$($package.version)"
        if ($package.source -match '^git\+([^?]+)\?.*#([0-9a-f]{40})$') {
            $url = ($Matches[1] -replace '\.git$', '') + '/tree/' + $Matches[2]
        }
        $parts = @($key, $url, $package.license)
        $licenses = Get-ChildItem (Split-Path -Parent $package.manifest_path) -File |
            Where-Object Name -Match '^(license|licence|copying|notice|third_party_notice|copyright)' |
            Sort-Object Name
        if ($name -eq 'ocs_plugin_api') {
            $parts += 'See LICENSE in this directory.'
        } elseif (!$licenses) {
            throw "Missing third-party license for $key"
        }
        foreach ($file in $licenses) {
            $parts += @('', $file.Name, (Get-Content -LiteralPath $file.FullName -Raw).Trim())
        }
        $entries += $parts -join [Environment]::NewLine
    }
    $sep = [Environment]::NewLine * 2
    $entries -join ($sep + ('-' * 76) + $sep) | Set-Content 'dist/THIRD-PARTY-NOTICES.txt' -Encoding utf8

    & $iscc '/Qp' "/DPluginVersion=$version" "/DFileVersion=$fileVersion" "$PSScriptRoot/OpenSPDS.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup compilation failed' }
    $exe = Get-Item "dist/Open-SPDS-$version-OpenCADStudio-2026.53-x64-Setup.exe"
    foreach ($file in $exe, (Get-Item 'dist/local.spds/spds.dll')) {
        $hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
        $line = "$hash  $($file.Name)"
        if ($file -eq $exe) { $line | Set-Content "$($exe.FullName).sha256" -Encoding ascii }
        $line
    }
} finally {
    Pop-Location
}
