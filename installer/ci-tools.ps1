#Requires -Version 7.0
# Provision only an ephemeral GitHub-hosted Windows runner.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Only run this script on a GitHub-hosted Windows runner.'
}
$tools = New-Item -ItemType Directory -Path "$env:RUNNER_TEMP/spds-tools"
$feed = New-Item -ItemType Directory -Path "$tools/feed"

function Get-VerifiedTool([string]$Uri, [string]$OutputPath, [string]$Sha256) {
    Invoke-WebRequest -Uri $Uri -OutFile $OutputPath -MaximumRetryCount 3 -RetryIntervalSec 5
    if ((Get-FileHash $OutputPath -Algorithm SHA256).Hash -ne $Sha256) {
        throw "Unexpected SHA-256 for $OutputPath"
    }
}

function Invoke-Setup([string]$Program, [string[]]$Arguments) {
    $process = Start-Process -FilePath $Program -ArgumentList $Arguments -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "$Program failed with code $($process.ExitCode)" }
}

Get-VerifiedTool 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe' "$tools/inno.exe" '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'
Invoke-Setup "$tools/inno.exe" @('/SP-', '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', '/NOICONS', ('/DIR="{0}\inno"' -f $tools))

$nuget = 'https://api.nuget.org/v3-flatcontainer'
Get-VerifiedTool "$nuget/wix/5.0.2/wix.5.0.2.nupkg" "$feed/wix.5.0.2.nupkg" 'f30ef0c74e2a986126539c5780be93ac24e8136eaf723b1937b26272703ae173'
Get-VerifiedTool "$nuget/wixtoolset.ui.wixext/5.0.2/wixtoolset.ui.wixext.5.0.2.nupkg" "$feed/wixtoolset.ui.wixext.5.0.2.nupkg" '5ef2c707614b9f70b6bbadd2d4abcb4124efee215e9b16bfbc80113079a604c7'
'<configuration><packageSources><clear/><add key="local" value="feed"/></packageSources></configuration>' |
    Set-Content "$tools/NuGet.Config"
$env:NUGET_PACKAGES = "$tools/nuget"
dotnet tool install wix --version 5.0.2 --tool-path "$tools/wix" --configfile "$tools/NuGet.Config"
if ($LASTEXITCODE) { throw 'WiX installation failed' }
[IO.Compression.ZipFile]::ExtractToDirectory("$feed/wixtoolset.ui.wixext.5.0.2.nupkg", "$tools/ui")

# Extract the editor as test data only. Do not redistribute it with the plugin.
Get-VerifiedTool 'https://github.com/HakanSeven12/OpenCADStudio/releases/download/v2026.53/OpenCADStudio-v2026.53-windows-x86_64-installer.msi' "$tools/editor.msi" 'f80c73e4dd30fb6cebec3a423a1ed1c5616c7b864b6fefc1fca4e7991ef0d02c'
Invoke-Setup 'msiexec.exe' @('/a', ('"{0}\editor.msi"' -f $tools), '/qn', '/norestart', ('TARGETDIR="{0}\editor"' -f $tools))
$editor = @(Get-ChildItem "$tools/editor" -Filter 'OpenCADStudio.exe' -Recurse -File)
if ($editor.Count -ne 1 -or $editor[0].VersionInfo.FileVersion -notmatch '^2026\.53(\.|$)') {
    throw 'Open CAD Studio 2026.53 not found'
}
"SPDS_OCS_EXE=$($editor[0].FullName)" | Add-Content $env:GITHUB_ENV
