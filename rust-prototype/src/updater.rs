//! Native installed-app updates. Portable previews never touch the public channel.
use crate::{model::Event, runtime::UiSender};
use std::{
    path::Path,
    sync::{mpsc, Arc},
    time::Duration,
};
use velopack::{
    bundle::Manifest,
    sources::{HttpSource, UpdateSource},
    HttpOptions, UpdateCheck, UpdateManager, VelopackAsset, VelopackAssetFeed,
};

const REPOSITORY: &str = "https://github.com/Iki2a/Kien";
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

fn asset_base(asset: &VelopackAsset) -> Result<String, velopack::Error> {
    if asset.PackageId != "Kien"
        || asset.Version.is_empty()
        || !asset
            .Version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
        || asset.FileName.is_empty()
        || asset.FileName.contains(['/', '\\', ':'])
        || asset.FileName == "."
        || asset.FileName == ".."
    {
        return Err(velopack::Error::Other("Invalid Kien update asset".into()));
    }
    Ok(format!("{REPOSITORY}/releases/download/v{}", asset.Version))
}
struct ReleaseSource;
impl UpdateSource for ReleaseSource {
    fn get_release_feed(
        &self,
        channel: &str,
        _: &Manifest,
        _: &str,
    ) -> Result<VelopackAssetFeed, velopack::Error> {
        if !channel
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(velopack::Error::Other("Invalid channel".into()));
        }
        let json = crate::net::json(&format!(
            "{REPOSITORY}/releases/latest/download/releases.{channel}.json"
        ))
        .map_err(velopack::Error::Other)?;
        let feed: VelopackAssetFeed = serde_json::from_value(json)?;
        for asset in &feed.Assets {
            asset_base(asset)?;
        }
        Ok(feed)
    }
    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        path: &Path,
        progress: Option<mpsc::Sender<i16>>,
    ) -> Result<(), velopack::Error> {
        // Pin to the feed's version; SDK streams to disk and verifies package hashes.
        let source = HttpSource::new_with_options(
            asset_base(asset)?,
            HttpOptions {
                TimeoutMilliseconds: 300_000,
                ..Default::default()
            },
        );
        source.download_release_entry(asset, path, progress)
    }
}
enum Command {
    Check,
    SetAutomatic(bool),
    Stop,
}
fn installed_manager() -> Option<UpdateManager> {
    UpdateManager::new(ReleaseSource, None, None)
        .ok()
        .filter(|manager| manager.get_app_id() == "Kien")
}
pub fn display_version() -> String {
    installed_manager().map_or_else(
        || format!("Prototype v{}", env!("CARGO_PKG_VERSION")),
        |manager| format!("v{}", manager.get_current_version_as_string()),
    )
}
pub struct Updater {
    manager: Option<UpdateManager>,
    commands: mpsc::Sender<Command>,
    ui: UiSender,
}
impl Updater {
    pub fn start(ui: UiSender, auto_update: bool) -> Arc<Self> {
        let manager = installed_manager();
        let (tx, rx) = mpsc::channel();
        let updater = Arc::new(Self {
            manager: manager.clone(),
            commands: tx,
            ui: ui.clone(),
        });
        if let Some(manager) = manager {
            std::thread::spawn(move || {
                let mut automatic = auto_update;
                let mut delay = automatic.then_some(Duration::from_secs(30));
                loop {
                    let incoming = match delay {
                        Some(wait) => match rx.recv_timeout(wait) {
                            Ok(command) => Some(command),
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        },
                        None => match rx.recv() {
                            Ok(command) => Some(command),
                            Err(_) => break,
                        },
                    };
                    let manual = match incoming {
                        Some(Command::Check) => true,
                        Some(Command::SetAutomatic(enabled)) => {
                            automatic = enabled;
                            delay = enabled.then_some(Duration::from_secs(30));
                            continue;
                        }
                        Some(Command::Stop) => break,
                        None => false,
                    };
                    delay = automatic.then_some(CHECK_INTERVAL);
                    let result = (|| -> Result<bool, velopack::Error> {
                        if manual && manager.get_update_pending_restart().is_some() {
                            return Ok(true);
                        }
                        if let UpdateCheck::UpdateAvailable(update) = manager.check_for_updates()? {
                            if manual {
                                ui.send(Event::Update("Downloading 0%".into()));
                                let (ptx, prx) = mpsc::channel::<i16>();
                                let progress_ui = ui.clone();
                                let relay = std::thread::spawn(move || {
                                    let mut last = 0;
                                    while let Ok(pct) = prx.recv() {
                                        let pct = pct.clamp(0, 100);
                                        if pct != last {
                                            last = pct;
                                            progress_ui
                                                .send(Event::Update(format!("Downloading {pct}%")));
                                        }
                                    }
                                });
                                let download = manager.download_updates(&update, Some(ptx));
                                let _ = relay.join();
                                download?;
                            } else {
                                manager.download_updates(&update, None)?;
                            }
                            return Ok(true);
                        }
                        Ok(manager.get_update_pending_restart().is_some())
                    })();
                    match result {
                        Ok(true) if manual => ui.send(Event::ApplyUpdate),
                        Ok(false) if manual => ui.send(Event::Update("Kien is up to date.".into())),
                        Err(error) => {
                            let _ = std::fs::write(
                                crate::model::data_dir().join("update-error.txt"),
                                error.to_string(),
                            );
                            if manual {
                                ui.send(Event::Update(
                                    "Unable to check for updates. Please try again.".into(),
                                ));
                            }
                        }
                        _ => {}
                    }
                }
            });
        }
        updater
    }
    pub fn check(&self) {
        if self.manager.is_none() {
            self.ui.send(Event::Update(
                "Automatic updates are available in the installed version of Kien.".into(),
            ));
            return;
        }
        self.ui
            .send(Event::Update("Checking for updates...".into()));
        let _ = self.commands.send(Command::Check);
    }
    pub fn set_automatic(&self, enabled: bool) {
        let _ = self.commands.send(Command::SetAutomatic(enabled));
    }
    pub fn prepare_restart(&self) -> Result<bool, String> {
        let Some(manager) = &self.manager else {
            return Ok(false);
        };
        let Some(asset) = manager.get_update_pending_restart() else {
            return Ok(false);
        };
        manager
            .wait_exit_then_apply_updates(&asset, true, true, ["--startup"])
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_installed_update_validates_hash_and_survives_manager_restart() {
        use sha2::{Digest, Sha256};
        use std::{fs, io::Write, path::PathBuf};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/updater-fixtures")
            .join(format!("{}-{}", std::process::id(), crate::model::now_ms()));
        let current = root.join("current");
        let packages = root.join("packages");
        let feed = root.join("feed");
        for path in [&current, &packages, &feed] {
            fs::create_dir_all(path).unwrap();
        }
        let manifest = |v: &str| {
            format!("<package><metadata><id>Kien</id><version>{v}</version><title>Kien</title><mainExe>Kien.exe</mainExe><os>win</os><channel>win</channel></metadata></package>")
        };
        let manifest_path = current.join("sq.version");
        fs::write(&manifest_path, manifest("0.1.0")).unwrap();
        let update_exe = root.join("Update.exe");
        fs::write(&update_exe, []).unwrap();
        let file = "Kien-0.2.0-full.nupkg";
        let mut zip = zip::ZipWriter::new(fs::File::create(feed.join(file)).unwrap());
        zip.start_file("Kien.nuspec", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(manifest("0.2.0").as_bytes()).unwrap();
        zip.finish().unwrap();
        let bytes = fs::read(feed.join(file)).unwrap();
        let asset = VelopackAsset {
            PackageId: "Kien".into(),
            Version: "0.2.0".into(),
            Type: "Full".into(),
            FileName: file.into(),
            SHA256: Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            Size: bytes.len() as u64,
            ..Default::default()
        };
        fs::write(
            feed.join("releases.win.json"),
            serde_json::to_vec(&VelopackAssetFeed {
                Assets: vec![asset],
            })
            .unwrap(),
        )
        .unwrap();
        let locator = velopack::locator::VelopackLocatorConfig {
            RootAppDir: root,
            UpdateExePath: update_exe,
            PackagesDir: packages,
            ManifestPath: manifest_path,
            CurrentBinaryDir: current,
            IsPortable: false,
        };
        let manager = UpdateManager::new(
            velopack::sources::FileSource::new(&feed),
            None,
            Some(locator.clone()),
        )
        .unwrap();
        let UpdateCheck::UpdateAvailable(update) = manager.check_for_updates().unwrap() else {
            panic!("Expected a newer update")
        };
        let mut bad = (*update).clone();
        bad.TargetFullRelease.SHA256 = "00".repeat(32);
        assert!(manager.download_updates(&bad, None).is_err());
        assert!(manager.get_update_pending_restart().is_none());
        manager.download_updates(&update, None).unwrap();
        assert_eq!(
            manager.get_update_pending_restart().unwrap().Version,
            "0.2.0"
        );
        drop(manager);
        let restarted = UpdateManager::new(
            velopack::sources::FileSource::new(feed),
            None,
            Some(locator),
        )
        .unwrap();
        assert_eq!(
            restarted.get_update_pending_restart().unwrap().Version,
            "0.2.0"
        );
    }
    #[test]
    fn updates_are_pinned_and_reject_path_or_package_substitution() {
        let mut asset = VelopackAsset {
            PackageId: "Kien".into(),
            Version: "0.2.0".into(),
            FileName: "Kien-0.2.0-full.nupkg".into(),
            ..Default::default()
        };
        assert_eq!(
            asset_base(&asset).unwrap(),
            format!("{REPOSITORY}/releases/download/v0.2.0")
        );
        for bad in [
            "../other.exe",
            "..\\other.exe",
            "https://example.com/app",
            "C:other.exe",
        ] {
            asset.FileName = bad.into();
            assert!(asset_base(&asset).is_err());
        }
        asset.FileName = "Kien-0.2.0-full.nupkg".into();
        asset.PackageId = "OtherApp".into();
        assert!(asset_base(&asset).is_err());
    }
}
