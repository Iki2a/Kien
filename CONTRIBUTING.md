# Contributing to Kien

Thanks for your interest in contributing to Kien!

## Development Setup

1. **Install Rust** on Windows 10/11 (64-bit) using [rustup](https://rustup.rs/) (`stable-msvc` toolchain).
2. **Clone the repository:**
   ```powershell
   git clone https://github.com/Iki2a/Kien.git
   cd Kien
   ```
3. **Restore the offline Japanese IPADIC dictionary** (needed for Japanese lyric romanization and tests):
   ```powershell
   ./scripts/Restore-IpaDic.ps1
   ```
4. **Build and test:**
   ```powershell
   ./rust-prototype/build.ps1 -Test
   ./rust-prototype/build.ps1
   ```

## Repository Layout

- `rust-prototype/` — Native Rust application (Direct2D / DirectWrite / DirectComposition UI, WinRT/Win32 platform services, Velopack updater).
- `Installer/` — Lightweight Windows folder-picker wizard wrapping the Velopack installer.
- `distribution/` — PowerShell terminal installation helper (`install.ps1`).
- `scripts/` — Build, packaging, IPADIC restore, and smoke-test scripts.
- `Assets/Brand/` — App icons and mascot artwork.
- `ThirdParty/` — Third-party license notices bundled with releases.

## Pull Request Guidelines

- Keep changes focused and minimal; avoid unrelated refactors.
- Run formatting and tests before opening a PR:
  ```powershell
  cargo fmt --manifest-path rust-prototype/Cargo.toml
  ./rust-prototype/build.ps1 -Test
  ```
- If you touch `Installer/` or `distribution/install.ps1`, also run:
  ```powershell
  ./scripts/Test-InstallerWizard.ps1
  ./Tests/CliInstaller.Tests.ps1
  ```
- For UI changes, include before/after screenshots in your PR description.

## Licensing

By contributing to Kien, you agree that your contributions will be licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)** as specified in [LICENSE](LICENSE).
