param(
    [ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version = '0.1.0',
    [switch]$DownloadPrevious
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
Push-Location $projectRoot
try {
    $dotnet = if (Test-Path '.dotnet/dotnet.exe') { (Resolve-Path '.dotnet/dotnet.exe').Path } else { 'dotnet' }
    if (Test-Path '.dotnet/dotnet.exe') { $env:DOTNET_ROOT = Join-Path $projectRoot '.dotnet' }
    & $dotnet tool restore
    if ($LASTEXITCODE -ne 0) { throw 'Velopack tool restore failed' }
    & (Join-Path $PSScriptRoot 'Restore-IpaDic.ps1')
    $publishDir = Join-Path $projectRoot 'artifacts/publish-rust'
    $releaseDir = Join-Path $projectRoot 'Releases'
    & (Join-Path $PSScriptRoot 'Build-RustProduction.ps1') -OutputDirectory $publishDir
    if ($DownloadPrevious) {
        & $dotnet tool run vpk download github --repoUrl https://github.com/Iki2a/Kien --outputDir $releaseDir
        if ($LASTEXITCODE -ne 0) { Write-Warning 'Previous release unavailable; packaging a full update.' }
    }
    # Keep the existing identity/channel/entrypoint so installed WPF versions can
    # consume this full Rust update. Native code has no .NET runtime prerequisite.
    & $dotnet tool run vpk pack --packId Kien --packVersion $Version --packDir $publishDir --mainExe Kien.exe --packTitle Kien --packAuthors Iki2a --icon (Join-Path $projectRoot 'Assets/Brand/kien.ico') --runtime win-x64 --channel win --delta None --noPortable --outputDir $releaseDir
    if ($LASTEXITCODE -ne 0) { throw 'Installer packaging failed' }
    # Add a native Windows folder picker around Velopack's install engine.
    # Only the wizard is exposed as the public installer; Velopack still owns
    # shortcuts, uninstall registration, and updates in the chosen directory.
    $generatedSetup = Join-Path $releaseDir 'Kien-win-Setup.exe'
    if (Test-Path $generatedSetup) {
        & (Join-Path $PSScriptRoot 'Build-InstallerWizard.ps1') -PayloadPath $generatedSetup -OutputPath (Join-Path $releaseDir 'Kien-Setup.exe') -Version $Version
        Remove-Item -LiteralPath $generatedSetup
        $assetsPath = Join-Path $releaseDir 'assets.win.json'
        $assets = Get-Content -LiteralPath $assetsPath -Raw | ConvertFrom-Json
        foreach ($asset in $assets) {
            if ($asset.RelativeFileName -eq 'Kien-win-Setup.exe') { $asset.RelativeFileName = 'Kien-Setup.exe' }
        }
        [IO.File]::WriteAllText($assetsPath, (ConvertTo-Json -InputObject @($assets) -Compress))
    }
    Write-Output "Installer: $releaseDir\Kien-Setup.exe"
}
finally { Pop-Location }
