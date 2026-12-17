param([string]$Destination)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = if ($Destination) { [IO.Path]::GetFullPath($Destination) } else { Join-Path $root 'app\IpaDic' }
if (Test-Path -LiteralPath (Join-Path $target 'sys.dic')) {
    return
}

$candidates = @(
    (Join-Path $root '.nuget\libnmecab.ipadicbin\0.10.0\content\IpaDic')
)
if ($env:NUGET_PACKAGES) {
    $candidates += Join-Path $env:NUGET_PACKAGES 'libnmecab.ipadicbin\0.10.0\content\IpaDic'
}
if ($env:USERPROFILE) {
    $candidates += Join-Path $env:USERPROFILE '.nuget\packages\libnmecab.ipadicbin\0.10.0\content\IpaDic'
}

foreach ($candidate in $candidates) {
    if (Test-Path -LiteralPath (Join-Path $candidate 'sys.dic')) {
        New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
        Copy-Item -LiteralPath $candidate -Destination $target -Recurse -Force
        Write-Output "Restored IPADIC from local cache: $target"
        return
    }
}

[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$url = 'https://api.nuget.org/v3-flatcontainer/libnmecab.ipadicbin/0.10.0/libnmecab.ipadicbin.0.10.0.nupkg'
$tempDir = Join-Path ([IO.Path]::GetTempPath()) ('KienIpaDic-' + [Guid]::NewGuid().ToString('N'))
$package = Join-Path $tempDir 'ipadic.nupkg'
New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
try {
    Write-Output 'Downloading IPADIC dictionary (LibNMeCab.IpaDicBin 0.10.0) from NuGet...'
    Invoke-WebRequest -Uri $url -OutFile $package -UseBasicParsing
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    New-Item -ItemType Directory -Path $target -Force | Out-Null
    $archive = [IO.Compression.ZipFile]::OpenRead($package)
    try {
        foreach ($entry in $archive.Entries) {
            $normalized = $entry.FullName.Replace('\', '/')
            if (-not $normalized.StartsWith('content/IpaDic/', [StringComparison]::OrdinalIgnoreCase) -or $normalized.EndsWith('/')) {
                continue
            }
            $relative = $normalized.Substring('content/IpaDic/'.Length)
            $outPath = [IO.Path]::GetFullPath((Join-Path $target $relative))
            if (-not $outPath.StartsWith($target + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
                throw "Unexpected archive entry: $normalized"
            }
            New-Item -ItemType Directory -Path (Split-Path -Parent $outPath) -Force | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $outPath, $true)
        }
    }
    finally {
        $archive.Dispose()
    }
    if (-not (Test-Path -LiteralPath (Join-Path $target 'sys.dic'))) {
        throw 'IPADIC archive did not contain sys.dic.'
    }
    Write-Output "Restored IPADIC dictionary to $target"
}
finally {
    if (Test-Path -LiteralPath $tempDir) {
        Remove-Item -LiteralPath $tempDir -Recurse -Force
    }
}
