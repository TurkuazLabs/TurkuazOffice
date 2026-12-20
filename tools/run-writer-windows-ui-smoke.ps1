# Dosya Yolu: REPO_ROOT/tools/run-writer-windows-ui-smoke.ps1
# Amac: Staged Windows Writer EXE uzerinde native UI Automation kabul testi.
# Modul - FileType: Test - PowerShell
# Version: 0.13.3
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
using System.Text;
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
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder name, int size);
    [DllImport("user32.dll")] private static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll")] private static extern bool IsChild(IntPtr parent, IntPtr child);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] private static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, UIntPtr wParam,
        string lParam, uint flags, uint timeout, out UIntPtr result);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, UIntPtr wParam,
        StringBuilder lParam, uint flags, uint timeout, out UIntPtr result);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool PostMessage(IntPtr hwnd, uint message, UIntPtr wParam, IntPtr lParam);

    private const int SaveFileNameId = 1001;
    private const int OpenFileNameId = 1148;
    private const int ConfirmId = 1;
    private const int CancelId = 2;
    private const uint WmSetText = 0x000C;
    private const uint WmGetText = 0x000D;
    private const uint BmClick = 0x00F5;
    // Commctrl.h TASKDIALOG_MESSAGES; exact IDs observed in CI job 151248242018.
    private const uint TdmClickButton = 0x0400 + 102;
    private const int CloseSaveId = 1004;
    private const int CloseDiscardId = 1008;
    private const int CloseCancelId = 1001;
    private const uint AbortIfHung = 0x0002;
    private const uint MessageTimeoutMs = 3000;
    private const int MaxPathChars = 32768;

    private static string ClassName(IntPtr hwnd) {
        var name = new StringBuilder(256);
        GetClassName(hwnd, name, name.Capacity);
        return name.ToString();
    }
    private static bool IsOwnedDialog(IntPtr dialog, uint pid) {
        uint owner;
        GetWindowThreadProcessId(dialog, out owner);
        return dialog != IntPtr.Zero && dialog == GetForegroundWindow() &&
            owner == pid && ClassName(dialog) == "#32770";
    }
    private static bool MatchesControl(IntPtr dialog, IntPtr control, uint pid, string className, int id) {
        uint owner;
        GetWindowThreadProcessId(control, out owner);
        return owner == pid && IsChild(dialog, control) && IsWindowVisible(control) &&
            IsWindowEnabled(control) && GetDlgCtrlID(control) == id && ClassName(control) == className;
    }
    private static IntPtr FindControl(IntPtr dialog, uint pid, string className, int id) {
        if (!IsOwnedDialog(dialog, pid)) return IntPtr.Zero;
        var matches = new List<IntPtr>();
        EnumChildWindows(dialog, (hwnd, param) => {
            if (MatchesControl(dialog, hwnd, pid, className, id)) matches.Add(hwnd);
            return matches.Count < 2;
        }, IntPtr.Zero);
        return matches.Count == 1 ? matches[0] : IntPtr.Zero;
    }
    public static IntPtr FileNameControl(IntPtr dialog, uint pid, bool opening) {
        return FindControl(dialog, pid, "Edit", opening ? OpenFileNameId : SaveFileNameId);
    }
    public static IntPtr ConfirmControl(IntPtr dialog, uint pid) {
        return FindControl(dialog, pid, "Button", ConfirmId);
    }
    public static void SetFileName(IntPtr dialog, uint pid, IntPtr control, string path, bool opening) {
        if (!IsOwnedDialog(dialog, pid) || FileNameControl(dialog, pid, opening) != control ||
            control == IntPtr.Zero || String.IsNullOrEmpty(path) || path.Length >= MaxPathChars) {
            throw new InvalidOperationException("File name control identity changed.");
        }
        UIntPtr result;
        if (SendMessageTimeout(control, WmSetText, UIntPtr.Zero, path,
            AbortIfHung, MessageTimeoutMs, out result) == IntPtr.Zero || result == UIntPtr.Zero) {
            throw new InvalidOperationException("Native file name write failed.");
        }
        var text = new StringBuilder(MaxPathChars);
        if (SendMessageTimeout(control, WmGetText, new UIntPtr((uint)text.Capacity), text,
            AbortIfHung, MessageTimeoutMs, out result) == IntPtr.Zero ||
            !String.Equals(text.ToString(), path, StringComparison.Ordinal)) {
            throw new InvalidOperationException("Native file name readback differs.");
        }
    }
    // TaskDialog command buttons can appear as UIA Pane / CCPushButton.
    // Use its documented button message only after exact UIA identity checks.
    // https://learn.microsoft.com/en-us/windows/win32/controls/tdm-click-button
    public static void ClickCloseTaskDialog(IntPtr dialog, uint pid, int id) {
        if (!IsOwnedDialog(dialog, pid) ||
            (id != CloseSaveId && id != CloseDiscardId && id != CloseCancelId)) {
            throw new InvalidOperationException("Close task dialog identity changed.");
        }
        if (!PostMessage(dialog, TdmClickButton, new UIntPtr((uint)id), IntPtr.Zero)) {
            throw new InvalidOperationException("Close task dialog click failed.");
        }
    }
    public static IntPtr CancelControl(IntPtr dialog, uint pid) {
        return FindControl(dialog, pid, "Button", CancelId);
    }
    public static void CancelFileDialog(IntPtr dialog, uint pid, IntPtr control) {
        if (!IsOwnedDialog(dialog, pid) || CancelControl(dialog, pid) != control || control == IntPtr.Zero) {
            throw new InvalidOperationException("Native cancel control identity changed.");
        }
        if (!PostMessage(control, BmClick, UIntPtr.Zero, IntPtr.Zero)) {
            throw new InvalidOperationException("Native cancel click failed.");
        }
    }
    public static void ConfirmFileDialog(IntPtr dialog, uint pid, IntPtr control) {
        if (!IsOwnedDialog(dialog, pid) || ConfirmControl(dialog, pid) != control || control == IntPtr.Zero) {
            throw new InvalidOperationException("Native confirmation control identity changed.");
        }
        if (!PostMessage(control, BmClick, UIntPtr.Zero, IntPtr.Zero)) {
            throw new InvalidOperationException("Native confirmation click failed.");
        }
    }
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

