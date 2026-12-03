param(
    [string]$OutputDirectory,
    [string]$VpkPath,
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$sourceRoot = $PSScriptRoot
$taskRoot = Split-Path -Parent $sourceRoot
$cargoText = Get-Content -LiteralPath (Join-Path $sourceRoot 'Cargo.toml') -Raw
$version = [regex]::Match($cargoText, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (!$version) { throw 'Cargo.toml has no application version.' }
if (!$OutputDirectory) { $OutputDirectory = Join-Path $taskRoot ('outputs/releases/' + $version) }
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (!$VpkPath) {
    $localTool = Join-Path $taskRoot 'work/velopack/vpk.exe'
    if (Test-Path -LiteralPath $localTool) { $VpkPath = $localTool }
    else { $VpkPath = (Get-Command vpk -ErrorAction Stop).Source }
}
if (!$SkipBuild) { & (Join-Path $sourceRoot 'Build-Rust.ps1'); if ($LASTEXITCODE -ne 0) { throw 'Build failed.' } }
$stage = Join-Path $taskRoot ('work/release-stage-' + $version + '-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($stage)
[void][IO.Directory]::CreateDirectory($OutputDirectory)
$packageStage = $stage + '-packages'
Copy-Item -LiteralPath (Join-Path $sourceRoot 'portable-rust/Notch.exe') -Destination (Join-Path $stage 'Notch.exe')
foreach ($name in @('README.txt', 'CHANGELOG.md', 'AI.md', 'Run.cmd', 'Start-Notch.ps1')) {
    Copy-Item -LiteralPath (Join-Path $sourceRoot $name) -Destination (Join-Path $stage $name)
}
# Stage an explicit allowlist. Personal data, credentials and development files never enter a package.
& $VpkPath pack --packId NotchDesktop --packVersion $version --packDir $stage --mainExe Notch.exe `
    --packTitle 'Windows Custom Notch' --channel stable --runtime win-x64 --shortcuts StartMenuRoot `
    --releaseNotes (Join-Path $sourceRoot 'RELEASE-NOTES.md') --delta None --outputDir $packageStage
if ($LASTEXITCODE -ne 0) { throw 'Velopack packaging failed.' }
Get-ChildItem -LiteralPath $packageStage -File | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $OutputDirectory $_.Name) -Force
}
$checksums = Get-ChildItem -LiteralPath $OutputDirectory -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' } |
    Sort-Object Name | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $_.Name }
[IO.File]::WriteAllLines((Join-Path $OutputDirectory 'SHA256SUMS.txt'), [string[]]$checksums)
Write-Output ('Release packages: ' + $OutputDirectory)
