# Releasing Kien

Repository and releases: https://github.com/Iki2a/Kien

## Automated GitHub Releases

The [release workflow](.github/workflows/release.yml) runs on:
- Pushing a version tag matching `v*` (e.g., `v0.2.1`), or
- Manually triggering **Actions → Build and release Kien → Run workflow** with an optional version number.

It uses the built-in `GITHUB_TOKEN` (`contents: write`) — no external PAT is required.
Unsigned builds are uploaded as **draft** releases; automatic publishing requires valid Authenticode signatures on `Kien.exe`, `Kien-Engine.exe`, and `Kien-Setup.exe`.

## Building an Installer Locally

Install Rust (`stable-msvc`) and the .NET 8 SDK on Windows (used only for the pinned Velopack packaging tool `vpk`), then run:

```powershell
./scripts/Build-Release.ps1 -Version 0.2.0 -DownloadPrevious
```

The generated installer is `Releases/Kien-Setup.exe`. The installed app payload is native Rust and does not require the .NET 8 Desktop Runtime.

- `scripts/Restore-IpaDic.ps1` fetches the offline IPADIC dictionary into `app/IpaDic`.
- `scripts/Build-InstallerWizard.ps1` compiles the folder-picker wrapper (`Installer/`) with Windows' built-in .NET Framework C# compiler (`csc.exe`) and embeds the Velopack setup engine.
- Keep `ThirdParty/`, `licenses/`, and `IpaDic/COPYING` in the release package.

To upload a local build manually with `VPK_TOKEN` set in your environment:

```powershell
dotnet tool run vpk upload github --repoUrl https://github.com/Iki2a/Kien --outputDir Releases --publish --tag v0.2.0 --releaseName 'Kien 0.2.0'
```

Upload both `Kien-Setup.exe` and the generated Velopack `.nupkg` / `releases.win.json` feed files so installed copies can auto-update.

## Terminal Installation

Users can install the latest published stable release via PowerShell using `distribution/install.ps1`:

```powershell
irm https://raw.githubusercontent.com/Iki2a/Kien/main/distribution/install.ps1 | iex
```

With an explicit destination folder:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Iki2a/Kien/main/distribution/install.ps1))) -InstallDirectory 'D:\Apps\Kien'
```

The helper verifies the release's GitHub SHA-256 digest and Authenticode status before running `Kien-Setup.exe`. Draft and prerelease builds are never selected.

## User Updates

Installed copies check `https://github.com/Iki2a/Kien` 30 seconds after startup and every 6 hours thereafter (when automatic updates are enabled). Developer and portable builds outside a Velopack layout never check or apply updates.

Production state lives in `%LOCALAPPDATA%\KienNative`. Local prototype/dev builds keep isolated state in `%LOCALAPPDATA%\KienRustPrototype`.
