# Dosya Yolu: REPO_ROOT/tools/test-windows-preview-install.ps1
# Amac: Gercek Office preview EXE kurulum ve kaldirma kontratini dogrular
# Modul - FileType: Test - PowerShell
# Version: 0.1.0
# Aciklama: Gecici CI dizininde imzasiz yerel kurulum; GUI veya imza kabul testi degildir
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
        scope = 'unsigned local install lifecycle on CI; no application GUI launch'
        checkout_sha = $checkout
        pr_head_sha = $env:PR_HEAD_SHA
        run_id = $env:GITHUB_RUN_ID
        run_attempt = $env:GITHUB_RUN_ATTEMPT
        setup_sha256 = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
        payload_sha256 = $expected
        tests = $results
        application_runtime = 'NOT_RUN'
        publisher_authentication = 'NOT_VERIFIED'
        production_approved = $false
    }
    $report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $evidence -Encoding utf8
    Write-Host ('OFFICE_PREVIEW_LOCAL_INSTALL_PASS tests=' + $results.Count)
} finally {
    # Only the unique test directory created above is removed.
    if (Test-Path -LiteralPath $base) { Remove-Item -LiteralPath $base -Recurse -Force }
}
