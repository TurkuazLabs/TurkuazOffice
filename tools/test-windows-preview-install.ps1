# Dosya Yolu: REPO_ROOT/tools/test-windows-preview-install.ps1
# Amac: Gercek Office preview EXE kurulum ve kaldirma kontratini dogrular
# Modul - FileType: Test - PowerShell
# Version: 0.1.1
# Aciklama: Izole kurulum, native pencere acilisi ve kaldirma; imza kabul testi degildir
# Bagimli Oldugu Katman: CI -> Test -> Distribution
param(
    [Parameter(Mandatory = $true)][string]$SetupPath,
    [Parameter(Mandatory = $true)][string]$CliPath,
    [Parameter(Mandatory = $true)][string]$PayloadPath,
    [Parameter(Mandatory = $true)][string]$EvidencePath
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (-not $IsWindows -or $env:GITHUB_ACTIONS -cne 'true' -or -not $env:RUNNER_TEMP) {
    throw 'This smoke test requires an ephemeral Windows Actions runner.'
}
$setup = (Resolve-Path -LiteralPath $SetupPath).ProviderPath
$cli = (Resolve-Path -LiteralPath $CliPath).ProviderPath
$payload = (Resolve-Path -LiteralPath $PayloadPath).ProviderPath
$evidence = [IO.Path]::GetFullPath($EvidencePath)
$base = Join-Path $env:RUNNER_TEMP ('office preview smoke ' + [guid]::NewGuid().ToString('N'))
$target = Join-Path $base 'installed office'
$badTarget = Join-Path $base 'tampered office'
$installed = Join-Path $target 'turkuaz-office-desktop.exe'
$receipt = Join-Path $target '.turkuaz-local-install.json'
$userFile = Join-Path $target 'user-notes.txt'
$packageId = 'com.turkuazlabs.office'
$fixture = 'user-owned Office smoke fixture'
$expected = (Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash.ToLowerInvariant()
$results = [ordered]@{}

function Invoke-TestProcess([string]$Executable, [string[]]$Arguments) {
    $process = Start-Process -FilePath $Executable -ArgumentList $Arguments -PassThru
    try {
        if (-not $process.WaitForExit(120000)) {
            $process.Kill($true)
            $process.WaitForExit()
            throw 'Preview smoke process exceeded timeout.'
        }
        return $process.ExitCode
    } finally {
        $process.Dispose()
    }
}

New-Item -ItemType Directory -Path $base -ErrorAction Stop | Out-Null
try {
    $exitCode = Invoke-TestProcess $setup @('install-local-self', '--target', ('"' + $target + '"'))
    if ($exitCode -ne 0 -or -not (Test-Path -LiteralPath $installed -PathType Leaf) -or
        -not (Test-Path -LiteralPath $receipt -PathType Leaf)) { throw 'Office local install failed.' }
    $actual = (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -cne $expected) { throw 'Installed payload hash mismatch.' }
    $results.install_and_payload = 'PASS'

    Set-Content -LiteralPath $userFile -Value $fixture -Encoding utf8 -NoNewline
    $exitCode = Invoke-TestProcess $setup @('install-local-self', '--target', ('"' + $target + '"'))
    if ($exitCode -eq 0 -or (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expected -or
        (Get-Content -LiteralPath $userFile -Raw) -cne $fixture) {
        throw 'Existing installation was overwritten or modified.'
    }
    $results.existing_target_rejected = 'PASS'

    $tampered = Join-Path $base 'tampered.exe'
    Copy-Item -LiteralPath $setup -Destination $tampered
    $stream = [IO.File]::Open($tampered, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite)
    try {
        if ($stream.Length -le 49) { throw 'Setup is too small.' }
        $stream.Position = $stream.Length - 49
        $byte = $stream.ReadByte()
        if ($byte -lt 0) { throw 'Cannot read package byte.' }
        $stream.Position = $stream.Length - 49
        $stream.WriteByte([byte]($byte -bxor 1))
    } finally { $stream.Dispose() }
    $exitCode = Invoke-TestProcess $tampered @('install-local-self', '--target', ('"' + $badTarget + '"'))
    if ($exitCode -eq 0 -or (Test-Path -LiteralPath $badTarget)) { throw 'Tampered setup accepted.' }
    $results.tampered_package_rejected = 'PASS'

    # Reuse the native-window launch approach from the Sheet preview smoke.
    # Launch the installed payload, not the build directory executable.
    $stateRoot = Join-Path $base 'application-state'
    New-Item -ItemType Directory -Path $stateRoot -ErrorAction Stop | Out-Null
    $oldLocal = $env:LOCALAPPDATA
    $oldRoaming = $env:APPDATA
    $oldWebView = $env:WEBVIEW2_USER_DATA_FOLDER
    $application = $null
    $windowTitle = $null
    try {
        $env:LOCALAPPDATA = Join-Path $stateRoot 'local'
        $env:APPDATA = Join-Path $stateRoot 'roaming'
        $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $stateRoot 'webview'
        New-Item -ItemType Directory -Path $env:LOCALAPPDATA,$env:APPDATA,$env:WEBVIEW2_USER_DATA_FOLDER -Force | Out-Null
        $application = Start-Process -FilePath $installed -WorkingDirectory $target -PassThru
        $deadline = [DateTime]::UtcNow.AddSeconds(60)
        do {
            $application.Refresh()
            if ($application.HasExited) { throw 'Installed Office exited before opening a window.' }
            if ($application.MainWindowHandle -ne [IntPtr]::Zero -and $application.MainWindowTitle -ceq 'Turkuaz Office') { break }
            Start-Sleep -Milliseconds 250
        } while ([DateTime]::UtcNow -lt $deadline)
        if ($application.MainWindowHandle -eq [IntPtr]::Zero -or $application.MainWindowTitle -cne 'Turkuaz Office') {
            throw 'Expected installed Office native window was not observed.'
        }
        $windowTitle = $application.MainWindowTitle
        Start-Sleep -Seconds 3
        $application.Refresh()
        if ($application.HasExited -or $application.MainWindowHandle -eq [IntPtr]::Zero) { throw 'Installed Office window did not remain alive.' }
        $results.installed_native_window = 'PASS'
        $results.installed_process_stays_alive = 'PASS'
    } finally {
        try {
            if ($null -ne $application) {
                $application.Refresh()
                if (-not $application.HasExited) {
                    if (-not $application.CloseMainWindow() -or -not $application.WaitForExit(10000)) {
                        $application.Kill($true)
                        if (-not $application.WaitForExit(10000)) { throw 'Installed Office process did not exit.' }
                    }
                }
                $application.Dispose()
            }
        } finally {
            $env:LOCALAPPDATA = $oldLocal
            $env:APPDATA = $oldRoaming
            $env:WEBVIEW2_USER_DATA_FOLDER = $oldWebView
        }
    }
    if ((Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expected) {
        throw 'Installed payload changed during launch.'
    }

    # Wrong ownership must not remove any file.
    $exitCode = Invoke-TestProcess $cli @('uninstall-local', '--package-id', 'qa.foreign', '--target', ('"' + $target + '"'), '--confirm-uninstall', 'YES')
    if ($exitCode -eq 0 -or -not (Test-Path -LiteralPath $installed -PathType Leaf) -or
        -not (Test-Path -LiteralPath $receipt -PathType Leaf)) { throw 'Wrong package ownership was accepted.' }
    $results.wrong_owner_rejected = 'PASS'

    $exitCode = Invoke-TestProcess $cli @('uninstall-local', '--package-id', $packageId, '--target', ('"' + $target + '"'), '--confirm-uninstall', 'YES')
    if ($exitCode -ne 0 -or (Test-Path -LiteralPath $installed) -or (Test-Path -LiteralPath $receipt) -or
        -not (Test-Path -LiteralPath $userFile -PathType Leaf) -or (Get-Content -LiteralPath $userFile -Raw) -cne $fixture) {
        throw 'Receipt-checked uninstall did not preserve user data.'
    }
    $results.uninstall_preserves_user_data = 'PASS'

    $checkout = (git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $checkout -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot resolve checkout SHA.' }
    $report = [ordered]@{
        scope = 'unsigned local install lifecycle and installed native window on CI'
        checkout_sha = $checkout
        pr_head_sha = $env:PR_HEAD_SHA
        run_id = $env:GITHUB_RUN_ID
        run_attempt = $env:GITHUB_RUN_ATTEMPT
        setup_sha256 = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
        payload_sha256 = $expected
        tests = $results
        application_runtime = 'NATIVE_WINDOW_SMOKE_PASS'
        window_title = $windowTitle
        document_workflow = 'NOT_RUN'
        publisher_authentication = 'NOT_VERIFIED'
        production_approved = $false
    }
    $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $evidence -Encoding utf8
    Write-Host ('OFFICE_PREVIEW_LOCAL_INSTALL_PASS tests=' + $results.Count)
} finally {
    # Only the unique test directory created above is removed.
    if (Test-Path -LiteralPath $base) { Remove-Item -LiteralPath $base -Recurse -Force }
}
