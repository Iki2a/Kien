$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$testRoot = Join-Path $projectRoot ('artifacts\cli-helper-test-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
$fixture = Join-Path $testRoot 'fixture.exe'
[IO.File]::WriteAllBytes($fixture, [byte[]](77,90,1,2,3,4))
$defaultDirectory=Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Kien'
$testState = @{ Digest=(Get-FileHash $fixture -Algorithm SHA256).Hash; SignatureState='Valid'; LaunchCount=0; GuiOpened=$false; ReceivedDirectory=''; Failures=0; Status=0; Requests=0; Sleeps=0; Answer=''; Prompts=0; ExistingPath=''; AppLaunched=$false }
function Read-Host { param($Prompt) $testState.Prompts++; return $testState.Answer }
function Invoke-RestMethod { param($Uri,$Headers,$TimeoutSec)
    $testState.Requests++
    if ($testState.Failures -gt 0) {
        $testState.Failures--
        $failure=New-Object System.Exception('Simulated connection failure')
        if ($testState.Status) { $failure | Add-Member -NotePropertyName Response -NotePropertyValue ([pscustomobject]@{StatusCode=$testState.Status}) }
        throw $failure
    }
    [pscustomobject]@{tag_name='v0.1.5';draft=$false;prerelease=$false;assets=@([pscustomobject]@{name='Kien-Setup.exe';digest=('sha256:'+$testState.Digest);browser_download_url='https://github.com/Iki2a/Kien/releases/download/v0.1.5/Kien-Setup.exe'})}
}
function Start-Sleep { param($Seconds,$Milliseconds) if ($Seconds) { $testState.Sleeps++ } }
function New-Object { param($TypeName,$ArgumentList)
    if ($TypeName -eq 'System.Net.WebClient') {
        $client=[pscustomobject]@{Headers=@{}}
        $client | Add-Member ScriptMethod DownloadFileTaskAsync {
            param($Uri,$OutFile)
            Copy-Item -LiteralPath $fixture -Destination $OutFile
            return [Threading.Tasks.Task]::FromResult(0)
        }
        $client | Add-Member ScriptMethod Dispose {}
        return $client
    }
    Microsoft.PowerShell.Utility\New-Object -TypeName $TypeName -ArgumentList $ArgumentList
}
function Get-AuthenticodeSignature { param($LiteralPath) [pscustomobject]@{Status=$testState.SignatureState} }
function Get-ItemProperty { param($LiteralPath,$ErrorAction) if ($testState.ExistingPath) { return [pscustomobject]@{InstallLocation=$testState.ExistingPath} }; return $null }
function Test-Path { param($LiteralPath)
    if ($LiteralPath -eq (Join-Path $defaultDirectory 'current\Kien.exe')) { return ($testState.ReceivedDirectory -eq $defaultDirectory) }
    Microsoft.PowerShell.Management\Test-Path -LiteralPath $LiteralPath
}
function Start-Process { param($FilePath,$ArgumentList,$WindowStyle,[switch]$Wait,[switch]$PassThru,$WorkingDirectory)
    if ($ArgumentList -eq '--startup') { $testState.AppLaunched=$true; return }
    if ((Get-Content -LiteralPath $FilePath -Stream Zone.Identifier -Raw) -notlike '*ZoneId=3*') { throw 'Downloaded installer lost its Internet zone' }
    $testState.LaunchCount++
    if (-not $ArgumentList) { $testState.GuiOpened=$true; return [pscustomobject]@{ExitCode=0} }
    if ($ArgumentList -notmatch '^--silent --installto "([^"]+)"$') { throw 'Invalid CLI destination arguments' }
    $testState.ReceivedDirectory=$Matches[1]
    if ($testState.ReceivedDirectory -eq $defaultDirectory) { return [pscustomobject]@{ExitCode=0} }
    if (-not $testState.ReceivedDirectory.StartsWith($testRoot+'\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Fixture tried to write outside test directory' }
    $current=Join-Path $testState.ReceivedDirectory 'current'
    New-Item -ItemType Directory -Path $current -Force | Out-Null
    [IO.File]::WriteAllText((Join-Path $current 'Kien.exe'),'fixture')
    [pscustomobject]@{ExitCode=0}
}
try {
    & (Join-Path $projectRoot 'distribution/install.ps1')
    if ($testState.GuiOpened -or $testState.ReceivedDirectory -ne $defaultDirectory -or -not $testState.AppLaunched -or $testState.Prompts) { throw 'Default command did not install and launch without folder prompts' }
    & (Join-Path $projectRoot 'distribution/install.ps1') -ShowSetup
    if (-not $testState.GuiOpened) { throw 'Explicit GUI option did not open Setup' }
    $target=Join-Path $testRoot 'Drive choice with spaces\Kien'
    & (Join-Path $projectRoot 'distribution/install.ps1') -InstallDirectory $target -NoLaunch
    if ($testState.ReceivedDirectory -ne $target) { throw 'CLI helper changed the requested folder' }
    $testState.ExistingPath=$target
    & (Join-Path $projectRoot 'distribution/install.ps1') -NoLaunch
    if ($testState.ReceivedDirectory -ne $target) { throw 'Default command did not preserve existing installation directory' }
    $testState.ExistingPath=''
    $before=$testState.LaunchCount
    $testState.SignatureState='NotSigned'
    & (Join-Path $projectRoot 'distribution/install.ps1')
    if ($testState.LaunchCount -ne $before -or $testState.Prompts -ne 1) { throw 'Unsigned installer did not default to cancellation' }
    foreach ($answer in @('y','Y',' y ','YES','yes','Yes',' yes ')) {
        $testState.Answer=$answer
        $before=$testState.LaunchCount
        & (Join-Path $projectRoot 'distribution/install.ps1')
        if ($testState.LaunchCount -ne ($before+1) -or $testState.ReceivedDirectory -ne $defaultDirectory) { throw ('Confirmed unsigned terminal installation did not run for: '+$answer) }
    }
    foreach ($answer in @('n','N','','no','maybe')) {
        $testState.Answer=$answer
        $before=$testState.LaunchCount
        & (Join-Path $projectRoot 'distribution/install.ps1') -InstallDirectory $target -NoLaunch
        if ($testState.LaunchCount -ne $before) { throw ('Installer did not cancel for: '+$answer) }
    }
    $testState.SignatureState='HashMismatch'
    try { & (Join-Path $projectRoot 'distribution/install.ps1'); throw 'Invalid signature was accepted' }
    catch { if ($_.Exception.Message -notlike '*valid trusted signature*') { throw } }
    if ($testState.Prompts -ne 13) { throw 'Invalid signature checks offered an unsigned override' }
    $testState.SignatureState='Valid'
    $testState.Digest=('0'*64)
    try { & (Join-Path $projectRoot 'distribution/install.ps1'); throw 'Bad hash was accepted' }
    catch { if ($_.Exception.Message -notlike '*checksum verification failed*') { throw } }
    if ($testState.LaunchCount -ne $before) { throw 'An unverified installer was launched' }
    $testState.Digest=(Get-FileHash $fixture -Algorithm SHA256).Hash
    $testState.Failures=2
    $testState.Requests=0
    & (Join-Path $projectRoot 'distribution/install.ps1')
    if ($testState.Requests -ne 3 -or $testState.Sleeps -ne 2) { throw 'Transient connection failures were not retried correctly' }
    foreach ($code in @(404,403,429,500,0)) {
        $testState.Status=$code
        $testState.Failures=4
        $testState.Requests=0
        $before=$testState.LaunchCount
        $expected=if ($code -eq 404) { '*no public stable Kien release*' } elseif ($code -eq 403 -or $code -eq 429) { '*access was denied or the request limit*' } else { '*Unable to check the Kien release*' }
        try { & (Join-Path $projectRoot 'distribution/install.ps1'); throw 'Failed request was accepted' }
        catch { if ($_.Exception.Message -notlike $expected) { throw } }
        $expectedRequests=if ($code -eq 0 -or $code -ge 500) { 3 } else { 1 }
        if ($testState.Requests -ne $expectedRequests -or $testState.LaunchCount -ne $before) { throw ('Invalid failure handling for HTTP '+$code) }
    }
    Write-Output 'PASS release lookup distinguishes missing releases, access limits, and connection failures; transient failures retry at most three times'
    Write-Output 'PASS default terminal install and launch, existing/custom folders, optional Setup UI, unsigned consent/default cancellation, Internet zone, and corrupted installer rejection'
}
finally {
    $resolved=[IO.Path]::GetFullPath($testRoot)
    $allowed=[IO.Path]::GetFullPath((Join-Path $projectRoot 'artifacts'))+'\'
    if (-not $resolved.StartsWith($allowed,[StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe test cleanup target' }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
