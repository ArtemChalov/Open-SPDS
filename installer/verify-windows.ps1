#Requires -Version 7.0
# Verify file resources, Windows Installer metadata, embedded payload and digests.
$ErrorActionPreference = 'Stop'
$dist = Join-Path (Split-Path -Parent $PSScriptRoot) 'dist'
$manifest = Get-Content "$dist/local.spds/plugin.toml" -Raw
if ($manifest -notmatch '(?m)^version = "(\d+\.\d+\.\d+)(?:-rc\.(\d+))?"') {
    throw 'Missing plugin version'
}
$base = $Matches[1]
$rc = $Matches[2]
$version = if ($rc) { "$base-rc.$rc" } else { $base }
$fileVersion = $base + '.' + ($rc ?? '0')
$stem = "$dist/Open-SPDS-$version-OpenCADStudio-2026.53-x64"
$dll = Get-Item "$dist/local.spds/spds.dll"
$exe = Get-Item "$stem-Setup.exe"
$msi = Get-Item "$stem.msi"

foreach ($file in $dll, $exe) {
    $info = $file.VersionInfo
    $fixed = ($info.ProductMajorPart, $info.ProductMinorPart, $info.ProductBuildPart, $info.ProductPrivatePart) -join '.'
    if ($info.ProductName.Trim() -cne 'Open SPDS' -or $info.CompanyName.Trim() -cne 'ArtemChalov' -or
        $info.ProductVersion.Trim() -cne $version -or $info.FileVersion.Trim() -cne $fileVersion -or
        $fixed -ne $fileVersion) {
        throw "Unexpected metadata for $file"
    }
    "$($file.Name)  $version  $fixed"
}
if ($dll.VersionInfo.OriginalFilename -cne 'spds.dll' -or $dll.VersionInfo.IsPreRelease -ne [bool]$rc) {
    throw 'Invalid DLL filename or prerelease flag'
}
$engine = New-Object -ComObject WindowsInstaller.Installer
$db = $engine.OpenDatabase($msi.FullName, 0)
$view = $db.OpenView('SELECT * FROM Property')
$view.Execute()
$props = @{}
while ($row = $view.Fetch()) { $props[$row.StringData(1)] = $row.StringData(2) }
$view.Close()
if ($props.ProductName -cne 'Open SPDS' -or $props.ProductVersion -ne $fileVersion -or
    $props.Manufacturer -cne 'ArtemChalov') {
    throw "Invalid MSI metadata: $($props.ProductName) $($props.ProductVersion)"
}
"$($msi.Name)  $($props.ProductName)  $($props.ProductVersion)"
foreach ($file in $exe, $msi) {
    $hash = (Get-FileHash $file).Hash.ToLowerInvariant()
    if ((Get-Content "$($file.FullName).sha256" -Raw).Trim() -cne "$hash  $($file.Name)") {
        throw "Invalid SHA-256 for $file"
    }
}
$hash = (Get-FileHash $dll).Hash.ToLowerInvariant()
"$hash  spds.dll" | Set-Content "$dll.sha256" -Encoding ascii

# An administrative image extracts the MSI without registering a product or changing a user profile.
$temp = Join-Path ([IO.Path]::GetTempPath()) ("OpenSPDS-image-" + [guid]::NewGuid())
$arguments = '/a "{0}" /qn /norestart TARGETDIR="{1}"' -f $msi.FullName, $temp
$process = Start-Process msiexec.exe -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode) { throw "MSI administrative image failed with $($process.ExitCode)" }
foreach ($name in 'spds.dll', 'plugin.toml') {
    $found = @(Get-ChildItem -LiteralPath $temp -Filter $name -Recurse -File)
    if ($found.Count -ne 1 -or (Get-FileHash $found[0]).Hash -ne (Get-FileHash "$dist/local.spds/$name").Hash) {
        throw "MSI contents differ for $name"
    }
}
'MSI payload and checksums OK'
