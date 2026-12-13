# Dosya Yolu: REPO_ROOT/tools/run-writer-windows-ui-smoke.ps1
# Amac: Staged Windows Writer EXE uzerinde native UI Automation kabul testi.
# Modul - FileType: Test - PowerShell
# Version: 0.2.3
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
using System.Collections.Generic;
public static class WriterSmokeWindow {
    private delegate bool EnumProc(IntPtr hwnd, IntPtr param);
    [DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr hwnd, EnumProc callback, IntPtr param);
    public static IntPtr[] ChildHandles(IntPtr parent) {
        var handles = new List<IntPtr>();
        EnumChildWindows(parent, (hwnd, param) => {
            if (handles.Count >= 64) return false;
            handles.Add(hwnd);
            return true;
        }, IntPtr.Zero);
        return handles.ToArray();
    }
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint processId);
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

# A WebView2 provider can be attached to a native child HWND.
# Search one scope at a time so duplicate paragraph providers cannot
# inflate the document count.
function Get-WriterScopes($Process) {
    $main = Get-Window $Process
    if ($null -eq $main) { return }
    $main
    foreach ($handle in [WriterSmokeWindow]::ChildHandles($Process.MainWindowHandle)) {
        try {
            $element = [Windows.Automation.AutomationElement]::FromHandle($handle)
            if ($null -ne $element) { $element }
        } catch [Windows.Automation.ElementNotAvailableException] {
            # A transient child may disappear during startup.
        }
    }
}

function Get-Editors($Process) {
    foreach ($scope in Get-WriterScopes $Process) {
        $editors = @(Get-Elements $scope $editorNames ([Windows.Automation.ControlType]::Edit))
        if ($editors.Count -gt 0) {
            $editors
            return
        }
    }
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

# @dev-id TO-WRITER-WINDOW-003
# Only a complete label/colon/number sequence within the statusbar counts.
# Chromium exposes these either as one, two or three distinct text nodes.
function Read-RevisionText([string[]]$Names) {
    $revisions = [System.Collections.Generic.List[long]]::new()
    for ($index = 0; $index -lt $Names.Count; $index++) {
        $name = $Names[$index].Trim()
        $value = $null
        if ($name -cmatch '^(?:Revision|Revizyon)\s*:\s*(\d+)$') {
            $value = $Matches[1]
        } elseif ($name -cmatch '^(?:Revision|Revizyon)\s*:$' -and
            $index + 1 -lt $Names.Count -and $Names[$index + 1] -match '^\s*(\d+)\s*$') {
            $value = $Matches[1]
        } elseif ($name -cmatch '^(?:Revision|Revizyon)$' -and
            $index + 2 -lt $Names.Count -and $Names[$index + 1] -match '^\s*:\s*$' -and
            $Names[$index + 2] -match '^\s*(\d+)\s*$') {
            $value = $Matches[1]
        }
        if ($null -ne $value) {
            [long]$revision = 0
            if (-not [long]::TryParse($value, [ref]$revision)) { return -1 }
            $revisions.Add($revision)
        }
    }
    if ($revisions.Count -ne 1) { return -1 }
    return $revisions[0]
}

function Test-RevisionText {
    $cases = @(
        @{ Names = @('Paragraf', ': ', '1', 'Revizyon', ': ', '0', 'Dil'); Expected = 0 },
        @{ Names = @('Paragraphs: 2', 'Revision', ':', '123'); Expected = 123 },
        @{ Names = @('Revizyon: ', '9'); Expected = 9 },
        @{ Names = @('Revision: 7'); Expected = 7 },
        @{ Names = @('Kurtarma Revizyonu', ': ', '5', 'Paragraf', ': ', '1'); Expected = -1 },
        @{ Names = @('Revizyon', 'Paragraf', '1'); Expected = -1 },
        @{ Names = @('Revizyon', ': ', '-1'); Expected = -1 },
        @{ Names = @('Revision: 1', 'Revizyon', ':', '2'); Expected = -1 },
        @{ Names = @('Revision: 9223372036854775808'); Expected = -1 }
    )
    foreach ($case in $cases) {
        $actual = Read-RevisionText $case.Names
        if ($actual -ne $case.Expected) {
            throw "Revision parser regression: expected $($case.Expected), got $actual"
        }
    }
    Write-Host "PASS: revision text parser ($($cases.Count) cases)."
}

function Get-Revision($Process) {
    $statusCondition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ClassNameProperty, 'writer-statusbar')
    $textCondition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty,
        [Windows.Automation.ControlType]::Text)
    foreach ($scope in Get-WriterScopes $Process) {
        $bars = $scope.FindAll([Windows.Automation.TreeScope]::Descendants, $statusCondition)
        if ($bars.Count -ne 1) { continue }
        $names = @(
            foreach ($element in $bars[0].FindAll([Windows.Automation.TreeScope]::Descendants, $textCondition)) {
                [string]$element.Current.Name
            }
        )
        $revision = Read-RevisionText $names
        if ($revision -ge 0) { return $revision }
    }
    return -1
}

