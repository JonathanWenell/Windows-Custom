param([switch]$DebugBuild, [switch]$Test)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $workspacePath = Split-Path -Parent $PSScriptRoot
    $localCargoPath = Join-Path $workspacePath 'work\cargo\bin\cargo.exe'
    if (Test-Path -LiteralPath $localCargoPath) {
        $env:RUSTUP_HOME = Join-Path $workspacePath 'work\rustup'
        $env:CARGO_HOME = Join-Path $workspacePath 'work\cargo'
        $env:CARGO_TARGET_DIR = Join-Path $workspacePath 'work\rust-target'
        $env:RUSTC = Join-Path $env:RUSTUP_HOME 'toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe'
        $cargoPath = $localCargoPath
    } else { $cargoPath = (Get-Command cargo -ErrorAction Stop).Source }
    $localToolset = 'C:\Program Files\Microsoft Visual Studio\18\Insiders\VC\Tools\MSVC\14.52.37025'
    if (Test-Path -LiteralPath $localToolset) {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = Join-Path $localToolset 'bin\Hostx64\x64\link.exe'
        $env:LIB = "$localToolset\lib\x64;C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0\ucrt\x64;C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0\um\x64"
    }
    if ($Test) { & $cargoPath test --locked; if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed.' }; return }
    $buildArgs = @('build','--locked')
    if (!$DebugBuild) { $buildArgs += '--release'; $env:RUSTFLAGS = '-C target-feature=+crt-static' }
    & $cargoPath @buildArgs
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed.' }
    $targetPath = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
    $profileName = if ($DebugBuild) { 'debug' } else { 'release' }
    New-Item -ItemType Directory -Force -Path 'portable-rust' | Out-Null
    Copy-Item -LiteralPath (Join-Path $targetPath "x86_64-pc-windows-msvc\$profileName\notch.exe") -Destination 'portable-rust\Notch.exe' -Force
    Write-Output "Built: $PSScriptRoot\portable-rust\Notch.exe"
} finally { Pop-Location }
