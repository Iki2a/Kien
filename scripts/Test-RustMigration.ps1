param(
    [Parameter(Mandatory)][string]$PreviousPackage,
    [Parameter(Mandatory)][string]$NewPackage,
    [Parameter(Mandatory)][string]$UpdateExecutable
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$testRoot = Join-Path $root ('artifacts/migration-' + [Guid]::NewGuid().ToString('N'))
$current = Join-Path $testRoot 'current'
$packages = Join-Path $testRoot 'packages'
New-Item -ItemType Directory -Path $current,$packages -Force | Out-Null
# Portable fixture uses the real apply engine without touching installed shortcuts
# or uninstall registration. No application is launched by the test.
[IO.File]::WriteAllText((Join-Path $testRoot '.portable'), '')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$old = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $PreviousPackage))
try {
    foreach ($entry in $old.Entries) {
        if (!$entry.FullName.StartsWith('lib/app/') -or $entry.FullName.EndsWith('/')) { continue }
        $destination = [IO.Path]::GetFullPath((Join-Path $current $entry.FullName.Substring(8)))
        if (!$destination.StartsWith($current + [IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid package path' }
        New-Item -ItemType Directory -Path (Split-Path $destination -Parent) -Force | Out-Null
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$destination,$true)
    }
} finally { $old.Dispose() }
if (!(Test-Path (Join-Path $current 'Kien.dll'))) { throw 'Migration fixture must be the WPF app' }
Copy-Item -LiteralPath $PreviousPackage -Destination $packages
$newPath = Join-Path $packages ([IO.Path]::GetFileName($NewPackage))
Copy-Item -LiteralPath $NewPackage -Destination $newPath
$engine = Join-Path $testRoot 'Update.exe'
Copy-Item -LiteralPath $UpdateExecutable -Destination $engine
$engineArgs = @('apply','--rootDir',('"{0}"' -f $testRoot),'--package',('"{0}"' -f $newPath),'--norestart','--silent','--log',('"{0}"' -f (Join-Path $testRoot 'apply.log')))
$process = Start-Process -FilePath $engine -ArgumentList $engineArgs -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "Native migration engine failed: $testRoot/apply.log (exit $($process.ExitCode))" }
[xml]$manifest = Get-Content -LiteralPath (Join-Path $current 'sq.version') -Raw
if ($manifest.package.metadata.id -ne 'Kien' -or $manifest.package.metadata.mainExe -ne 'Kien.exe') { throw 'Kien identity was not preserved' }
if ($manifest.package.metadata.runtimeDependencies) { throw 'Rust update unexpectedly requires .NET' }
if (Test-Path (Join-Path $current 'Kien.dll')) { throw 'WPF files remain in the current app directory' }
$new = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $NewPackage))
try {
    $expected = Join-Path $testRoot 'expected.exe'
    [IO.Compression.ZipFileExtensions]::ExtractToFile($new.GetEntry('lib/app/Kien.exe'),$expected,$true)
    if ((Get-FileHash $expected).Hash -ne (Get-FileHash (Join-Path $current 'Kien.exe')).Hash) { throw 'Installed Rust executable differs from the new package' }
} finally { $new.Dispose() }
Write-Output "PASS WPF to Rust update: Kien $($manifest.package.metadata.version), same entrypoint, no .NET payload. Fixture: $testRoot"
