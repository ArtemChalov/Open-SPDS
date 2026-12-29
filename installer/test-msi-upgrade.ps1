#Requires -Version 7.0
# This test registers real products. Never run it on a developer workstation.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:SPDS_RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or (Test-Path 'HKCU:\Software\OpenSPDS\Installer')) {
    throw 'MSI upgrade test requires a clean GitHub-hosted Windows runner'
}
$work = New-Item -ItemType Directory -Path "$env:RUNNER_TEMP\SPDS upgrade"
$root = Join-Path $work 'plugins'
$editor = Split-Path -Parent $env:SPDS_OCS_EXE
$dist = Join-Path (Split-Path -Parent $PSScriptRoot) 'dist'
$old = 'Open-SPDS-0.9.3-rc.3-OpenCADStudio-2026.53-x64.msi'
$msi = @(Get-ChildItem "$dist/Open-SPDS-*-x64.msi")
if ($msi.Count -ne 1) { throw 'Expected one new MSI' }
[xml]$source = Get-Content "$PSScriptRoot/msi/OpenSPDS.wxs" -Raw
$current = '{' + $source.Wix.Package.ProductCode + '}'
$previous = '{8DC1AB0C-9BDC-4BE1-A3BD-63EE45590365}'
$engine = New-Object -ComObject WindowsInstaller.Installer
if ($current -eq $previous -or $engine.ProductState($previous) -ne -1 -or $engine.ProductState($current) -ne -1) {
    throw 'Expected two distinct, unregistered product codes'
}

function Invoke-MsiTest([string]$step, [string]$options) {
    $log = Join-Path $work "$step.log"
    $arguments = "$options /qn /norestart /L*v " + ('"{0}"' -f $log)
    $proc = Start-Process msiexec.exe -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
    if ($proc.ExitCode) {
        Select-String -Path $log -Pattern 'Return value 3' -Context 6,0
        throw "$step failed with $($proc.ExitCode)"
    }
}

Invoke-WebRequest "https://github.com/ArtemChalov/Open-SPDS/releases/download/v0.9.3-rc.3/$old" -OutFile "$work\$old" -MaximumRetryCount 3
if ((Get-FileHash "$work\$old").Hash -ne '0b5e4350e7e4b723733c0c49ffa5a2cc8f570b160cf44117cb8280616b3f4128') {
    throw 'Unexpected previous MSI digest'
}
Invoke-MsiTest 'previous' ('/i "{0}\{1}" OCS_EDITOR_DIR="{2}" OCS_PLUGINS_DIR="{3}"' -f $work, $old, $editor, $root)
if ($engine.ProductState($previous) -ne 5 -or
    (Get-Content "$root/local.spds/plugin.toml" -Raw) -notmatch '(?m)^version = "0\.9\.3-rc\.3"') {
    throw 'Previous MSI did not install'
}
$fonts = "$env:APPDATA/OpenCADStudio/fonts"
$previousFonts = foreach ($name in 'OpenSPDSTypeB-Regular.ttf', 'OpenSPDSTypeB-Italic.ttf') {
    Get-FileHash -LiteralPath "$fonts/$name" -ErrorAction Stop
}
$markers = "$root/local.spds/user.txt", "$root/plugin.lock.json"
Set-Content -LiteralPath $markers -Value 'keep'
# Omit OCS_PLUGINS_DIR to verify that the previous profile is remembered.
Invoke-MsiTest 'upgrade' ('/i "{0}" OCS_EDITOR_DIR="{1}"' -f $msi[0].FullName, $editor)
if ($engine.ProductState($previous) -ne -1 -or $engine.ProductState($current) -ne 5) {
    throw 'MSI did not replace the previous product'
}
foreach ($font in $previousFonts) {
    if ((Get-FileHash -LiteralPath $font.Path).Hash -ne $font.Hash) {
        throw "Changed previous font: $($font.Path)"
    }
}
foreach ($file in Get-ChildItem "$PSScriptRoot/../assets/fonts/GOSTTypeB-oSPDS-*") {
    if ((Get-FileHash "$fonts/$($file.Name)").Hash -ne (Get-FileHash $file).Hash) {
        throw "Unexpected font after upgrade: $file"
    }
}
foreach ($name in 'plugin.toml', 'spds.dll') {
    if ((Get-FileHash "$root/local.spds/$name").Hash -ne (Get-FileHash "$dist/local.spds/$name").Hash) {
        throw "Unexpected file after upgrade: $name"
    }
}
foreach ($marker in $markers) {
    if ((Get-Content -LiteralPath $marker) -cne 'keep') { throw "Changed $marker" }
}
Invoke-MsiTest 'uninstall' "/x $current"
if (!(Test-Path "$fonts/GOSTTypeB-oSPDS-Regular.ttf")) { throw 'Removed font used in drawings' }
if ($engine.ProductState($current) -ne -1 -or (Test-Path "$root/local.spds/spds.dll") -or
    (Test-Path "$root/local.spds/plugin.toml")) { throw 'MSI uninstall failed' }
foreach ($marker in $markers) {
    if ((Get-Content -LiteralPath $marker) -cne 'keep') { throw "Removed $marker" }
}
'MSI upgrade from 0.9.3 RC3, file integrity and uninstall OK'
