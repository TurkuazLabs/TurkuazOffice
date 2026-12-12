# Dosya Yolu: REPO_ROOT/tools/run-writer-windows-ui-smoke.ps1
# Amac: Windows hosted CI WebView2 testini standard kullanici tokeni ile calistirir.
# Modul - FileType: Test - PowerShell
# Version: 0.1.0
# Aciklama: Elevated runner icin sinirli interaktif task; policy veya registry degistirmez.
# Bagimli Oldugu Katman: CI -> Test

param(
    [Parameter(Mandatory)][string]$Exe,
    [string]$WorkerResult,
    [string]$NodeExe
)
$ErrorActionPreference = 'Stop'

function Test-Elevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

$test = Join-Path $PSScriptRoot 'writer-windows-ui-smoke.mjs'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if (-not $NodeExe) { $NodeExe = (Get-Command node.exe -ErrorAction Stop).Source }

if ($WorkerResult) {
    # A task launched with a full administrator token must fail closed.
    $code = 1
    try {
        if (Test-Elevated) { throw 'Limited interactive worker is still elevated.' }
        "Worker elevated: false" | Set-Content -LiteralPath "$WorkerResult.log" -Encoding utf8
        & $NodeExe $test $Exe *>> "$WorkerResult.log"
        $code = $LASTEXITCODE
    } catch {
        $_ | Out-String | Add-Content -LiteralPath "$WorkerResult.log" -Encoding utf8
    } finally {
        Set-Content -LiteralPath "$WorkerResult.done" -Value $code -Encoding ascii
    }
    exit $code
}

if (-not (Test-Elevated)) {
    Write-Host 'Runner already uses a standard user token.'
    & $NodeExe $test $Exe
    exit $LASTEXITCODE
}

if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Elevated task launch is limited to GitHub Actions.' }
$identity = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$taskName = 'TurkuazWriterUi-' + [guid]::NewGuid().ToString('N')
$root = Join-Path ([IO.Path]::GetTempPath()) $taskName
New-Item -ItemType Directory -Path $root | Out-Null
$result = Join-Path $root 'result'
$pwsh = (Get-Command pwsh.exe -ErrorAction Stop).Source
# All arguments are fixed runner-owned absolute paths; no shell interpolation.
$arguments = '-NoProfile -NonInteractive -File "{0}" -Exe "{1}" -WorkerResult "{2}" -NodeExe "{3}"' -f $PSCommandPath, $Exe, $result, $NodeExe
$action = New-ScheduledTaskAction -Execute $pwsh -Argument $arguments -WorkingDirectory $root
$principal = New-ScheduledTaskPrincipal -UserId $identity -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Minutes 8)
$registered = $false
try {
    Register-ScheduledTask -TaskName $taskName -Action $action -Principal $principal -Settings $settings | Out-Null
    $registered = $true
    Start-ScheduledTask -TaskName $taskName
    $deadline = [DateTime]::UtcNow.AddMinutes(7)
    do {
        if (Test-Path -LiteralPath "$result.done" -PathType Leaf) {
            $code = [int](Get-Content -LiteralPath "$result.done" -Raw)
            if (Test-Path -LiteralPath "$result.log") { Get-Content -LiteralPath "$result.log" }
            if ($code -ne 0) { throw "Limited Writer UI worker failed: $code" }
            Write-Host 'PASS: limited Writer UI worker completed.'
            exit 0
        }
        Start-Sleep -Milliseconds 500
    } while ([DateTime]::UtcNow -lt $deadline)
    $info = Get-ScheduledTaskInfo -TaskName $taskName
    if (Test-Path -LiteralPath "$result.log") { Get-Content -LiteralPath "$result.log" }
    throw "Limited interactive worker timed out. LastTaskResult=$($info.LastTaskResult)"
} finally {
    if ($registered) {
        Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
        Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
    }
}
