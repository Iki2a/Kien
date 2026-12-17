param([string]$OutputDirectory = 'artifacts/installer-smoke')
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$outputRoot = [IO.Path]::GetFullPath((Join-Path $projectRoot $OutputDirectory))
if (-not $outputRoot.StartsWith($projectRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Installer test output must remain inside the project.'
}
New-Item -ItemType Directory -Path $outputRoot -Force | Out-Null
$compiler = Join-Path ([Environment]::GetFolderPath('Windows')) 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
$fixture = Join-Path $outputRoot 'FakeEngine.exe'
& $compiler /nologo /target:exe "/out:$fixture" (Join-Path $projectRoot 'Tests/InstallerSmoke/FakeEngine.cs')
if ($LASTEXITCODE -ne 0) { throw 'Installer fixture compilation failed' }
$wizard = Join-Path $outputRoot 'Kien-Setup-Test.exe'
& (Join-Path $PSScriptRoot 'Build-InstallerWizard.ps1') -PayloadPath $fixture -OutputPath $wizard -Version 0.1.0
$runner = Join-Path $outputRoot 'InstallerSmoke.exe'
& $compiler /nologo /target:exe /reference:System.Windows.Forms.dll /reference:System.Drawing.dll "/out:$runner" "/win32manifest:$projectRoot/Installer/installer.manifest" (Join-Path $projectRoot 'Tests/InstallerSmoke/Program.cs') (Join-Path $projectRoot 'Tests/InstallerLocationTests.cs') (Join-Path $projectRoot 'Installer/InstallLocation.cs')
if ($LASTEXITCODE -ne 0) { throw 'Installer test compilation failed' }
& $runner $wizard (Join-Path $outputRoot 'target') (Join-Path $outputRoot 'window.png')
if ($LASTEXITCODE -ne 0) { throw 'Installer wizard test failed' }
