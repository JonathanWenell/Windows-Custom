$ErrorActionPreference = 'Stop'
try {
    $candidates = @(
        (Join-Path $PSScriptRoot 'Notch-v0.37.0.exe'),
        (Join-Path $PSScriptRoot 'portable-rust/Notch.exe'),
        (Join-Path $PSScriptRoot 'Notch.exe')
    )
    $executable = $candidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if (!$executable) { throw 'Build Notch with Build-Rust.ps1 first.' }
    $binaryFolder = Split-Path -Parent $executable
    $older = @(Get-Process -Name 'Notch*' -ErrorAction SilentlyContinue | Where-Object {
        $_.Path -and (Split-Path -Parent $_.Path) -eq $binaryFolder -and $_.Path -ne $executable
    })
    foreach ($process in $older) {
        $previousPath = $process.Path
        [void]$process.CloseMainWindow()
        if (!$process.WaitForExit(3000)) {
            $remaining = Get-Process -Id $process.Id -ErrorAction SilentlyContinue
            if ($remaining -and $remaining.Path -eq $previousPath) { Stop-Process -Id $remaining.Id -Force }
        }
    }
    $aliasPath = Join-Path $binaryFolder 'Notch.exe'
    if ($executable -ne $aliasPath) { Copy-Item -LiteralPath $executable -Destination $aliasPath -Force }
    $running = @(Get-Process -Name 'Notch*' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $executable })
    if (!$running.Count) {
        $launched = Start-Process -FilePath $executable -WorkingDirectory $binaryFolder -PassThru -WindowStyle Normal
        if ($launched.WaitForExit(2000)) { throw ('Notch exited during startup (code ' + $launched.ExitCode + ').') }
        $running = @($launched)
    } else {
        # A duplicate launch signals the existing island to reappear.
        Start-Process -FilePath $executable -WorkingDirectory $binaryFolder -WindowStyle Normal
    }
    [IO.File]::WriteAllText((Join-Path $binaryFolder 'launch-verification.txt'),
        ('Notch 0.32.0 launch verified. PID: ' + $running[0].Id + [Environment]::NewLine + 'Executable: ' + $executable + [Environment]::NewLine + 'Previous local builds closed; NotchData preserved.'))
} catch {
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'notch-launch-error.txt'), $_.Exception.Message)
    Add-Type -AssemblyName System.Windows.Forms
    [void][Windows.Forms.MessageBox]::Show($_.Exception.Message, 'Notch could not start')
    exit 1
}
