param([string]$Cache = "$PSScriptRoot/../target/bench", [switch]$Offline, [switch]$Extended)
$ErrorActionPreference = 'Stop'
$benchmarkArgs = @('--cache', $Cache)
if ($Extended) { $benchmarkArgs += '--extended' }
if ($Offline) { $benchmarkArgs += '--offline' }
& cargo run --manifest-path "$PSScriptRoot/../Cargo.toml" --locked --release --example benchmark -- @benchmarkArgs
if ($LASTEXITCODE -ne 0) { throw "Benchmark failed with exit code $LASTEXITCODE" }
