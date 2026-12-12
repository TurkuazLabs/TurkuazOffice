# Dosya Yolu: REPO_ROOT/tools/run-writer-windows-ui-smoke.ps1
# Amac: Staged Windows Writer EXE uzerinde native UI Automation kabul testi.
# Modul - FileType: Test - PowerShell
# Version: 0.2.0
# Aciklama: Hosted CI, izole state, native UIA ve kullanici klavye girisi; debug portu yok.
# Bagimli Oldugu Katman: CI -> Desktop View

param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This input test is restricted to disposable GitHub Actions runners.' }
if ([Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') { throw 'STA is required.' }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WriterSmokeWindow {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
}
'@

$timeoutSeconds = 60
$pollMs = 200
$first = 'Türkçe çığ 🙂'
$second = 'İkinci paragraf'
$editorNames = @('Paragraf', 'Paragraph')
$prepareNames = @('Kurtarma kopyasını hazırla', 'Prepare recovery copy')
$recoverNames = @('Kurtar', 'Recover')
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$root = Join-Path ([IO.Path]::GetTempPath()) ('turkuaz-writer-ui-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null

function Wait-Condition([string]$Label, [scriptblock]$Check) {
    $deadline = [DateTime]::UtcNow.AddSeconds($timeoutSeconds)
    $last = $null
    do {
        try {
            $value = & $Check
            if ($value) { return $value }
        } catch {
            $last = $_.Exception.Message
        }
        Start-Sleep -Milliseconds $pollMs
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "$Label timed out. Last transient error: $last"
}

function Start-Writer([string]$Profile) {
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $Exe
    $start.Arguments = '--module=writer'
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['LOCALAPPDATA'] = $root
    $start.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path $root $Profile
    $start.EnvironmentVariables['TURKUAZ_OFFICE_RECOVERY_JOURNAL'] = '1'
    # Enable renderer accessibility, not a remote debugging listener.
    $start.EnvironmentVariables['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = '--force-renderer-accessibility'
    return [Diagnostics.Process]::Start($start)
}

function Get-Window($Process) {
    $Process.Refresh()
    if ($Process.HasExited) { throw "Writer exited: $($Process.ExitCode)" }
    if ($Process.MainWindowHandle -eq [IntPtr]::Zero -or $Process.MainWindowTitle -ne 'Turkuaz Office Writer') {
        return $null
    }
    return [Windows.Automation.AutomationElement]::FromHandle($Process.MainWindowHandle)
}

function Get-Elements($Window, [string[]]$Names, $ControlType) {
    if ($null -eq $Window) { return }
    $condition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, $ControlType)
    foreach ($element in $Window.FindAll([Windows.Automation.TreeScope]::Descendants, $condition)) {
        if ($Names -ccontains $element.Current.Name) { $element }
    }
}

function Get-Editors($Process) {
    Get-Elements (Get-Window $Process) $editorNames ([Windows.Automation.ControlType]::Edit)
}

function Get-EditorText($Element) {
    $pattern = $null
    if ($Element.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$pattern)) {
        $text = ([Windows.Automation.ValuePattern]$pattern).Current.Value
    } elseif ($Element.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern, [ref]$pattern)) {
        $text = ([Windows.Automation.TextPattern]$pattern).DocumentRange.GetText(-1)
    } else {
        throw 'Writer edit control does not expose a readable value or text pattern.'
    }
    # UIA TextPattern may append paragraph terminators; do not trim actual spaces.
    return ([string]$text).TrimEnd([char[]]@([char]13, [char]10))
}

function Get-Revision($Process) {
    $window = Get-Window $Process
    if ($null -eq $window) { return -1 }
    $condition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty,
        [Windows.Automation.ControlType]::Text)
    foreach ($element in $window.FindAll([Windows.Automation.TreeScope]::Descendants, $condition)) {
        if ($element.Current.Name -match '^(?:Revision|Revizyon):\s*(\d+)$') {
            return [long]$Matches[1]
        }
    }
    return -1
}

function Wait-Document($Process, [string[]]$Expected, [long]$After, [string]$Label) {
    $result = Wait-Condition $Label {
        $editors = @(Get-Editors $Process)
        if ($editors.Count -ne $Expected.Count) { return $false }
        for ($index = 0; $index -lt $Expected.Count; $index++) {
            if ((Get-EditorText $editors[$index]) -cne $Expected[$index]) { return $false }
        }
        $revision = Get-Revision $Process
        if ($revision -le $After) { return $false }
        return [pscustomobject]@{ Revision = $revision }
    }
    Write-Host "$Label PASS, revision $($result.Revision)"
    return $result.Revision
}

