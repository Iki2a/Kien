param(
    [Parameter(Mandatory)][string]$PayloadPath,
    [Parameter(Mandatory)][string]$OutputPath,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$payload = (Resolve-Path -LiteralPath $PayloadPath).Path
$output = [IO.Path]::GetFullPath($OutputPath)
$staging = Join-Path $projectRoot 'artifacts/installer'
New-Item -ItemType Directory -Path $staging -Force | Out-Null
$embeddedPayload = Join-Path $staging 'Kien-Engine.exe'
Copy-Item -LiteralPath $payload -Destination $embeddedPayload -Force
$versionSource = Join-Path $staging 'AssemblyVersion.cs'
[IO.File]::WriteAllText($versionSource, "[assembly: System.Reflection.AssemblyVersion(`"$Version.0`")]`n[assembly: System.Reflection.AssemblyFileVersion(`"$Version.0`")]`n")
$windowsDirectory = [Environment]::GetFolderPath('Windows')
$compiler = Join-Path $windowsDirectory 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
if (-not (Test-Path -LiteralPath $compiler)) { throw '.NET Framework C# compiler is required to build the installer wizard.' }
& $compiler /nologo /target:winexe /platform:anycpu /optimize+ /warnaserror+ "/out:$output" "/resource:$embeddedPayload,Kien.InstallerPayload" "/win32manifest:$projectRoot/Installer/installer.manifest" "/win32icon:$projectRoot/Assets/Brand/kien.ico" /reference:System.Windows.Forms.dll /reference:System.Drawing.dll (Join-Path $projectRoot 'Installer/Bootstrapper.cs') (Join-Path $projectRoot 'Installer/InstallLocation.cs') $versionSource
if ($LASTEXITCODE -ne 0) { throw 'Installer wizard compilation failed' }
Write-Output "Installer wizard: $output"
