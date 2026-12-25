param([switch]$SkipTests)

$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    # Hide local user paths in compiler diagnostics embedded in release binaries.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $sysroot = rustc --print sysroot
    if ($LASTEXITCODE) { throw 'rustc is not available' }
    $flags = @(
        "--remap-path-prefix=$([IO.Path]::GetFullPath($cargoHome))=/cargo",
        "--remap-path-prefix=$sysroot=/rust",
        "--remap-path-prefix=$PSScriptRoot=/open-spds"
    )
    if ($oldFlags) { $flags += $oldFlags }
    elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS -split '\s+' }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    cargo build --release --locked --target-dir target
    if ($LASTEXITCODE) { throw 'Build failed' }
    if (!$SkipTests) {
        cargo test --release --locked --target-dir target
        if ($LASTEXITCODE) { throw 'Tests failed' }
    }
    New-Item -ItemType Directory -Force 'dist/local.spds' | Out-Null
    Copy-Item -LiteralPath 'plugin.toml', 'target/release/spds.dll' -Destination 'dist/local.spds'
    Get-FileHash 'dist/local.spds/spds.dll'
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Pop-Location
}