function Write-WriterDiagnostics($Process) {
    # Only inspect the disposable fixture's own native window and child scopes.
    # Never dump the global desktop or clipboard.
    if ($null -eq $Process) { return }
    try {
        $Process.Refresh()
        Write-Host ("UIA diagnostic: pid={0}; exited={1}; title={2}; hwnd={3}" -f
            $Process.Id, $Process.HasExited, $Process.MainWindowTitle, $Process.MainWindowHandle)
        if ($Process.HasExited) { return }
        $scopeIndex = 0
        $total = 0
        foreach ($scope in Get-WriterScopes $Process) {
            if ($scopeIndex -ge 12 -or $total -ge 240) { break }
            $scopeIndex++
            Write-Host ("UIA scope {0}: class={1}; type={2}" -f
                $scopeIndex, $scope.Current.ClassName, $scope.Current.ControlType.ProgrammaticName)
            $nodes = $scope.FindAll([Windows.Automation.TreeScope]::Descendants,
                [Windows.Automation.Condition]::TrueCondition)
            Write-Host "UIA descendants: $($nodes.Count)"
            foreach ($node in $nodes) {
                if ($total -ge 240) { break }
                $total++
                $info = $node.Current
                $name = ([string]$info.Name) -replace '[\r\n\t]', ' '
                if ($name.Length -gt 160) { $name = $name.Substring(0, 160) }
                Write-Host ("UIA node type={0}; class={1}; id={2}; name={3}; focus={4}" -f
                    $info.ControlType.ProgrammaticName, $info.ClassName, $info.AutomationId, $name,
                    $info.IsKeyboardFocusable)
            }
        }
        $editors = @(Get-Editors $Process)
        Write-Host ("UIA matched editors={0}; revision={1}" -f $editors.Count, (Get-Revision $Process))
        foreach ($editor in $editors | Select-Object -First 8) {
            try {
                Write-Host ("UIA editor text length={0}" -f ([string](Get-EditorText $editor)).Length)
            } catch { Write-Host "UIA editor read error: $($_.Exception.Message)" }
        }
    } catch { Write-Host "UIA diagnostics incomplete: $($_.Exception.Message)" }
}

