param([Parameter(Mandatory)][string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$stage = [IO.Path]::GetFullPath($OutputDirectory)
if ($stage -ne (Join-Path $root 'artifacts/publish-rust')) { throw 'Unexpected Rust staging directory' }
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Push-Location $root
try {
    $dictionary = Join-Path $root 'app/IpaDic'
    if (!(Test-Path -LiteralPath (Join-Path $dictionary 'sys.dic'))) {
        & (Join-Path $PSScriptRoot 'Restore-IpaDic.ps1') -Destination $dictionary
    }
    if (!(Test-Path -LiteralPath (Join-Path $dictionary 'sys.dic'))) { throw 'IPADIC dictionary missing; run scripts/Restore-IpaDic.ps1 first' }
    # Test executables live in release/deps. Give them the same offline data as
    # the packaged app instead of relying on language packs on the build machine.
    $testBinaryDirectory = Join-Path $root 'rust-prototype/target/release/deps'
    New-Item -ItemType Directory -Path $testBinaryDirectory -Force | Out-Null
    $testDictionary = Join-Path $testBinaryDirectory 'IpaDic'
    if (Test-Path -LiteralPath $testDictionary) { Remove-Item -LiteralPath $testDictionary -Recurse -Force }
    Copy-Item -LiteralPath $dictionary -Destination $testDictionary -Recurse -Force
    $localCargo = Join-Path $root '.tools/rust/cargo/bin/cargo.exe'
    if (Test-Path -LiteralPath $localCargo) {
        & (Join-Path $root 'rust-prototype/build.ps1') -Production -Test
        & (Join-Path $root 'rust-prototype/build.ps1') -Production
        $cargo = $localCargo
        $metadataArgs = @('--offline')
    } else {
        $cargo = 'cargo'
        $metadataArgs = @()
        # Static MSVC CRT: end users do not need .NET or a VC runtime installer.
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
        & $cargo test --locked --release --features production --manifest-path rust-prototype/Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'Rust production tests failed' }
        & $cargo build --locked --release --features production --manifest-path rust-prototype/Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'Rust production build failed' }
    }
    Copy-Item -LiteralPath 'rust-prototype/target/release/kien-rust.exe' -Destination (Join-Path $stage 'Kien.exe')
    Copy-Item -LiteralPath $dictionary -Destination $stage -Recurse
    Copy-Item -LiteralPath (Join-Path $root 'ThirdParty') -Destination $stage -Recurse
    $licenseDir = Join-Path $stage 'licenses'
    New-Item -ItemType Directory -Path $licenseDir -Force | Out-Null
    $metadataText = & $cargo metadata --locked @metadataArgs --format-version 1 --manifest-path rust-prototype/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'Cannot collect dependency notices' }
    $metadata = $metadataText | ConvertFrom-Json
    $notices = [Collections.Generic.List[string]]::new()
    foreach ($package in $metadata.packages | Where-Object source) {
        $notices.Add("$($package.name) $($package.version) | $($package.license) | $($package.repository)")
        $packageDir = Split-Path $package.manifest_path -Parent
        $licenseFiles = @(Get-ChildItem -LiteralPath $packageDir -File | Where-Object Name -Match '^(LICENSE|COPYING|NOTICE|AUTHORS)([.\-_]|$)')
        if ($package.license_file) {
            $licenseFiles += Get-Item -LiteralPath (Join-Path $packageDir $package.license_file)
        }
        foreach ($file in $licenseFiles | Sort-Object FullName -Unique) {
            Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $licenseDir "$($package.name)-$($package.version)-$($file.Name).txt")
        }
    }
    [IO.File]::WriteAllLines((Join-Path $licenseDir 'DEPENDENCIES.txt'), $notices)
    if (Test-Path (Join-Path $stage 'Kien.dll')) { throw 'Rust package unexpectedly contains the WPF runtime' }
    Write-Output "Native Rust production payload: $stage"
} finally { Pop-Location }
