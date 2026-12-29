#Requires -Version 7.0
param(
    [string]$Compiler = 'ISCC.exe',
    [switch]$Msi,
    [string]$Wix = 'wix.exe',
    [string]$WixUI
)

$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if ($Msi) {
        $wixTool = (Get-Command $Wix -CommandType Application).Source
        $ui = (Resolve-Path -LiteralPath $WixUI).Path
    } else {
        $iscc = (Get-Command $Compiler -CommandType Application).Source
    }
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
    $sourceRef = if ($env:GITHUB_SHA -match '^[0-9a-f]{40}$') { $env:GITHUB_SHA } else { "v$version" }
    $entries = @(
        "Open SPDS $version for Windows x64. Dependency notices including build tools."
        "Source and Cargo.lock at https://github.com/ArtemChalov/Open-SPDS/tree/$sourceRef"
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

    if ($Msi) {
        # The ProductCode identifies this specific version. Keep UpgradeCode on future releases.
        if ($version -ne '0.9.4-rc.3') { throw 'Update MSI ProductCode, version and compatibility checks first' }
        $work = New-Item -ItemType Directory -Force -Path 'target/msi'
        $repo = (Get-Location).Path
        $artifact = "$repo/dist/Open-SPDS-$version-OpenCADStudio-2026.53-x64.msi"
        Push-Location $work.FullName
        try {
            python "$PSScriptRoot/msi/documents.py" $repo
            if ($LASTEXITCODE) { throw 'MSI documentation failed' }
            & $wixTool build -arch x64 -culture ru-RU -ext $ui -b $repo -i $work.FullName `
                -d "SupportDir=$($work.FullName)" -pdbtype none -o $artifact "$PSScriptRoot/msi/OpenSPDS.wxs"
            if ($LASTEXITCODE) { throw 'WiX compilation failed' }
        } finally {
            Pop-Location
        }
    } else {
        & $iscc '/Qp' "/DPluginVersion=$version" "/DFileVersion=$fileVersion" "$PSScriptRoot/OpenSPDS.iss"
        if ($LASTEXITCODE) { throw 'Inno Setup compilation failed' }
        $artifact = "dist/Open-SPDS-$version-OpenCADStudio-2026.53-x64-Setup.exe"
    }
    $setup = Get-Item $artifact
    foreach ($file in $setup, (Get-Item 'dist/local.spds/spds.dll')) {
        $hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
        $line = "$hash  $($file.Name)"
        if ($file -eq $setup) { $line | Set-Content "$($setup.FullName).sha256" -Encoding ascii }
        $line
    }
} finally {
    Pop-Location
}