function Wait-Document($Process, [string[]]$Expected, [long]$After, [string]$Label) {
    $result = Wait-Condition $Label {
        $editors = @(Get-Editors $Process)
        if ($editors.Count -ne $Expected.Count) { return $false }
        for ($index = 0; $index -lt $Expected.Count; $index++) {
            if (([string](Get-EditorText $editors[$index])) -cne $Expected[$index]) { return $false }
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

function Get-RecoveryButtons($Process, [string[]]$Names) {
    foreach ($scope in Get-WriterScopes $Process) {
        $buttons = @(Get-Elements $scope $Names ([Windows.Automation.ControlType]::Button))
        if ($buttons.Count -gt 0) {
            $buttons
            return
        }
    }
}

function Invoke-RecoveryButton($Process, [string[]]$Names, [switch]$Last) {
    $button = Wait-Condition "Recovery button $($Names[0])" {
        $buttons = @(Get-RecoveryButtons $Process $Names |
            Where-Object { $_.Current.IsEnabled })
        if ($buttons.Count -eq 0) { return $null }
        if ($Last) { return $buttons[-1] }
        return $buttons[0]
    }
    $pattern = $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
    ([Windows.Automation.InvokePattern]$pattern).Invoke()
}

# Only the foreground native dialog belonging to the launched Writer process
# is eligible. Do not use global desktop searches or positional keyboard input.
function Get-FileDialog($Process, [IntPtr]$WriterHandle) {
    $handle = [WriterSmokeWindow]::GetForegroundWindow()
    [uint32]$owner = 0
    $null = [WriterSmokeWindow]::GetWindowThreadProcessId($handle, [ref]$owner)
    if ($owner -ne $Process.Id -or $handle -eq $WriterHandle) { return $null }
    $window = [Windows.Automation.AutomationElement]::FromHandle($handle)
    if ($window.Current.ClassName -ne '#32770') { return $null }
    return $window
}

function Submit-FileDialog($Process, [IntPtr]$WriterHandle, [string]$Path, [string[]]$ButtonNames) {
    $dialog = Wait-Condition 'Owned native file dialog' { Get-FileDialog $Process $WriterHandle }
    $editCondition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty,
        [Windows.Automation.ControlType]::Edit)
    $fileName = Wait-Condition 'Native file name input' {
        $matches = @($dialog.FindAll([Windows.Automation.TreeScope]::Descendants, $editCondition) |
            Where-Object {
                $_.Current.IsEnabled -and
                ($_.Current.AutomationId -eq '1001' -or
                    @('File name:', 'File name', 'Dosya adı:', 'Dosya adı') -ccontains $_.Current.Name)
            })
        if ($matches.Count -ne 1) { return $null }
        return $matches[0]
    }
    $value = [Windows.Automation.ValuePattern]$fileName.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    $value.SetValue($Path)
    if ($value.Current.Value -cne $Path) { throw 'Native file name value was not accepted.' }
    $button = Wait-Condition 'Native file dialog confirmation' {
        $matches = @(Get-Elements $dialog $ButtonNames ([Windows.Automation.ControlType]::Button) |
            Where-Object { $_.Current.IsEnabled -and $_.Current.AutomationId -eq '1' })
        if ($matches.Count -ne 1) { return $null }
        return $matches[0]
    }
    $pattern = [Windows.Automation.InvokePattern]$button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
    $pattern.Invoke()
}

function Wait-SavedPath($Process, [string]$Path) {
    $null = Wait-Condition 'Saved state and exact file path' {
        if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
        foreach ($scope in Get-WriterScopes $Process) {
            $condition = [Windows.Automation.PropertyCondition]::new(
                [Windows.Automation.AutomationElement]::ClassNameProperty, 'writer-statusbar')
            $bars = $scope.FindAll([Windows.Automation.TreeScope]::Descendants, $condition)
            if ($bars.Count -ne 1) { continue }
            $saved = @(Get-Elements $bars[0] @('Saved', 'Kaydedildi') ([Windows.Automation.ControlType]::Text))
            $paths = @(Get-Elements $bars[0] @($Path) ([Windows.Automation.ControlType]::Text))
            if ($saved.Count -eq 1 -and $paths.Count -eq 1) { return $true }
        }
        return $false
    }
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
    Test-RevisionText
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
        $buttons = @(Get-RecoveryButtons $process $prepareNames)
        $buttons.Count -eq 0 -and @(Get-RecoveryButtons $process $recoverNames).Count -gt 0
    }
    Invoke-RecoveryButton $process $recoverNames -Last
    $restored = Wait-Document $process @($first, $second) ($final - 1) 'Recovered exact paragraphs'
    if ($restored -ne $final) { throw "Recovery revision mismatch: $restored != $final" }
    Write-Host 'PASS: Windows UIA edit, split, undo/redo and journal recovery.'

    # Save the recovered copy through the existing native dialog. The file
    # never existed before this test and remains inside the disposable root.
    $savedPath = Join-Path $root 'writer-roundtrip.tko'
    if (Test-Path -LiteralPath $savedPath) { throw 'Unexpected preexisting test document.' }
    Focus-Editor $process 1
    $writerHandle = $process.MainWindowHandle
    Send-WriterKeys $process '^s'
    Submit-FileDialog $process $writerHandle $savedPath @('Save', 'Kaydet')
    Wait-SavedPath $process $savedPath
    $hash = (Get-FileHash -LiteralPath $savedPath -Algorithm SHA256).Hash
    if ((Get-Item -LiteralPath $savedPath).Length -eq 0) { throw 'Saved document is empty.' }

    # Require a genuinely different blank document before using Open. A
    # no-op Open cannot pass by observing the previously displayed content.
    Focus-Editor $process 1
    Send-WriterKeys $process '^n'
    $blank = Wait-Document $process @('') -1 'New blank document'
    if ($blank -ne 0) { throw 'New document revision is not zero.' }
    Focus-Editor $process 0
    $writerHandle = $process.MainWindowHandle
    Send-WriterKeys $process '^o'
    Submit-FileDialog $process $writerHandle $savedPath @('Open', 'Aç', 'Ac')
    $opened = Wait-Document $process @($first, $second) ($final - 1) 'Opened exact saved paragraphs'
    if ($opened -ne $final) { throw "Opened revision mismatch: $opened != $final" }
    Wait-SavedPath $process $savedPath
    if ((Get-FileHash -LiteralPath $savedPath -Algorithm SHA256).Hash -ne $hash) {
        throw 'Open modified the saved package.'
    }
    Write-Host 'PASS: recovered document Save, New, Open and unchanged TKO SHA256.'
} catch {
    Write-WriterDiagnostics $process
    throw
} finally {
    try { Stop-Writer $process } finally {
        [Windows.Forms.Clipboard]::Clear()
    }
    # Runner owns the disposable state; no recursive deletion.
}
