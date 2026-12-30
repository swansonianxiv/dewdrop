use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use reqwest::Url;
use rustix::fs::{Mode, OFlags};
use serde::{Deserialize, Serialize};
use tempfile::TempPath;

use super::detect::{DetectedInstallation, detect_dqx_in_prefix, metadata, real_dir, regular_file};
use crate::http::{Client, Size};
use crate::{
    CoreError, Result,
    archive::{self, ArchiveFormat, ArchiveLimits},
    config::{self, LoadOutcome},
    hash::sha256_file,
    lock::PrefixLock,
    paths::{AppPaths, fd_path, is_protected_path, open_beneath, open_root},
    prefix::deps::{DiskSpaceStatus, available_disk_bytes, classify_disk_space},
    runtime::{CompatibilityBackend, LaunchRequest, ProcessRunner, ProtonVerb, SpawnSpec},
};

pub const DQX_TRIAL_URL: &str = "https://download.dqx.jp/dqlaunc/DQXInstaller_ft.zip";
pub const DQX_TRIAL_BASELINE_BYTES: u64 = 2_980_288_520;
pub const DQX_TRIAL_MAX_DOWNLOAD_BYTES: u64 = 6 * 1024 * 1024 * 1024;
const ZIP_NAME: &str = "DQXInstaller_ft.zip";
const WRAPPER_DIR: &str = "DQX_Trial_Installer";
const WRAPPER: &str = "DQXInstaller_ft.exe";

#[derive(Debug, Clone, Serialize)]
pub struct TrialDownloadResult {
    pub zip_path: PathBuf,
    pub extracted_dir: PathBuf,
    pub installer_exe: PathBuf,
    /// Zero for a pre-extracted installer without a ZIP or observation record.
    pub bytes: u64,
    /// Observed ZIP digest, empty if unavailable. This is not a vendor signature.
    pub observed_sha256: String,
    pub matches_baseline_size: bool,
    pub reused_cache: bool,
}

