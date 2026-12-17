param([switch]$DebugBuild,[switch]$Test,[switch]$Production)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$rustRoot = Join-Path $root '.tools\rust'
$localCargo = Join-Path $rustRoot 'cargo\bin\cargo.exe'

if (Test-Path -LiteralPath $localCargo) {
    $cargo = $localCargo
    $env:RUSTUP_HOME = Join-Path $rustRoot 'rustup'
    $env:CARGO_HOME = Join-Path $rustRoot 'cargo'
    $env:PATH = (Join-Path $env:CARGO_HOME 'bin') + ';' + $env:PATH
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $rustRoot 'rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\rust-lld.exe'
    $native = Join-Path $rustRoot 'native-libs'
    $env:CARGO_ENCODED_RUSTFLAGS = @('-C','linker-flavor=ld.lld','-C','link-self-contained=yes','-L',$native) -join [char]31
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    $arguments = @('build','--offline','--manifest-path',(Join-Path $PSScriptRoot 'Cargo.toml'))
} else {
    $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargoCmd) {
        throw 'Rust toolchain not found. Install Rust (https://rustup.rs) on Windows and ensure cargo is in PATH.'
    }
    $cargo = $cargoCmd.Source
    $arguments = @('build','--manifest-path',(Join-Path $PSScriptRoot 'Cargo.toml'))
}

$dictionary = Join-Path $root 'app\IpaDic'
if (!(Test-Path -LiteralPath (Join-Path $dictionary 'sys.dic'))) {
    & (Join-Path $root 'scripts\Restore-IpaDic.ps1') -Destination $dictionary
}

if ($Production) { $arguments += @('--features','production') }
if ($Test) { $arguments[0] = 'test'; $arguments += '--release' }
elseif (!$DebugBuild) { $arguments += '--release' }

& $cargo @arguments
if ($LASTEXITCODE -ne 0) { throw 'Rust build failed.' }

if (!$Test) {
    $configuration = if ($DebugBuild) {'debug'} else {'release'}
    $output = Join-Path $PSScriptRoot "target\$configuration"
    Copy-Item -LiteralPath $dictionary -Destination $output -Recurse -Force
}