function Start-Writer([string]$Profile, [string]$StateRoot = $root, [switch]$WithoutJournal, [string]$StartupFile = '') {
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $Exe
    if ($StartupFile -ne '') {
        if (-not [IO.Path]::IsPathRooted($StartupFile) -or
            -not (Test-Path -LiteralPath $StartupFile -PathType Leaf) -or
            [IO.Path]::GetExtension($StartupFile) -ine '.tko' -or
            $StartupFile.Contains('"')) {
            throw 'Unexpected startup document path.'
        }
        # No --module: exercise the exact native file-association argv contract.
        $start.Arguments = '"' + $StartupFile + '"'
    } else {
        $start.Arguments = '--module=writer'
    }
    $start.WorkingDirectory = $StateRoot
    $start.UseShellExecute = $false
    $start.EnvironmentVariables['LOCALAPPDATA'] = $StateRoot
    $start.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path $StateRoot $Profile
    if ($WithoutJournal) {
        $start.EnvironmentVariables.Remove('TURKUAZ_OFFICE_RECOVERY_JOURNAL')
    } else {
        $start.EnvironmentVariables['TURKUAZ_OFFICE_RECOVERY_JOURNAL'] = '1'
    }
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
function Read-RevisionText([string[]]$Names, [string[]]$Labels = @('Revision', 'Revizyon')) {
    $labelPattern = '(?:' + (($Labels | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')'
    $revisions = [System.Collections.Generic.List[long]]::new()
    for ($index = 0; $index -lt $Names.Count; $index++) {
        $name = $Names[$index].Trim()
        $value = $null
        if ($name -cmatch ("^" + $labelPattern + '\s*:\s*(\d+)$')) {
            $value = $Matches[1]
        } elseif ($name -cmatch ("^" + $labelPattern + '\s*:$') -and
            $index + 1 -lt $Names.Count -and $Names[$index + 1] -match '^\s*(\d+)\s*$') {
            $value = $Matches[1]
        } elseif ($name -cmatch ("^" + $labelPattern + '$') -and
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
    $recoveryLabels = @('Recovery snapshot ready', 'Kurtarma snapshoti hazir')
    $recoveryCases = @(
        @{ Names = @('Kurtarma snapshoti hazir', ': ', '14', 'Revizyon', ': ', '15'); Expected = 14 },
        @{ Names = @('Recovery snapshot ready: 8', 'Revision: 9'); Expected = 8 },
        @{ Names = @('Recovery snapshot ready: ', '3'); Expected = 3 },
        @{ Names = @('Revision: 8', 'Recovery snapshot could not be written'); Expected = -1 }
    )
    foreach ($case in $recoveryCases) {
        if ((Read-RevisionText $case.Names $recoveryLabels) -ne $case.Expected) {
            throw 'Ordinary recovery revision parser regression.'
        }
    }
    Write-Host "PASS: ordinary recovery revision parser ($($recoveryCases.Count) cases)."
}

function Get-Revision($Process, [string[]]$Labels = @('Revision', 'Revizyon')) {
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
        $revision = Read-RevisionText $names $Labels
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

# The visible text may finish before the last asynchronous mutation is
# acknowledged. Require exact text and matching current/snapshot revision,
# with a quiet observation window, not equality to an intermediate revision.
function Wait-OrdinarySnapshot($Process, [string[]]$Expected, [long]$Minimum, [string]$Label) {
    $labels = @('Recovery snapshot ready', 'Kurtarma snapshoti hazir')
    $stable = [pscustomobject]@{ Revision = [long]-1; Since = [DateTime]::MinValue }
    $result = Wait-Condition $Label {
        $revision = Get-Revision $Process
        $snapshot = Get-Revision $Process $labels
        $editors = @(Get-Editors $Process)
        $matches = $editors.Count -eq $Expected.Count
        if ($matches) {
            for ($index = 0; $index -lt $Expected.Count; $index++) {
                if (([string](Get-EditorText $editors[$index])) -cne $Expected[$index]) {
                    $matches = $false
                    break
                }
            }
        }
        if (-not $matches -or $revision -lt $Minimum -or $snapshot -ne $revision -or
            (Get-Revision $Process) -ne $revision) {
            $stable.Revision = -1
            return $false
        }
        if ($stable.Revision -ne $revision) {
            $stable.Revision = $revision
            $stable.Since = [DateTime]::UtcNow
            return $false
        }
        if (([DateTime]::UtcNow - $stable.Since).TotalMilliseconds -lt 750) { return $false }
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

# Wait for exact editor text and revision to settle before sending the next
# history command. The renderer may still be restoring selection after undo.
# Never retry the history keystroke: a duplicate could undo/redo extra edits.
function Wait-HistoryReady($Process, [int]$Index, [string[]]$Expected, [long]$Revision, [string]$Context = 'History') {
    $stable = [pscustomobject]@{ Since = [DateTime]::MinValue }
    $null = Wait-Condition "$Context acknowledgement and exact focused paragraph" {
        $editors = @(Get-Editors $Process)
        $matches = $editors.Count -eq $Expected.Count -and $Index -lt $editors.Count
        if ($matches) {
            for ($i = 0; $i -lt $Expected.Count; $i++) {
                if (([string](Get-EditorText $editors[$i])) -cne $Expected[$i]) { $matches = $false; break }
            }
        }
        if ($matches -and (Get-Revision $Process) -eq $Revision -and
            [WriterSmokeWindow]::GetForegroundWindow() -eq $Process.MainWindowHandle) {
            $focused = [Windows.Automation.AutomationElement]::FocusedElement
            if ($null -ne $focused -and [Windows.Automation.Automation]::Compare($focused, $editors[$Index])) {
                if ($stable.Since -eq [DateTime]::MinValue) {
                    $stable.Since = [DateTime]::UtcNow
                }
                if (([DateTime]::UtcNow - $stable.Since).TotalMilliseconds -ge 600) { return $true }
            } else {
                $stable.Since = [DateTime]::MinValue
            }
        } else {
            $stable.Since = [DateTime]::MinValue
        }
        return $false
    }
    Write-Host "$Context input readiness PASS, revision $Revision, paragraph $Index."
}

function Send-WriterKeys($Process, [string]$Keys) {
    if ([WriterSmokeWindow]::GetForegroundWindow() -ne $Process.MainWindowHandle) {
        throw 'Writer is not foreground; refusing to send keys.'
    }
    [Windows.Forms.SendKeys]::SendWait($Keys)
}

# Use the real ribbon's accessible menu groups, not DOM injection.
# The runner exposes each closed menu as a writer-menu group containing
# only its summary button; open groups expose visible command buttons.
function Get-MenuGroups($Process) {
    $condition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ClassNameProperty, 'writer-menu')
    foreach ($scope in Get-WriterScopes $Process) {
        $groups = $scope.FindAll([Windows.Automation.TreeScope]::Descendants, $condition)
        if ($groups.Count -gt 0) {
            foreach ($group in $groups) { $group }
            return
        }
    }
}

function Read-MenuStates($Process) {
    $names = @('Dosya', 'File', 'Duzenle', 'Edit', 'Gorunum', 'View', 'Bicim', 'Format')
    $condition = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty,
        [Windows.Automation.ControlType]::Button)
    foreach ($group in Get-MenuGroups $Process) {
        $buttons = @($group.FindAll([Windows.Automation.TreeScope]::Descendants, $condition))
        $summaries = @($buttons | Where-Object { $names -ccontains $_.Current.Name })
        if ($summaries.Count -ne 1) { throw 'Menu summary identity is ambiguous.' }
        $summary = $summaries[0]
        $allCommands = @($buttons | Where-Object { $names -cnotcontains $_.Current.Name })
        $commands = @($allCommands | Where-Object { -not $_.Current.IsOffscreen })
        [pscustomobject]@{
            Name = $summary.Current.Name
            Summary = $summary
            Open = $commands.Count -gt 0
            VisibleCommands = $commands.Count
            TotalCommands = $allCommands.Count
        }
    }
}

function Wait-MenuState($Process, [string[]]$ExpectedNames) {
    $expected = if ($ExpectedNames.Count -eq 0) { '<none>' } else { $ExpectedNames -join '/' }
    $observed = @{ State = '<not yet read>' }
    try {
        $null = Wait-Condition "Exact open menu state (expected: $expected)" {
            $states = @(Read-MenuStates $Process)
            $observed.State = "groups=$($states.Count); " + (($states | ForEach-Object {
                "$($_.Name):visible=$($_.VisibleCommands)/total=$($_.TotalCommands)"
            }) -join '; ')
            if ($states.Count -ne 4) { return $false }
            $open = @($states | Where-Object { $_.Open })
            if ($ExpectedNames.Count -eq 0) { return $open.Count -eq 0 }
            return $open.Count -eq 1 -and $ExpectedNames -ccontains $open[0].Name
        }
    } catch {
        Write-Host "Writer menu state FAIL: expected=$expected; $($observed.State)"
        throw
    }
    Write-Host "Writer menu state PASS: expected=$expected; $($observed.State)"
}

function Toggle-WriterMenu($Process, [string[]]$Names) {
    $summary = Wait-Condition "Writer menu $($Names[0])" {
        $matches = @(Read-MenuStates $Process | Where-Object { $Names -ccontains $_.Name })
        if ($matches.Count -ne 1) { return $null }
        return $matches[0].Summary
    }
    $Process.Refresh()
    $null = [WriterSmokeWindow]::SetForegroundWindow($Process.MainWindowHandle)
    $summary.SetFocus()
    $null = Wait-Condition 'Writer menu keyboard focus' {
        [WriterSmokeWindow]::GetForegroundWindow() -eq $Process.MainWindowHandle -and
        $summary.Current.HasKeyboardFocus
    }
    Send-WriterKeys $Process '{ENTER}'
}

function Test-WriterMenuExclusivity($Process) {
    $menus = @(
        @{ Names = @('Dosya', 'File') },
        @{ Names = @('Duzenle', 'Edit') },
        @{ Names = @('Gorunum', 'View') },
        @{ Names = @('Bicim', 'Format') }
    )
    Wait-MenuState $Process @()
    foreach ($menu in $menus) {
        Toggle-WriterMenu $Process $menu.Names
        Wait-MenuState $Process $menu.Names
    }
    # Escape closes the final open menu and preserves keyboard focus there.
    Send-WriterKeys $Process '{ESC}'
    Wait-MenuState $Process @()
    $null = Wait-Condition 'Escape restores Format summary focus' {
        $states = @(Read-MenuStates $Process | Where-Object { $menus[-1].Names -ccontains $_.Name })
        $states.Count -eq 1 -and $states[0].Summary.Current.HasKeyboardFocus
    }
    Toggle-WriterMenu $Process $menus[0].Names
    Wait-MenuState $Process $menus[0].Names
    Toggle-WriterMenu $Process $menus[0].Names
    Wait-MenuState $Process @()
    Write-Host 'PASS: native Writer menu switching, exclusive popup, Escape and toggle.'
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

function Submit-FileDialog($Process, [IntPtr]$WriterHandle, [string]$Path, [ValidateSet('Save','Open')][string]$Mode) {
    $opening = $Mode -eq 'Open'
    $dialogNames = if ($opening) { @('Open', 'Aç', 'Ac') } else { @('Save As', 'Farklı Kaydet', 'Farkli Kaydet') }
    $buttonNames = if ($opening) { @('Open', 'Aç', 'Ac') } else { @('Save', 'Kaydet') }
    $observed = @{ State = '<not yet read>' }
    try {
        $dialog = Wait-Condition "Owned native $Mode dialog" {
            $foreground = [WriterSmokeWindow]::GetForegroundWindow()
            [uint32]$owner = 0
            $null = [WriterSmokeWindow]::GetWindowThreadProcessId($foreground, [ref]$owner)
            if ($owner -ne $Process.Id) {
                $observed.State = 'foreground is not owned by Writer'
                return $null
            }
            if ($foreground -eq $WriterHandle) {
                $observed.State = 'Writer main window is foreground; native dialog not foreground'
                return $null
            }
            $element = [Windows.Automation.AutomationElement]::FromHandle($foreground)
            $observed.State = "owned foreground class=$($element.Current.ClassName); title=$($element.Current.Name)"
            $candidate = Get-FileDialog $Process $WriterHandle
            if ($null -eq $candidate -or $dialogNames -cnotcontains $candidate.Current.Name) { return $null }
            return $candidate
        }
    } catch {
        Write-Host "Native file dialog FAIL: mode=$Mode; $($observed.State)"
        throw
    }
    $handle = [IntPtr]$dialog.Current.NativeWindowHandle
    $pidValue = [uint32]$Process.Id
    # Observed Save As uses Edit/1001; Open uses Edit/1148 inside
    # ComboBoxEx32/1148 and ComboBox/1148. All appear as UIA Pane.
    # Match only the requested mode's exact Edit class and ID.
    $fileNameId = if ($opening) { 1148 } else { 1001 }
    $fileName = Wait-Condition "Owned native $Mode file name Edit/$fileNameId" {
        $control = [WriterSmokeWindow]::FileNameControl($handle, $pidValue, $opening)
        if ($control -eq [IntPtr]::Zero) { return $null }
        return $control
    }
    $button = Wait-Condition "Owned native $Mode confirmation Button/1" {
        $control = [WriterSmokeWindow]::ConfirmControl($handle, $pidValue)
        if ($control -eq [IntPtr]::Zero) { return $null }
        $element = [Windows.Automation.AutomationElement]::FromHandle($control)
        if ($buttonNames -cnotcontains $element.Current.Name) { return $null }
        return $control
    }
    [WriterSmokeWindow]::SetFileName($handle, $pidValue, $fileName, $Path, $opening)
    [WriterSmokeWindow]::ConfirmFileDialog($handle, $pidValue, $button)
    Write-Host "PASS: native $Mode file name readback and owned confirmation click."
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

# @dev-id TO-WRITER-CLOSE-001
# Require the launched process's foreground confirmation and all three
# exact localized choices. No positional keys or other-window clicks.
function Submit-CloseDecision($Process, [IntPtr]$WriterHandle, [ValidateSet('Save','Discard','Cancel')][string]$Decision) {
    $titles = @('Kaydedilmemiş Değişiklikler', 'Unsaved Changes')
    $choices = @{
        Save = @('Kaydet', 'Save')
        Discard = @('Kaydetme', "Don$([char]0x2019)t Save")
        Cancel = @('İptal', 'Cancel')
    }
    # Actual Windows TaskDialog provider reports Pane / CCPushButton with
    # CommandButton_<id>, not standard Button. Require all three observed
    # identities, the exact localized names and the owned foreground HWND.
    $ids = @{ Save = 1004; Discard = 1008; Cancel = 1001 }
    $check = {
        $dialog = Get-FileDialog $Process $WriterHandle
        if ($null -eq $dialog -or $titles -cnotcontains $dialog.Current.Name) { return $null }
        $handle = [IntPtr]$dialog.Current.NativeWindowHandle
        if ($handle -eq [IntPtr]::Zero -or $dialog.Current.ProcessId -ne $Process.Id) { return $null }
        $all = $dialog.FindAll([Windows.Automation.TreeScope]::Descendants,
            [Windows.Automation.Condition]::TrueCondition)
        foreach ($key in $choices.Keys) {
            $names = $choices[$key]
            $id = "CommandButton_$($ids[$key])"
            $buttons = @($all | Where-Object {
                $_.Current.ProcessId -eq $Process.Id -and
                $_.Current.ClassName -ceq 'CCPushButton' -and
                $_.Current.AutomationId -ceq $id -and
                $_.Current.IsEnabled -and -not $_.Current.IsOffscreen -and
                $names -ccontains $_.Current.Name
            })
            if ($buttons.Count -ne 1) { return $null }
        }
        return $handle
    }
    $handle = Wait-Condition "Owned three-choice task dialog: $Decision" $check
    $confirmedHandle = & $check
    if ($null -eq $confirmedHandle -or $confirmedHandle -ne $handle) {
        throw 'Close task dialog identity changed.'
    }
    [WriterSmokeWindow]::ClickCloseTaskDialog($handle, [uint32]$Process.Id, [int]$ids[$Decision])
    Write-Host "PASS: owned three-choice native close dialog selected $Decision (CommandButton_$($ids[$Decision]))." 
}

function Cancel-SaveDialog($Process, [IntPtr]$WriterHandle) {
    $titles = @('Save As', 'Farklı Kaydet', 'Farkli Kaydet')
    $names = @('Cancel', 'İptal', 'Iptal')
    $dialog = Wait-Condition 'Owned Save As dialog before cancellation' {
        $candidate = Get-FileDialog $Process $WriterHandle
        if ($null -eq $candidate -or $titles -cnotcontains $candidate.Current.Name) { return $null }
        return $candidate
    }
    $handle = [IntPtr]$dialog.Current.NativeWindowHandle
    $pidValue = [uint32]$Process.Id
    $button = Wait-Condition 'Owned Save As cancel Button/2' {
        $control = [WriterSmokeWindow]::CancelControl($handle, $pidValue)
        if ($control -eq [IntPtr]::Zero) { return $null }
        $element = [Windows.Automation.AutomationElement]::FromHandle($control)
        if ($names -cnotcontains $element.Current.Name) { return $null }
        return $control
    }
    [WriterSmokeWindow]::CancelFileDialog($handle, $pidValue, $button)
    $null = Wait-Condition 'Save As cancellation returns to Writer' {
        $Process.Refresh()
        -not $Process.HasExited -and
            [WriterSmokeWindow]::GetForegroundWindow() -eq $WriterHandle
    }
    Write-Host 'PASS: owned Save As cancellation.'
}

function Request-WriterClose($Process) {
    $Process.Refresh()
    $handle = $Process.MainWindowHandle
    if ($Process.HasExited -or $handle -eq [IntPtr]::Zero -or
        $Process.MainWindowTitle -ne 'Turkuaz Office Writer') {
        throw 'Writer close target is not the launched main window.'
    }
    if (-not $Process.CloseMainWindow()) { throw 'Native close request failed.' }
    return $handle
}

function Assert-WriterLockState([string]$DocumentPath, [bool]$ExpectedActive) {
    $folder = Split-Path -Parent $DocumentPath
    $name = '.' + [IO.Path]::GetFileName($DocumentPath) + '.turkuaz.lock'
    # Enumerate hidden entries rather than opening the exclusively held file.
    $locks = @(Get-ChildItem -LiteralPath $folder -Force -File |
        Where-Object { $_.Name -ceq $name })
    if ($ExpectedActive) {
        if ($locks.Count -ne 1 -or
            ($locks[0].Attributes -band [IO.FileAttributes]::Hidden) -eq 0) {
            throw 'Writer active sidecar is missing or not hidden.'
        }
    } elseif ($locks.Count -ne 0) {
        throw 'Writer closed document left a sidecar on disk.'
    }
}

function Wait-GracefulWriterExit($Process) {
    if (-not $Process.WaitForExit(15000) -or $Process.ExitCode -ne 0) {
        throw 'Approved Writer close did not exit successfully.'
    }
    $Process.Dispose()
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

    # Real ordinary keyboard input, not clipboard insertion. Exercise the
    # default non-preview runtime in its own state and profile first.
    $typingRoot = Join-Path $root 'ordinary-keyboard'
    New-Item -ItemType Directory -Path $typingRoot | Out-Null
    $process = Start-Writer 'webview' -StateRoot $typingRoot -WithoutJournal
    $initialTyping = Wait-Document $process @('') -1 'Ordinary typing blank document'
    if ($initialTyping -ne 0) { throw 'Ordinary typing document is not new.' }
    Focus-Editor $process 0
    # UIA can observe the initial blank editor before WebView focus settles.
    # Require stable exact focus before the first physical keyboard input.
    # Do not retry the text input; duplicate text remains a test failure.
    Wait-HistoryReady $process 0 @('') $initialTyping 'Initial ordinary typing'
    Send-WriterKeys $process 'burak'
    $word = Wait-Document $process @('burak') $initialTyping 'Typed burak once'
    # Do not refocus, reposition the caret or select all between words.
    # This must detect any caret reset or duplicate native text nodes.
    Send-WriterKeys $process ' test'
    $sentence = Wait-Document $process @('burak test') $word 'Typed second word once'
    Send-WriterKeys $process '{ENTER}burak{ENTER}test'
    $typedLines = Wait-Document $process @('burak test', 'burak', 'test') $sentence 'Fast Enter and ordinary typing'
    Start-Sleep -Milliseconds 750
    $settled = Wait-Document $process @('burak test', 'burak', 'test') ($typedLines - 1) 'Typing settled without duplicate text'
    if ($settled -ne $typedLines) { throw 'Unexpected revision after typing settled.' }
    Write-Host 'PASS: ordinary keyboard words, caret continuity, rapid Enter and no duplicate text.'

    # Wait for actual default autosave acknowledgement, not a guessed delay.
    $settled = Wait-OrdinarySnapshot $process @('burak test', 'burak', 'test') $settled 'No duplication after ordinary recovery snapshot'
    Focus-Editor $process 2
    Send-WriterKeys $process '{END}test'
    $repeated = Wait-Document $process @('burak test', 'burak', 'testtest') $settled 'Intentional repeated word preserved'
    Send-WriterKeys $process '{HOME}x{BACKSPACE}{RIGHT}{RIGHT}X'
    $middle = Wait-Document $process @('burak test', 'burak', 'teXsttest') $repeated 'Mid-word caret edit without duplication'
    $middle = Wait-OrdinarySnapshot $process @('burak test', 'burak', 'teXsttest') $middle 'Ordinary recovery snapshot reaches middle edit'
    # The ordinary snapshot is durable before killing the disposable test
    # process. Restart with a fresh WebView profile but the same state root.
    Stop-Writer $process
    $process = $null
    $process = Start-Writer 'webview-restart' -StateRoot $typingRoot -WithoutJournal
    $null = Wait-Condition 'Ordinary recovery candidate available' {
        @(Get-RecoveryButtons $process $recoverNames | Where-Object { $_.Current.IsEnabled }).Count -gt 0
    }
    if (@(Get-RecoveryButtons $process $prepareNames).Count -ne 0) {
        throw 'Default runtime unexpectedly offers journal preparation.'
    }
    # The backend lists snapshots newest first. The exact text and revision
    # assertion rejects a stale snapshot even if a recovery button succeeds.
    Invoke-RecoveryButton $process $recoverNames
    $ordinaryRestored = Wait-Document $process @('burak test', 'burak', 'teXsttest') ($middle - 1) 'Ordinary snapshot recovered exact typed paragraphs'
    if ($ordinaryRestored -ne $middle) { throw 'Ordinary recovery revision mismatch.' }
    Focus-Editor $process 2
    Send-WriterKeys $process '{END} again'
    $middle = Wait-Document $process @('burak test', 'burak', 'teXsttest again') $ordinaryRestored 'Typing continues after ordinary recovery without duplication'
    $middle = Wait-OrdinarySnapshot $process @('burak test', 'burak', 'teXsttest again') $middle 'Ordinary recovery snapshot reaches continued edit'
    Write-Host 'PASS: default-runtime crash recovery and continued ordinary typing.'
    $ordinaryPath = Join-Path $typingRoot 'ordinary-roundtrip.tko'
    if (Test-Path -LiteralPath $ordinaryPath) { throw 'Unexpected preexisting ordinary test document.' }
    $writerHandle = $process.MainWindowHandle
    Send-WriterKeys $process '^s'
    Submit-FileDialog $process $writerHandle $ordinaryPath 'Save'
    Wait-SavedPath $process $ordinaryPath
    Assert-WriterLockState $ordinaryPath $true
    $ordinaryHash = (Get-FileHash -LiteralPath $ordinaryPath -Algorithm SHA256).Hash
    if ((Get-Item -LiteralPath $ordinaryPath).Length -eq 0) { throw 'Ordinary document is empty.' }
    Focus-Editor $process 2
    Send-WriterKeys $process '^n'
    $ordinaryBlank = Wait-Document $process @('') -1 'Ordinary new blank document'
    if ($ordinaryBlank -ne 0) { throw 'Ordinary new document revision is not zero.' }
    Assert-WriterLockState $ordinaryPath $false
    Focus-Editor $process 0
    # A newly mounted empty paragraph can appear before WebView focus settles.
    # Require the existing exact-state readiness gate; send Ctrl+O only once.
    Wait-HistoryReady $process 0 @('') $ordinaryBlank 'Open'
    $writerHandle = $process.MainWindowHandle
    Send-WriterKeys $process '^o'
    Submit-FileDialog $process $writerHandle $ordinaryPath 'Open'
    $ordinaryOpened = Wait-Document $process @('burak test', 'burak', 'teXsttest again') ($middle - 1) 'Ordinary typed document reopened exactly'
    Wait-SavedPath $process $ordinaryPath
    if ($ordinaryOpened -ne $middle -or (Get-FileHash -LiteralPath $ordinaryPath -Algorithm SHA256).Hash -ne $ordinaryHash) {
        throw 'Ordinary typing persistence integrity failed.'
    }
    Assert-WriterLockState $ordinaryPath $true
    Write-Host 'PASS: default autosave, repeated words, middle edit and persisted TKO integrity.'
    $null = Request-WriterClose $process
    Wait-GracefulWriterExit $process
    $process = $null
    Assert-WriterLockState $ordinaryPath $false

    # Separate ordinary-runtime root: discard must remove only this test
    # document's recovery, and Cancel must keep both text and recovery.
    $closeRoot = Join-Path $root 'ordinary-close'
    New-Item -ItemType Directory -Path $closeRoot | Out-Null
    $process = Start-Writer 'webview' -StateRoot $closeRoot -WithoutJournal
    $blankClose = Wait-Document $process @('') -1 'Close fixture blank'
    Focus-Editor $process 0
    Send-WriterKeys $process 'close fixture'
    $closeRevision = Wait-Document $process @('close fixture') $blankClose 'Close fixture typed'
    $closeRevision = Wait-OrdinarySnapshot $process @('close fixture') $closeRevision 'Close fixture snapshot acknowledged'
    $writerHandle = Request-WriterClose $process
    Submit-CloseDecision $process $writerHandle 'Cancel'
    $afterCancel = Wait-Document $process @('close fixture') ($closeRevision - 1) 'Cancel preserves exact text'
    if ($afterCancel -ne $closeRevision) { throw 'Cancel changed the document revision.' }
    $null = Wait-OrdinarySnapshot $process @('close fixture') $closeRevision 'Cancel preserves recovery acknowledgement'
    $writerHandle = Request-WriterClose $process
    Submit-CloseDecision $process $writerHandle 'Discard'
    Wait-GracefulWriterExit $process
    $process = $null
    $process = Start-Writer 'webview-restart' -StateRoot $closeRoot -WithoutJournal
    $blankAfterDiscard = Wait-Document $process @('') -1 'Restart after discard is blank'
    if ($blankAfterDiscard -ne 0 -or @(Get-RecoveryButtons $process $recoverNames).Count -ne 0) {
        throw 'Discarded document still offered for recovery.'
    }
    Focus-Editor $process 0
    Send-WriterKeys $process 'save on close'
    $saveCloseRevision = Wait-Document $process @('save on close') $blankAfterDiscard 'Save-close fixture typed'
    $saveCloseRevision = Wait-OrdinarySnapshot $process @('save on close') $saveCloseRevision 'Save-close snapshot acknowledged'
    $closeSavePath = Join-Path $closeRoot 'close-save.tko'
    $writerHandle = Request-WriterClose $process
    Submit-CloseDecision $process $writerHandle 'Save'
    Cancel-SaveDialog $process $writerHandle
    $afterSaveCancel = Wait-OrdinarySnapshot $process @('save on close') $saveCloseRevision 'Cancelled Save As preserves recovery and exact document'
    if ($afterSaveCancel -ne $saveCloseRevision -or (Test-Path -LiteralPath $closeSavePath)) {
        throw 'Cancelled Save As changed the document or created a file.'
    }
    $writerHandle = Request-WriterClose $process
    Submit-CloseDecision $process $writerHandle 'Save'
    Submit-FileDialog $process $writerHandle $closeSavePath 'Save'
    Wait-GracefulWriterExit $process
    $process = $null
    if (-not (Test-Path -LiteralPath $closeSavePath -PathType Leaf) -or
        (Get-Item -LiteralPath $closeSavePath).Length -eq 0) { throw 'Save-close file missing.' }
    Assert-WriterLockState $closeSavePath $false
    $closeHash = (Get-FileHash -LiteralPath $closeSavePath -Algorithm SHA256).Hash
    $process = Start-Writer 'webview-saved' -StateRoot $closeRoot -WithoutJournal
    $blankAfterSave = Wait-Document $process @('') -1 'Restart after save-close is blank'
    if ($blankAfterSave -ne 0) { throw 'Unexpected startup revision.' }
    Focus-Editor $process 0
    # A newly mounted empty paragraph can appear before WebView focus settles.
    # Require the existing exact-state readiness gate; send Ctrl+O only once.
    Wait-HistoryReady $process 0 @('') $blankAfterSave 'Open'
    $writerHandle = $process.MainWindowHandle
    Send-WriterKeys $process '^o'
    Submit-FileDialog $process $writerHandle $closeSavePath 'Open'
    $openedClose = Wait-Document $process @('save on close') ($saveCloseRevision - 1) 'Save-close document reopened exactly'
    Wait-SavedPath $process $closeSavePath
    if ($openedClose -ne $saveCloseRevision -or
        (Get-FileHash -LiteralPath $closeSavePath -Algorithm SHA256).Hash -ne $closeHash) {
        throw 'Save-close document integrity failed.'
    }
    $null = Request-WriterClose $process
    Wait-GracefulWriterExit $process
    $process = $null
    Assert-WriterLockState $closeSavePath $false
    Write-Host 'PASS: normal close Cancel, Discard, Save, restart, lock cleanup and exact TKO integrity.'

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
    Wait-HistoryReady $process 1 @($first, '') $undone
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
    $savedPath = Join-Path $root 'writer roundtrip.tko'
    if (Test-Path -LiteralPath $savedPath) { throw 'Unexpected preexisting test document.' }
    Focus-Editor $process 1
    $writerHandle = $process.MainWindowHandle
    Send-WriterKeys $process '^s'
    Submit-FileDialog $process $writerHandle $savedPath 'Save'
    Wait-SavedPath $process $savedPath
    $hash = (Get-FileHash -LiteralPath $savedPath -Algorithm SHA256).Hash
    if ((Get-Item -LiteralPath $savedPath).Length -eq 0) { throw 'Saved document is empty.' }
    Write-Host 'PASS: saved nonempty TKO, exact path, Saved state and SHA256 captured.'

    # Require a genuinely different blank document before using Open. A
    # no-op Open cannot pass by observing the previously displayed content.
    Focus-Editor $process 1
    # Saved status can arrive before the WebView restores exact editor focus.
    # Use the same single-keystroke readiness gate as Open and history.
    Wait-HistoryReady $process 1 @($first, $second) $final 'New'
    Send-WriterKeys $process '^n'
    $blank = Wait-Document $process @('') -1 'New blank document'
    if ($blank -ne 0) { throw 'New document revision is not zero.' }
    Focus-Editor $process 0
    # A newly mounted empty paragraph can appear before WebView focus settles.
    # Require the existing exact-state readiness gate; send Ctrl+O only once.
    Wait-HistoryReady $process 0 @('') $blank 'Open'
    $writerHandle = $process.MainWindowHandle
    Send-WriterKeys $process '^o'
    Submit-FileDialog $process $writerHandle $savedPath 'Open'
    $opened = Wait-Document $process @($first, $second) ($final - 1) 'Opened exact saved paragraphs'
    if ($opened -ne $final) { throw "Opened revision mismatch: $opened != $final" }
    Wait-SavedPath $process $savedPath
    if ((Get-FileHash -LiteralPath $savedPath -Algorithm SHA256).Hash -ne $hash) {
        throw 'Open modified the saved package.'
    }
    Write-Host 'PASS: recovered document Save, New, Open and unchanged TKO SHA256.'
    Test-WriterMenuExclusivity $process
    $afterMenus = Wait-Document $process @($first, $second) ($final - 1) 'Document unchanged after menu navigation'
    if ($afterMenus -ne $final -or (Get-FileHash -LiteralPath $savedPath -Algorithm SHA256).Hash -ne $hash) {
        throw 'Menu navigation modified the document or saved package.'
    }
    Assert-WriterLockState $savedPath $true
    # New process and empty profile. No dialog or module argument may mask
    # a missing native startup-file route. Preserve source package bytes.
    if (-not $process.CloseMainWindow()) { throw 'Saved Writer refused close request.' }
    Wait-GracefulWriterExit $process
    $process = $null
    Assert-WriterLockState $savedPath $false
    $coldRoot = Join-Path $root 'cold-start-state'
    New-Item -ItemType Directory -Path $coldRoot | Out-Null
    $process = Start-Writer 'cold-start-profile' -StateRoot $coldRoot -WithoutJournal -StartupFile $savedPath
    $coldOpened = Wait-Document $process @($first, $second) ($final - 1) 'Cold-start TKO exact Writer paragraphs'
    Wait-SavedPath $process $savedPath
    if ($coldOpened -ne $final -or (Get-FileHash -LiteralPath $savedPath -Algorithm SHA256).Hash -ne $hash) {
        throw 'Cold-start document revision or SHA256 mismatch.'
    }
    if (-not $process.CloseMainWindow()) { throw 'Cold-start Writer refused close request.' }
    Wait-GracefulWriterExit $process
    $process = $null
    Assert-WriterLockState $savedPath $false
    Write-Host 'PASS: native TKO path-only cold-start, Writer window, exact text/revision/path, clean lock and unchanged SHA256.'
    # Real saved document, real native process termination: no Rust destructor
    # or ordinary window close is available. The OS must remove the sidecar.
    $process = Start-Writer 'cold-start-crash' -StateRoot $coldRoot -WithoutJournal -StartupFile $savedPath
    $crashOpened = Wait-Document $process @($first, $second) ($final - 1) 'Crash fixture TKO opened'
    Wait-SavedPath $process $savedPath
    if ($crashOpened -ne $final) { throw 'Crash fixture revision mismatch.' }
    Assert-WriterLockState $savedPath $true
    Stop-Writer $process
    $process = $null
    Assert-WriterLockState $savedPath $false
    if ((Get-FileHash -LiteralPath $savedPath -Algorithm SHA256).Hash -ne $hash) {
        throw 'Termination changed the saved TKO.'
    }
    Write-Host 'PASS: hidden live lock and OS cleanup after forced termination.'
} catch {
    Write-WriterDiagnostics $process
    throw
} finally {
    try { Stop-Writer $process } finally {
        [Windows.Forms.Clipboard]::Clear()
    }
    # Runner owns the disposable state; no recursive deletion.
}