impl TrialDownloadResult {
    pub fn warning(&self) -> Option<&'static str> {
        if self.observed_sha256.is_empty() {
            Some("Pre-extracted installer only. Trial ZIP size and SHA-256 unavailable.")
        } else if !self.matches_baseline_size {
            Some(
                "Trial ZIP size differs from December 2026. Square Enix may have updated the installer.",
            )
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct InstallLaunchOptions {
    pub dxvk_device_filter: Option<String>,
    pub dri_prime: Option<String>,
    pub use_gamescope: bool,
    pub gamescope_resolution: Option<(u32, u32)>,
    pub locale: Option<String>,
    pub allow_low_disk: bool,
}

impl Default for InstallLaunchOptions {
    fn default() -> Self {
        Self {
            dxvk_device_filter: None,
            dri_prime: None,
            use_gamescope: false,
            gamescope_resolution: None,
            locale: Some(crate::runtime::DQX_JAPANESE_LOCALE.into()),
            allow_low_disk: false,
        }
    }
}

#[derive(Clone, Copy)]
enum DownloadPolicy {
    Production,
    #[cfg(test)]
    Loopback,
}

impl DownloadPolicy {
    fn allows(self, url: &Url) -> bool {
        if !url.username().is_empty() || url.password().is_some() {
            return false;
        }
        match self {
            Self::Production => {
                url.scheme() == "https"
                    && url.port().is_none()
                    && url.host_str() == Some("download.dqx.jp")
            }
            #[cfg(test)]
            Self::Loopback => url.scheme() == "http" && url.host_str() == Some("127.0.0.1"),
        }
    }
}

async fn download(dir: &Path, url: &str, policy: DownloadPolicy, limit: u64) -> Result<TempPath> {
    let client = Client::new(
        20,
        60,
        5,
        move |url| policy.allows(url),
        CoreError::TrialDownload,
    )?;
    let request = client.get(url)?;
    let (file, part) = tempfile::Builder::new()
        .suffix(".part")
        .tempfile_in(dir)?
        .into_parts();
    client
        .download_to_file(
            request,
            Size::AtMost(limit, CoreError::TrialTooLarge { limit }),
            file,
        )
        .await?;
    Ok(part)
}

#[derive(Serialize, Deserialize)]
struct Observation {
    bytes: u64,
    sha256: String,
}

impl Observation {
    fn tree(&self, downloads: &Path) -> Result<PathBuf> {
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(CoreError::InvalidDigest(64));
        }
        Ok(downloads.join(format!("trial-{}", self.sha256)))
    }
}

fn find_wrapper(tree: &Path) -> Result<PathBuf> {
    if real_dir(tree)? {
        for dir in [tree.join(WRAPPER_DIR), tree.to_owned()] {
            if real_dir(&dir)?
                && let Some(exe) = regular_file(dir.join(WRAPPER))?
            {
                return Ok(exe);
            }
        }
    }
    Err(CoreError::TrialInstallerMissing(
        tree.join(WRAPPER_DIR).join(WRAPPER),
    ))
}

fn check_local_zip(path: Option<&Path>) -> Result<()> {
    if let Some(path) = path
        && is_protected_path(path, false)
    {
        return Err(CoreError::InvalidPath(path.into()));
    }
    Ok(())
}

fn open_trial_zip(path: &Path) -> Result<File> {
    let absolute = std::path::absolute(path)?;
    let invalid = || CoreError::InvalidPath(path.into());
    let parent = open_root(absolute.parent().ok_or_else(invalid)?, OFlags::PATH)?;
    // An alias above the selected directory must not disguise a protected location.
    if is_protected_path(&std::fs::read_link(fd_path(&parent))?, false) {
        return Err(invalid());
    }
    Ok(open_beneath(
        &parent,
        Path::new(absolute.file_name().ok_or_else(invalid)?),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )?)
}

fn prepare(
    paths: &AppPaths,
    local_zip: Option<PathBuf>,
    part: Option<TempPath>,
) -> Result<TrialDownloadResult> {
    check_local_zip(local_zip.as_deref())?;
    let downloads = paths.downloads_dir();
    // Serialize cache publication, hashing and extraction across profiles. Keep
    // different ZIP versions in separate trees so a running wrapper keeps its Bin/.
    let lock = File::open(&downloads)?;
    lock.lock()?;
    let reused_cache = local_zip.is_none() && part.is_none();
    let zip_path = local_zip.unwrap_or_else(|| downloads.join(ZIP_NAME));
    let record = paths.manifests_dir().join("trial-installer.json");
    if let Some(part) = part {
        part.persist(&zip_path).map_err(|e| e.error)?;
    }
    let (installer_exe, observation) = match metadata(&zip_path)? {
        Some(meta) if meta.is_file() => {
            // Keep the same inode pinned across the independent hash and ZIP readers.
            let file = open_trial_zip(&zip_path)?;
            let pinned = fd_path(&file);
            let meta = file.metadata()?;
            if !meta.is_file() {
                return Err(CoreError::InvalidPath(zip_path));
            }
            let bytes = meta.len();
            if bytes > DQX_TRIAL_MAX_DOWNLOAD_BYTES {
                return Err(CoreError::TrialTooLarge {
                    limit: DQX_TRIAL_MAX_DOWNLOAD_BYTES,
                });
            }
            let observation = Observation {
                bytes,
                sha256: sha256_file(&pinned)?,
            };
            let tree = observation.tree(&downloads)?;
            if metadata(&tree)?.is_none() {
                archive::extract_safely(
                    &pinned,
                    &tree,
                    ArchiveFormat::Zip,
                    ArchiveLimits::new(8 << 30, 100_000),
                )?;
            }
            let exe = find_wrapper(&tree)?;
            config::save_state(&record, &observation)?;
            (exe, observation)
        }
        None if reused_cache => {
            match config::load_state::<Observation>(&record)? {
                Some(
                    LoadOutcome::Loaded(obs) | LoadOutcome::RecoveredFromBackup { config: obs, .. },
                ) => (find_wrapper(&obs.tree(&downloads)?)?, obs),
                None => {
                    // Support manually pre-extracted trial media in offline mode.
                    let dir = downloads.join(WRAPPER_DIR);
                    let exe = if metadata(&dir)?.is_some() {
                        find_wrapper(&dir)?
                    } else {
                        find_wrapper(&paths.cache_dir.join(WRAPPER_DIR))?
                    };
                    (
                        exe,
                        Observation {
                            bytes: 0,
                            sha256: String::new(),
                        },
                    )
                }
            }
        }
        _ => return Err(CoreError::InvalidPath(zip_path)),
    };
    let trial = TrialDownloadResult {
        zip_path,
        extracted_dir: installer_exe
            .parent()
            .expect("wrapper is inside extraction directory")
            .into(),
        installer_exe,
        bytes: observation.bytes,
        observed_sha256: observation.sha256,
        matches_baseline_size: observation.bytes == DQX_TRIAL_BASELINE_BYTES,
        reused_cache,
    };
    if let Some(warning) = trial.warning() {
        tracing::warn!(
            bytes = trial.bytes,
            baseline = DQX_TRIAL_BASELINE_BYTES,
            "{warning}"
        );
    }
    Ok(trial)
}

pub struct InstallCoordinator {
    paths: Arc<AppPaths>,
}

impl InstallCoordinator {
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths: Arc::new(paths),
        }
    }

    pub fn check_disk_for_install(
        prefix_dir: &Path,
        allow_low_disk: bool,
    ) -> Result<DiskSpaceStatus> {
        check_space(available_disk_bytes(prefix_dir), allow_low_disk)
    }

    pub async fn prepare_trial_installer(
        &self,
        local_zip: Option<&Path>,
        skip_download: bool,
    ) -> Result<TrialDownloadResult> {
        check_local_zip(local_zip)?;
        let paths = self.paths.clone();
        let downloads = paths.downloads_dir();
        crate::paths::create_private_dir_all(&downloads)?;
        if !real_dir(&downloads)? {
            return Err(CoreError::InvalidPath(downloads));
        }
        let part = if local_zip.is_none() && !skip_download {
            Some(
                download(
                    &downloads,
                    DQX_TRIAL_URL,
                    DownloadPolicy::Production,
                    DQX_TRIAL_MAX_DOWNLOAD_BYTES,
                )
                .await?,
            )
        } else {
            None
        };
        let local_zip = local_zip.map(Path::to_owned);
        tokio::task::spawn_blocking(move || prepare(&paths, local_zip, part))
            .await
            .map_err(io::Error::other)?
    }

    pub fn build_trial_install_spec(
        backend: &dyn CompatibilityBackend,
        prefix_dir: &Path,
        installer_exe: &Path,
        opts: &InstallLaunchOptions,
    ) -> Result<SpawnSpec> {
        let executable = std::path::absolute(installer_exe)?;
        if is_protected_path(&executable, false)
            || !executable
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            || !metadata(&executable)?.is_some_and(|m| m.is_file())
            || is_protected_path(&executable.canonicalize()?, false)
        {
            return Err(CoreError::InvalidInstaller(executable));
        }
        backend.build_launch_spec(&LaunchRequest {
            cwd: executable.parent().map(Path::to_owned),
            executable,
            prefix_dir: prefix_dir.into(),
            proton_verb: ProtonVerb::WaitForExitAndRun,
            dxvk_device_filter: opts.dxvk_device_filter.clone(),
            dri_prime: opts.dri_prime.clone(),
            use_gamescope: opts.use_gamescope,
            gamescope_resolution: opts.gamescope_resolution,
            locale: opts.locale.clone(),
            ..Default::default()
        })
    }

    pub fn build_expansion_install_spec(
        backend: &dyn CompatibilityBackend,
        prefix_dir: &Path,
        expansion_exe: &Path,
        opts: &InstallLaunchOptions,
    ) -> Result<SpawnSpec> {
        if detect_dqx_in_prefix(prefix_dir)?.is_none() {
            return Err(CoreError::BaseGameNotInstalled {
                prefix: prefix_dir.into(),
            });
        }
        Self::build_trial_install_spec(backend, prefix_dir, expansion_exe, opts)
    }

    pub fn run_trial_install(
        &self,
        backend: &dyn CompatibilityBackend,
        runner: &dyn ProcessRunner,
        prefix_dir: &Path,
        installer_exe: &Path,
        opts: &InstallLaunchOptions,
    ) -> Result<DetectedInstallation> {
        if metadata(prefix_dir)?.is_some_and(|meta| !meta.is_dir()) {
            return Err(CoreError::InvalidPath(prefix_dir.into()));
        }
        Self::check_disk_for_install(prefix_dir, opts.allow_low_disk)?;
        let _lock = PrefixLock::acquire(prefix_dir)?;
        let spec = Self::build_trial_install_spec(backend, prefix_dir, installer_exe, opts)?;
        run_installer(runner, &spec)?;
        detect_dqx_in_prefix(prefix_dir)?.ok_or_else(|| CoreError::InstallationNotDetected {
            prefix: prefix_dir.into(),
        })
    }

    pub fn run_expansion_install(
        &self,
        backend: &dyn CompatibilityBackend,
        runner: &dyn ProcessRunner,
        prefix_dir: &Path,
        expansion_exe: &Path,
        opts: &InstallLaunchOptions,
    ) -> Result<()> {
        if !real_dir(prefix_dir)? {
            return Err(CoreError::BaseGameNotInstalled {
                prefix: prefix_dir.into(),
            });
        }
        let _lock = PrefixLock::acquire(prefix_dir)?;
        let spec = Self::build_expansion_install_spec(backend, prefix_dir, expansion_exe, opts)?;
        run_installer(runner, &spec)
    }
}