function Focus-Editor($Process, [int]$Index) {
    $editors = @(Get-Editors $Process)
    if ($Index -ge $editors.Count) { throw 'Expected edit control missing.' }
    $Process.Refresh()
    $null = [WriterSmokeWindow]::SetForegroundWindow($Process.MainWindowHandle)
    $editors[$Index].SetFocus()
    $null = Wait-Condition 'Writer foreground and paragraph focus' {
        [WriterSmokeWindow]::GetForegroundWindow() -eq $Process.MainWindowHandle -and
        $editors[$Index].Current.HasKeyboardFocus
    }
}

function Send-WriterKeys($Process, [string]$Keys) {
    if ([WriterSmokeWindow]::GetForegroundWindow() -ne $Process.MainWindowHandle) {
        throw 'Writer is not foreground; refusing to send keys.'
    }
    [Windows.Forms.SendKeys]::SendWait($Keys)
}

function Paste-WriterText($Process, [string]$Text) {
    [Windows.Forms.Clipboard]::SetText($Text)
    Send-WriterKeys $Process '^v'
}

function Invoke-RecoveryButton($Process, [string[]]$Names, [switch]$Last) {
    $button = Wait-Condition "Recovery button $($Names[0])" {
        $buttons = @(Get-Elements (Get-Window $Process) $Names ([Windows.Automation.ControlType]::Button) |
            Where-Object { $_.Current.IsEnabled })
        if ($buttons.Count -eq 0) { return $null }
        if ($Last) { return $buttons[-1] }
        return $buttons[0]
    }
    $pattern = $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
    ([Windows.Automation.InvokePattern]$pattern).Invoke()
}

function Stop-Writer($Process) {
    if ($null -eq $Process) { return }
    $Process.Refresh()
    if (-not $Process.HasExited) {
        # Only the process tree launched by this test, never a process-name wildcard.
        & taskkill.exe /PID $Process.Id /T /F | Out-Null
        if ($LASTEXITCODE -ne 0 -and -not $Process.HasExited) { throw 'Test process termination failed.' }
        if (-not $Process.WaitForExit(15000)) { throw 'Test process exit timed out.' }
    }
    $Process.Dispose()
}

$process = $null
try {
    $process = Start-Writer 'webview-first'
    $initial = Wait-Document $process @('') -1 'Blank Writer UIA editor'
    if ($initial -ne 0) { throw "Unexpected initial revision: $initial" }

    Focus-Editor $process 0
    Paste-WriterText $process $first
    $typed = Wait-Document $process @($first) $initial 'Unicode paste'
    Focus-Editor $process 0
    Send-WriterKeys $process '{END}'
    Send-WriterKeys $process '{ENTER}'
    $split = Wait-Document $process @($first, '') $typed 'Enter split'
    Focus-Editor $process 1
    Paste-WriterText $process $second
    $edited = Wait-Document $process @($first, $second) $split 'Second paragraph'
    Focus-Editor $process 1
    Send-WriterKeys $process '^z'
    $undone = Wait-Document $process @($first, '') $edited 'Undo'
    Focus-Editor $process 1
    Send-WriterKeys $process '^y'
    $final = Wait-Document $process @($first, $second) $undone 'Redo'

    $journal = Join-Path $root 'TurkuazLabs/TurkuazOffice/writer-journal-preview'
    $null = Wait-Condition 'Published journal receipt' {
        @(Get-ChildItem -LiteralPath $journal -Directory |
            Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName "journal-$final.head.yml") -PathType Leaf }).Count -eq 1
    }
    Stop-Writer $process
    $process = $null

    $process = Start-Writer 'webview-restart'
    Invoke-RecoveryButton $process $prepareNames
    $null = Wait-Condition 'Prepared journal copy' {
        $buttons = @(Get-Elements (Get-Window $process) $prepareNames ([Windows.Automation.ControlType]::Button))
        $buttons.Count -eq 0 -and @(Get-Elements (Get-Window $process) $recoverNames ([Windows.Automation.ControlType]::Button)).Count -gt 0
    }
    Invoke-RecoveryButton $process $recoverNames -Last
    $restored = Wait-Document $process @($first, $second) ($final - 1) 'Recovered exact paragraphs'
    if ($restored -ne $final) { throw "Recovery revision mismatch: $restored != $final" }
    Write-Host 'PASS: Windows UIA edit, split, undo/redo and journal recovery.'
} finally {
    try { Stop-Writer $process } finally {
        [Windows.Forms.Clipboard]::Clear()
    }
    # Runner owns the disposable state; no recursive deletion.
}
