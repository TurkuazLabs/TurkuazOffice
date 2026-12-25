# Dosya Yolu: REPO_ROOT/tools/test-sheet-native-launch.ps1
# Amac: Windows raw release binary gercek pencere launch smoke
# Modul - Test PowerShell
# Version: 0.1.0
# Aciklama: Izole state, exact binary hash, process/window evidence
# Bagimli Oldugu Katman: CI -> Native Desktop

param(
    [Parameter(Mandatory = $true)][string]$Application,
    [Parameter(Mandatory = $true)][string]$Evidence
)

$ErrorActionPreference = 'Stop'
$applicationPath = (Resolve-Path -LiteralPath $Application).Path
New-Item -ItemType Directory -Path $Evidence -Force | Out-Null
$evidencePath = (Resolve-Path -LiteralPath $Evidence).Path
$stateRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("office-sheet-smoke-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stateRoot | Out-Null
$previousLocal = $env:LOCALAPPDATA
$previousWebView = $env:WEBVIEW2_USER_DATA_FOLDER
$process = $null
$report = [ordered]@{
    kind = 'windows-native-window-launch'
    commit = (git rev-parse HEAD).Trim()
    application_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $applicationPath).Hash.ToLowerInvariant()
    window_title = $null
    checks = @()
    status = 'failed'
}
try {
    $env:LOCALAPPDATA = $stateRoot
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $stateRoot 'webview'
    $process = Start-Process -FilePath $applicationPath -ArgumentList @('--module', 'sheet') -PassThru
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    do {
        $process.Refresh()
        if ($process.HasExited) { throw "Office exited before opening Sheet (exit $($process.ExitCode))." }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero -and $process.MainWindowTitle -eq 'Turkuaz Office Sheet') { break }
        Start-Sleep -Milliseconds 250
    } while ([DateTime]::UtcNow -lt $deadline)
    if ($process.MainWindowHandle -eq [IntPtr]::Zero -or $process.MainWindowTitle -ne 'Turkuaz Office Sheet') {
        throw 'Expected native Sheet window was not observed.'
    }
    $report.window_title = $process.MainWindowTitle
    $report.checks += 'native_sheet_window'
    Start-Sleep -Seconds 3
    $process.Refresh()
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) { throw 'Sheet window did not remain alive.' }
    $report.checks += 'process_stays_alive'
    $report.status = 'passed'
} finally {
    try {
        if ($null -ne $process) {
            $process.Refresh()
            if (-not $process.HasExited) {
                Stop-Process -Id $process.Id -Force
                if (-not $process.WaitForExit(10000)) { throw 'Smoke process did not exit.' }
            }
        }
    } finally {
        $env:LOCALAPPDATA = $previousLocal
        $env:WEBVIEW2_USER_DATA_FOLDER = $previousWebView
        $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $evidencePath 'report.json') -Encoding utf8
        Remove-Item -LiteralPath $stateRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