fn check_space(bytes: Option<u64>, allow_low_disk: bool) -> Result<DiskSpaceStatus> {
    let status = classify_disk_space(bytes);
    if let (DiskSpaceStatus::Insufficient, Some(available_bytes)) = (status, bytes)
        && !allow_low_disk
    {
        return Err(CoreError::InsufficientDiskSpace {
            available_bytes,
            required_bytes: 48 << 30,
        });
    }
    Ok(status)
}

fn run_installer(runner: &dyn ProcessRunner, spec: &SpawnSpec) -> Result<()> {
    let status = runner.run(spec)?.status_code;
    if status != Some(0) {
        return Err(CoreError::InstallerFailed { status });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        paths::default_dqx_dir,
        runtime::{
            FakeProcessRunner, ProcessOutput, SystemWineBackend, UmuProtonBackend, WineWow64Mode,
        },
    };
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{Cursor, Write},
        os::unix::fs::{PermissionsExt, symlink},
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn fixture() -> (tempfile::TempDir, InstallCoordinator) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let paths = AppPaths::from_roots(root, root, root, root).unwrap();
        (tmp, InstallCoordinator::new(paths))
    }

    async fn serve(headers: &str, data: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/trial", listener.local_addr().unwrap());
        let header = format!("HTTP/1.1 {headers}\r\nConnection: close\r\n\r\n");
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0; 4096];
            let _ = socket.read(&mut buf).await.unwrap();
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&data).await.unwrap();
        });
        url
    }

    fn archive(prefix: &str, link: bool) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in [WRAPPER, "Bin/1.0/DQXInstaller.exe"] {
            zip.start_file(format!("{prefix}{name}"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"synthetic").unwrap();
        }
        if link {
            zip.add_symlink("alias", WRAPPER, SimpleFileOptions::default())
                .unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[tokio::test]
    async fn download_records_observed_hash_warns_and_reuses_cache() {
        let (_tmp, coordinator) = fixture();
        let paths = &coordinator.paths;
        let dir = paths.downloads_dir();
        fs::create_dir_all(&dir).unwrap();
        let data = archive("DQX_Trial_Installer/", false);
        let digest = hex::encode(Sha256::digest(&data));
        let size = data.len() as u64;
        let url = serve("200 OK", data).await;
        let part = download(&dir, &url, DownloadPolicy::Loopback, size)
            .await
            .unwrap();
        assert_eq!(part.extension().unwrap(), "part");
        assert!(!dir.join(ZIP_NAME).exists());
        let trial = prepare(paths, None, Some(part)).unwrap();
        assert!(
            trial
                .warning()
                .unwrap()
                .contains("size differs from December 2026")
        );
        assert!(!trial.reused_cache);
        assert!(!trial.matches_baseline_size);
        assert_eq!(trial.bytes, size);
        assert_eq!(trial.observed_sha256, digest);
        assert_eq!(trial.zip_path, dir.join(ZIP_NAME));
        assert!(
            trial
                .installer_exe
                .ends_with("DQX_Trial_Installer/DQXInstaller_ft.exe")
        );
        assert!(
            trial
                .extracted_dir
                .join("Bin/1.0/DQXInstaller.exe")
                .is_file()
        );
        for remove_zip in [false, true] {
            if remove_zip {
                fs::remove_file(&trial.zip_path).unwrap();
            }
            let cached = coordinator
                .prepare_trial_installer(None, true)
                .await
                .unwrap();
            assert!(cached.reused_cache);
            assert_eq!(cached.installer_exe, trial.installer_exe);
            assert_eq!(cached.observed_sha256, digest);
            assert_eq!(cached.bytes, size);
        }
    }

    #[tokio::test]
    async fn local_zip_flat_layout_updates_and_archive_rejections() {
        let (tmp, coordinator) = fixture();
        let path = tmp.path().join("local.zip");
        fs::write(&path, archive("", false)).unwrap();
        let first = coordinator
            .prepare_trial_installer(Some(&path), false)
            .await
            .unwrap();
        assert_eq!(first.zip_path, path);
        assert_eq!(
            coordinator
                .paths
                .downloads_dir()
                .metadata()
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert!(!first.reused_cache);
        assert_eq!(first.installer_exe, first.extracted_dir.join(WRAPPER));
        assert!(
            first
                .extracted_dir
                .join("Bin/1.0/DQXInstaller.exe")
                .is_file()
        );
        fs::write(&path, archive("DQX_Trial_Installer/", false)).unwrap();
        let second = coordinator
            .prepare_trial_installer(Some(&path), true)
            .await
            .unwrap();
        assert_ne!(first.extracted_dir, second.extracted_dir);
        assert!(first.installer_exe.is_file());
        for bytes in [archive("../", false), archive("", true)] {
            fs::write(&path, bytes).unwrap();
            assert!(matches!(
                coordinator.prepare_trial_installer(Some(&path), true).await,
                Err(CoreError::UnsafeArchiveEntry(_))
            ));
        }
        fs::write(&path, archive("other/", false)).unwrap();
        assert!(matches!(
            coordinator.prepare_trial_installer(Some(&path), true).await,
            Err(CoreError::TrialInstallerMissing(_))
        ));
    }

    #[tokio::test]
    async fn protected_and_symlinked_local_zips_are_rejected() {
        let (tmp, coordinator) = fixture();
        let data = archive("", false);
        for relative in ["user_settings.ini", "dqxclarity/cache/trial.zip"] {
            let path = tmp.path().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
            assert!(matches!(
                coordinator.prepare_trial_installer(Some(&path), true).await,
                Err(CoreError::InvalidPath(p)) if p == path
            ));
            assert!(matches!(
                prepare(&coordinator.paths, Some(path.clone()), None),
                Err(CoreError::InvalidPath(p)) if p == path
            ));
        }
        assert!(!coordinator.paths.downloads_dir().exists());
        let real = tmp.path().join("real.zip");
        fs::write(&real, data).unwrap();
        let alias = tmp.path().join("alias.zip");
        symlink(&real, &alias).unwrap();
        assert!(matches!(
            coordinator.prepare_trial_installer(Some(&alias), true).await,
            Err(CoreError::InvalidPath(p)) if p == alias
        ));
    }

    #[test]
    fn pinned_zip_still_reads_original_after_replacement() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("trial.zip");
        let data = archive("", false);
        fs::write(&path, &data).unwrap();
        let file = open_trial_zip(&path).unwrap();
        let pinned = fd_path(&file);
        assert_eq!(
            sha256_file(&pinned).unwrap(),
            hex::encode(Sha256::digest(data))
        );
        fs::rename(&path, tmp.path().join("original.zip")).unwrap();
        fs::write(&path, b"replacement").unwrap();
        let tree = tmp.path().join("tree");
        archive::extract_safely(&pinned, &tree, ArchiveFormat::Zip, ArchiveLimits::default())
            .unwrap();
        assert!(tree.join(WRAPPER).is_file());
    }

    #[tokio::test]
    async fn offline_without_zip_does_not_invent_a_hash_or_follow_links() {
        let (_tmp, c) = fixture();
        let dir = c.paths.downloads_dir().join(WRAPPER_DIR);
        assert!(matches!(
            c.prepare_trial_installer(None, true).await,
            Err(CoreError::TrialInstallerMissing(_))
        ));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(WRAPPER);
        fs::write(&exe, []).unwrap();
        let result = c.prepare_trial_installer(None, true).await.unwrap();
        assert!(result.reused_cache && result.observed_sha256.is_empty());
        assert_eq!(result.installer_exe, exe);
        fs::rename(&exe, dir.join("real")).unwrap();
        symlink("real", &exe).unwrap();
        assert!(c.prepare_trial_installer(None, true).await.is_err());
    }

    #[tokio::test]
    async fn download_rejects_oversized_headers_and_streams_and_cleans_parts() {
        let tmp = tempfile::tempdir().unwrap();
        for header in ["200 OK\r\nContent-Length: 5", "200 OK"] {
            let url = serve(header, vec![0; 5]).await;
            assert!(matches!(
                download(tmp.path(), &url, DownloadPolicy::Loopback, 4).await,
                Err(CoreError::TrialTooLarge { limit: 4 })
            ));
            assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
        }
    }

    #[tokio::test]
    async fn download_policy_and_transport_redaction() {
        assert!(DownloadPolicy::Production.allows(&Url::parse(DQX_TRIAL_URL).unwrap()));
        for raw in [
            "http://download.dqx.jp/",
            "https://download.dqx.jp:8443/",
            "https://download.dqx.jp.invalid/",
            "https://user:password@download.dqx.jp/",
            "http://127.0.0.1:123/",
        ] {
            assert!(!DownloadPolicy::Production.allows(&Url::parse(raw).unwrap()));
        }
        let tmp = tempfile::tempdir().unwrap();
        let url = serve("302 Found\r\nLocation: http://example.invalid/file", vec![]).await;
        assert!(matches!(
            download(tmp.path(), &url, DownloadPolicy::Loopback, 10).await,
            Err(CoreError::InvalidDownloadUrl)
        ));
        let url = serve("403 Forbidden", vec![]).await;
        let err = download(
            tmp.path(),
            &format!("{url}?token=SYNTHETIC_SECRET"),
            DownloadPolicy::Loopback,
            10,
        )
        .await
        .unwrap_err();
        assert!(matches!(&err, CoreError::TrialDownload(e) if e.url().is_none()));
        assert!(!format!("{err:?}").contains("SYNTHETIC_SECRET"));
    }

    #[test]
    fn disk_space_boundaries_and_override() {
        let low = (48 << 30) - 1;
        assert!(
            matches!(check_space(Some(low), false), Err(CoreError::InsufficientDiskSpace {available_bytes, required_bytes}) if available_bytes == low && required_bytes == 48 << 30)
        );
        assert_eq!(
            check_space(Some(low), true).unwrap(),
            DiskSpaceStatus::Insufficient
        );
        assert_eq!(
            check_space(Some(48 << 30), false).unwrap(),
            DiskSpaceStatus::MinimumOnly
        );
        assert_eq!(
            check_space(Some(60 << 30), false).unwrap(),
            DiskSpaceStatus::Sufficient
        );
        assert_eq!(check_space(None, false).unwrap(), DiskSpaceStatus::Unknown);
    }

    fn install_base(prefix: &Path) {
        let root = default_dqx_dir(prefix);
        for file in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
    }

    fn backend() -> UmuProtonBackend {
        UmuProtonBackend {
            umu_run: "/usr/bin/umu-run".into(),
            proton_path: "/tools/Proton".into(),
        }
    }

    #[test]
    fn trial_install_spec_rejects_protected_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("dqxclarity/cache/Setup.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, []).unwrap();
        let alias = tmp.path().join("alias");
        symlink(exe.parent().unwrap(), &alias).unwrap();
        for path in [exe, alias.join("Setup.exe")] {
            assert!(matches!(
                InstallCoordinator::build_trial_install_spec(&backend(), tmp.path(), &path, &Default::default()),
                Err(CoreError::InvalidInstaller(p)) if p == path
            ));
        }
    }

    #[test]
    fn expansion_requires_base_and_regular_exe() {
        let (tmp, c) = fixture();
        let prefix = tmp.path().join("missing");
        let exe = tmp.path().join("Setup.exe");
        fs::write(&exe, []).unwrap();
        let opts = InstallLaunchOptions::default();
        let runner = FakeProcessRunner::default();
        let run = |exe: &Path| c.run_expansion_install(&backend(), &runner, &prefix, exe, &opts);
        assert!(matches!(
            run(&exe),
            Err(CoreError::BaseGameNotInstalled { .. })
        ));
        assert!(!prefix.exists());
        fs::create_dir(&prefix).unwrap();
        assert!(matches!(
            run(&exe),
            Err(CoreError::BaseGameNotInstalled { .. })
        ));
        install_base(&prefix);
        fs::write(tmp.path().join("bad.txt"), []).unwrap();
        symlink(&exe, tmp.path().join("link.exe")).unwrap();
        fs::create_dir(tmp.path().join("folder.exe")).unwrap();
        for name in ["bad.txt", "link.exe", "missing.exe", "folder.exe"] {
            assert!(matches!(
                run(&tmp.path().join(name)),
                Err(CoreError::InvalidInstaller(_))
            ));
        }
        assert!(runner.calls.borrow().is_empty());
    }

    #[test]
    fn locked_interactive_installers_check_exit_and_trial_files() {
        let (tmp, c) = fixture();
        let prefix = tmp.path().join("prefix");
        let trial_dir = tmp.path().join("trial media");
        fs::create_dir(&trial_dir).unwrap();
        let trial = trial_dir.join(WRAPPER);
        let expansion = tmp.path().join("DQXVer5Installer.EXE");
        for file in [&trial, &expansion] {
            fs::write(file, []).unwrap();
        }
        let opts = InstallLaunchOptions {
            allow_low_disk: true,
            dxvk_device_filter: Some("9070".into()),
            dri_prime: Some("1".into()),
            use_gamescope: true,
            gamescope_resolution: Some((1280, 720)),
            locale: Some("ja_JP.UTF-8".into()),
        };
        let runner = FakeProcessRunner::default();
        let wine = SystemWineBackend {
            wine: "/usr/bin/wine".into(),
            mode: WineWow64Mode::PureNewWow64,
            wine_major: 11,
        };
        let run_trial = || c.run_trial_install(&backend(), &runner, &prefix, &trial, &opts);
        let expand =
            || c.run_expansion_install(&wine, &runner, &prefix, &expansion, &Default::default());
        let lock = PrefixLock::acquire(&prefix).unwrap();
        assert!(matches!(run_trial(), Err(CoreError::PrefixLocked { .. })));
        assert!(matches!(expand(), Err(CoreError::PrefixLocked { .. })));
        assert!(runner.calls.borrow().is_empty());
        drop(lock);
        for status_code in [Some(0), Some(1), Some(0), None, Some(0)] {
            runner.outputs.borrow_mut().push_back(Ok(ProcessOutput {
                status_code,
                ..Default::default()
            }));
        }
        assert!(matches!(
            run_trial(),
            Err(CoreError::InstallationNotDetected { .. })
        ));
        install_base(&prefix);
        assert!(matches!(
            run_trial(),
            Err(CoreError::InstallerFailed { status: Some(1) })
        ));
        assert_eq!(run_trial().unwrap().root_dir, default_dqx_dir(&prefix));
        assert!(matches!(
            expand(),
            Err(CoreError::InstallerFailed { status: None })
        ));
        expand().unwrap();
        let calls = runner.calls.borrow();
        let spec = &calls[2];
        assert_eq!(spec.program, Path::new("gamescope"));
        assert_eq!(
            spec.args,
            [
                "-W",
                "1280",
                "-H",
                "720",
                "--",
                "/usr/bin/umu-run",
                trial.to_str().unwrap()
            ]
        );
        assert_eq!(spec.cwd.as_ref(), Some(&trial_dir));
        assert_eq!(spec.env["WINEPREFIX"], prefix.to_str().unwrap());
        assert_eq!(spec.env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(spec.env["DXVK_FILTER_DEVICE_NAME"], "9070");
        assert_eq!(spec.env["DRI_PRIME"], "1");
        assert_eq!(spec.env["LC_ALL"], "ja_JP.UTF-8");
        let spec = &calls[4];
        assert_eq!(spec.program, Path::new("/usr/bin/wine"));
        assert_eq!(spec.cwd.as_deref(), Some(tmp.path()));
        assert_eq!(spec.args, [expansion.to_str().unwrap()]);
        assert_eq!(spec.env["WINEPREFIX"], prefix.to_str().unwrap());
        assert_eq!(
            InstallLaunchOptions::default().locale.as_deref(),
            Some("ja_JP.UTF-8")
        );
    }
}
