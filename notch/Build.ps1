param([switch]$DebugBuild, [switch]$Test)
& (Join-Path $PSScriptRoot 'Build-Rust.ps1') @PSBoundParameters