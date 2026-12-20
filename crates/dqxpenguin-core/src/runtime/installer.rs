use std::{
    collections::BTreeMap,
    fs::{self, File},
    io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use reqwest::{Client, redirect};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use serde::{Deserialize, Serialize};
use tempfile::TempPath;
use tokio::io::AsyncWriteExt;

use super::{
    RuntimeCatalog, RuntimeProvider, RuntimeRelease, catalog::DownloadPolicy, umu::proton_metadata,
};
use crate::{
    CoreError, Result,
    archive::{self, ArchiveFormat, ArchiveLimits, SymlinkPolicy},
    config::{self, LoadOutcome},
    hash::{verify_sha256, verify_sha512},
    paths::{AppPaths, validate_profile},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledRuntime {
    pub id: String,
    pub provider: RuntimeProvider,
    pub root: PathBuf,
    pub version: Option<String>,
    pub required_steamrt_appid: Option<u32>,
    pub installed_at: DateTime<Utc>,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeState {
    pub installed: BTreeMap<String, InstalledRuntime>,
    pub active_proton_id: Option<String>,
    pub previous_proton_id: Option<String>,
    pub active_umu_id: Option<String>,
}

impl RuntimeState {
    fn select(&mut self, runtime: &InstalledRuntime) {
        if runtime.provider == RuntimeProvider::UmuZipapp {
            self.active_umu_id = Some(runtime.id.clone());
        } else if self.active_proton_id.as_ref() != Some(&runtime.id) {
            self.previous_proton_id = self.active_proton_id.replace(runtime.id.clone());
        }
    }
}

#[derive(Clone)]
pub struct RuntimeInstaller {
    paths: Arc<AppPaths>,
    policy: DownloadPolicy,
}

impl RuntimeInstaller {
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths: Arc::new(paths),
            policy: DownloadPolicy::Production,
        }
    }

    fn state_path(&self) -> PathBuf {
        self.paths.manifests_dir().join("runtime-state.json")
    }

    pub fn state(&self) -> Result<RuntimeState> {
        match config::load_state(&self.state_path())? {
            None => Ok(RuntimeState::default()),
            Some(LoadOutcome::Loaded(state)) => Ok(state),
            Some(LoadOutcome::RecoveredFromBackup {
                config,
                primary_error,
            }) => {
                tracing::warn!(error=%primary_error,"using backup runtime state");
                Ok(config)
            }
        }
    }

    // Lock the whole read/modify/write, separately from save_state's directory lock.
    fn lock(&self) -> Result<File> {
        fs::create_dir_all(self.paths.runtimes_dir())?;
        let lock = File::open(self.paths.runtimes_dir())?;
        lock.lock()?;
        Ok(lock)
    }

    pub async fn install(&self, release: &RuntimeRelease) -> Result<InstalledRuntime> {
        validate_profile(&release.id)?;
        let url = self.policy.parse(&release.download_url)?;
        if matches!(self.policy, DownloadPolicy::Production)
            && RuntimeCatalog::builtin().get(&release.id) != Some(release)
        {
            return Err(CoreError::InvalidRuntime(release.id.clone()));
        }
        let part = self.download(url, release.archive_size).await?;
        let installer = self.clone();
        let release = release.clone();
        tokio::task::spawn_blocking(move || installer.publish(&release, part))
            .await
            .map_err(io::Error::other)?
    }

    async fn download(&self, url: reqwest::Url, size: u64) -> Result<TempPath> {
        // Discard signed redirect URLs from transport errors.
        let transport = |e: reqwest::Error| CoreError::Download(e.without_url());
        let policy = self.policy;
        let builder = Client::builder()
            .user_agent(concat!("DQXPenguin/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .redirect(redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() <= 5 && policy.allows(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }));
        #[cfg(test)]
        let builder = if matches!(policy, DownloadPolicy::Loopback) {
            builder.no_proxy()
        } else {
            builder
        };
        let response = builder
            .build()
            .map_err(transport)?
            .get(url)
            .send()
            .await
            .map_err(transport)?
            .error_for_status()
            .map_err(transport)?;
        if response.status().is_redirection() {
            return Err(CoreError::InvalidDownloadUrl);
        }
        if response.content_length().is_some_and(|len| len != size) {
            return Err(CoreError::DownloadSize(size));
        }
        let downloads = self.paths.downloads_dir();
        tokio::fs::create_dir_all(&downloads).await?;
        let (file, part) = tempfile::Builder::new()
            .suffix(".part")
            .tempfile_in(downloads)?
            .into_parts();
        let mut file = tokio::fs::File::from_std(file);
        let mut stream = response.bytes_stream();
        let mut remaining = size;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(transport)?;
            remaining = remaining
                .checked_sub(chunk.len() as u64)
                .ok_or(CoreError::DownloadSize(size))?;
            file.write_all(&chunk).await?;
        }
        if remaining != 0 {
            return Err(CoreError::DownloadSize(size));
        }
        file.flush().await?;
        Ok(part)
    }

    fn publish(&self, release: &RuntimeRelease, part: TempPath) -> Result<InstalledRuntime> {
        verify_sha256(&part, &release.sha256)?;
        if let Some(hash) = &release.sha512 {
            verify_sha512(&part, hash)?;
        }
        let provider = self.paths.runtimes_dir().join(release.provider.directory());
        fs::create_dir_all(&provider)?;
        if provider.is_symlink() {
            return Err(CoreError::InvalidPath(provider));
        }
        let stage = tempfile::Builder::new()
            .prefix(".install-")
            .tempdir_in(&provider)?;
        let tree = stage.path().join("tree");
        archive::extract_with_policy(
            &part,
            &tree,
            ArchiveFormat::detect(Path::new(&release.asset_name))?,
            ArchiveLimits::default(),
            SymlinkPolicy::AllowRelativeWithinRoot,
        )?;
        // Preserve the archive boundary, even for links using ../ inside a wrapper.
        let target = provider.join(&release.id);
        let mut runtime = inspect(&tree, &release.id, release.provider)?;
        if let (Some(expected), Some(actual)) = (
            release.required_steamrt_appid,
            runtime.required_steamrt_appid,
        ) && expected != actual
        {
            return Err(CoreError::InvalidRuntimeLayout(tree));
        }
        runtime.root = target.join(runtime.root.strip_prefix(&tree).map_err(io::Error::other)?);

        let _lock = self.lock()?;
        let mut state = self.state()?;
        state.installed.insert(runtime.id.clone(), runtime.clone());
        state.select(&runtime);
        renameat_with(CWD, &tree, CWD, &target, RenameFlags::NOREPLACE).map_err(io::Error::from)?;
        let saved = File::open(&provider)
            .and_then(|dir| dir.sync_all())
            .map_err(CoreError::from)
            .and_then(|()| config::save_state(&self.state_path(), &state));
        if let Err(err) = saved {
            // A final fsync can fail after the new manifest has become visible.
            if self
                .state()
                .is_ok_and(|on_disk| on_disk.installed.get(&runtime.id) != Some(&runtime))
            {
                fs::rename(&target, &tree)?;
            }
            return Err(err);
        }
        Ok(runtime)
    }

    pub fn activate(&self, id: &str) -> Result<InstalledRuntime> {
        let _lock = self.lock()?;
        self.switch(self.state()?, id, false)
    }

    pub fn rollback(&self) -> Result<InstalledRuntime> {
        let _lock = self.lock()?;
        let state = self.state()?;
        let id = state
            .previous_proton_id
            .clone()
            .ok_or(CoreError::NoPreviousProton)?;
        self.switch(state, &id, true)
    }

    fn switch(
        &self,
        mut state: RuntimeState,
        id: &str,
        proton_only: bool,
    ) -> Result<InstalledRuntime> {
        validate_profile(id)?;
        let installed = state
            .installed
            .get(id)
            .filter(|r| r.id == id && !(proton_only && r.provider == RuntimeProvider::UmuZipapp))
            .ok_or_else(|| CoreError::InvalidRuntime(id.into()))?
            .clone();
        let provider = self
            .paths
            .runtimes_dir()
            .join(installed.provider.directory());
        if provider.is_symlink() {
            return Err(CoreError::InvalidPath(provider));
        }
        let tree = provider.join(id);
        let current = inspect(&tree, id, installed.provider)?;
        if current.root != installed.root
            || current.version != installed.version
            || current.required_steamrt_appid != installed.required_steamrt_appid
        {
            return Err(CoreError::InvalidRuntimeLayout(tree));
        }
        state.select(&installed);
        config::save_state(&self.state_path(), &state)?;
        Ok(installed)
    }
}

fn inspect(tree: &Path, id: &str, provider: RuntimeProvider) -> Result<InstalledRuntime> {
    let invalid = || CoreError::InvalidRuntimeLayout(tree.into());
    if tree.is_symlink() || !tree.is_dir() {
        return Err(invalid());
    }
    let mut entries = fs::read_dir(tree)?;
    let first = entries.next().ok_or_else(invalid)??;
    let root = if first.file_type()?.is_dir() && entries.next().is_none() {
        first.path()
    } else {
        tree.to_owned()
    };
    let canonical = tree.canonicalize()?;
    let executable = |name: &str| {
        let path = root.join(name);
        path.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            && path.canonicalize().is_ok_and(|p| p.starts_with(&canonical))
    };
    let (version, required_steamrt_appid) = match provider {
        RuntimeProvider::UmuZipapp => {
            if !executable("umu-run") {
                return Err(invalid());
            }
            (None, None)
        }
        _ => {
            if !executable("proton") || !executable("files/bin/wine") {
                return Err(invalid());
            }
            proton_metadata(&root)
        }
    };
    Ok(InstalledRuntime {
        id: id.into(),
        provider,
        root,
        version,
        required_steamrt_appid,
        installed_at: Utc::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use RuntimeProvider::*;
    use sha2::{Digest, Sha256, Sha512};
    use std::io::Write;
    use tokio::{io::AsyncReadExt, net::TcpListener};

    fn fixture() -> (tempfile::TempDir, RuntimeInstaller) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut installer =
            RuntimeInstaller::new(AppPaths::from_roots(root, root, root, root).unwrap());
        installer.policy = DownloadPolicy::Loopback;
        (tmp, installer)
    }

    async fn serve(headers: &str, body: Vec<u8>) -> String {
        let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/asset", socket.local_addr().unwrap());
        let response = format!("HTTP/1.1 {headers}\r\nConnection: close\r\n\r\n");
        tokio::spawn(async move {
            let (mut stream, _) = socket.accept().await.unwrap();
            let mut buf = [0; 4096];
            let _ = stream.read(&mut buf).await.unwrap();
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.write_all(&body).await.unwrap();
        });
        url
    }

    async fn mock(provider: RuntimeProvider, body: Vec<u8>) -> RuntimeRelease {
        let mut r = RuntimeCatalog::builtin()
            .releases
            .into_iter()
            .find(|r| r.provider == provider)
            .unwrap();
        r.archive_size = body.len() as u64;
        r.sha256 = hex::encode(Sha256::digest(&body));
        r.sha512 = r.sha512.map(|_| hex::encode(Sha512::digest(&body)));
        r.download_url = serve("200 OK", body).await;
        r
    }

    fn archive(provider: RuntimeProvider, valid: bool) -> Vec<u8> {
        let mut tar = tar::Builder::new(Vec::new());
        let mut file = |name: &str, bytes: &[u8], mode: u32| {
            let mut h = tar::Header::new_gnu();
            h.set_size(bytes.len() as u64);
            h.set_mode(mode);
            h.set_cksum();
            tar.append_data(&mut h, name, bytes).unwrap();
        };
        if provider == UmuZipapp {
            file("umu/umu-run", b"zipapp", if valid { 0o755 } else { 0o644 });
        } else {
            file("wrapper/proton", b"fake", 0o755);
            file("wrapper/version", b"123 test\n", 0o644);
            file(
                "wrapper/toolmanifest.vdf",
                b"\"require_tool_appid\" \"4183110\"",
                0o644,
            );
            if valid {
                file("wrapper/files/bin/wine64", b"fake", 0o755);
                let mut link = tar::Header::new_gnu();
                link.set_entry_type(tar::EntryType::Symlink);
                link.set_size(0);
                link.set_mode(0o777);
                tar.append_link(&mut link, "wrapper/files/bin/wine", "wine64")
                    .unwrap();
            }
        }
        let data = tar.into_inner().unwrap();
        match provider {
            GeProton => {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
                encoder.write_all(&data).unwrap();
                encoder.finish().unwrap()
            }
            ProtonCachyOsSlr => {
                let mut encoder = xz2::write::XzEncoder::new(Vec::new(), 1);
                encoder.write_all(&data).unwrap();
                encoder.finish().unwrap()
            }
            UmuZipapp => data,
        }
    }

    async fn install(installer: &RuntimeInstaller, provider: RuntimeProvider) -> InstalledRuntime {
        installer
            .install(&mock(provider, archive(provider, true)).await)
            .await
            .unwrap()
    }

    fn assert_clean(installer: &RuntimeInstaller) {
        assert_eq!(installer.state().unwrap(), RuntimeState::default());
        assert!(
            installer
                .paths
                .downloads_dir()
                .read_dir()
                .map_or(true, |mut entries| entries.next().is_none())
        );
        assert!(
            !walkdir::WalkDir::new(installer.paths.runtimes_dir())
                .min_depth(2)
                .into_iter()
                .any(|entry| entry.is_ok())
        );
    }

    #[tokio::test]
    async fn install_switch_and_rollback() {
        let (_tmp, i) = fixture();
        assert!(matches!(i.rollback(), Err(CoreError::NoPreviousProton)));
        let a = install(&i, ProtonCachyOsSlr).await;
        assert!(a.root.join("files/bin/wine").is_symlink());
        assert_eq!(a.version.as_deref(), Some("123 test"));
        assert_eq!(a.required_steamrt_appid, Some(4183110));
        let b = install(&i, GeProton).await;
        let umu = install(&i, UmuZipapp).await;
        assert!(umu.root.join("umu-run").is_file());
        let state = i.state().unwrap();
        assert_eq!(state.installed.len(), 3);
        assert_eq!(state.active_proton_id.as_ref(), Some(&b.id));
        assert_eq!(state.previous_proton_id.as_ref(), Some(&a.id));
        assert_eq!(i.rollback().unwrap(), a);
        assert_eq!(i.activate(&a.id).unwrap(), a);
        let state = i.state().unwrap();
        assert_eq!(state.active_proton_id.as_ref(), Some(&a.id));
        assert_eq!(state.previous_proton_id.as_ref(), Some(&b.id));
        assert_eq!(state.active_umu_id.as_ref(), Some(&umu.id));
        fs::remove_file(b.root.join("proton")).unwrap();
        assert!(matches!(
            i.rollback(),
            Err(CoreError::InvalidRuntimeLayout(_))
        ));
        assert_eq!(i.state().unwrap(), state);
        assert!(i.paths.downloads_dir().read_dir().unwrap().next().is_none());
    }

    #[tokio::test]
    async fn both_digests_are_checked_before_extraction() {
        let (_tmp, i) = fixture();
        for sha512 in [false, true] {
            let mut r = mock(GeProton, b"not an archive".to_vec()).await;
            if sha512 {
                r.sha512 = Some("0".repeat(128));
            } else {
                r.sha256 = "0".repeat(64);
            }
            assert!(matches!(
                i.install(&r).await,
                Err(CoreError::DigestMismatch { .. })
            ));
            assert!(!i.paths.runtimes_dir().exists());
            assert_clean(&i);
        }
    }

    #[tokio::test]
    async fn size_enforced_without_content_length() {
        let (_tmp, i) = fixture();
        for size in [2, 4] {
            let mut r = mock(GeProton, vec![0; 3]).await;
            r.archive_size = size;
            assert!(matches!(
                i.install(&r).await,
                Err(CoreError::DownloadSize(_))
            ));
            assert_clean(&i);
        }
    }

    #[tokio::test]
    async fn bad_layout_is_never_published() {
        let (_tmp, i) = fixture();
        for provider in [UmuZipapp, ProtonCachyOsSlr] {
            let r = mock(provider, archive(provider, false)).await;
            assert!(matches!(
                i.install(&r).await,
                Err(CoreError::InvalidRuntimeLayout(_))
            ));
            assert_clean(&i);
        }
    }

    #[tokio::test]
    async fn failed_manifest_write_preserves_active_and_removes_new_tree() {
        let (_tmp, i) = fixture();
        let first = install(&i, GeProton).await;
        let before = i.state().unwrap();
        fs::create_dir(i.paths.manifests_dir().join("runtime-state.json.tmp")).unwrap();
        let r = mock(ProtonCachyOsSlr, archive(ProtonCachyOsSlr, true)).await;
        assert!(i.install(&r).await.is_err());
        assert_eq!(i.state().unwrap(), before);
        assert!(first.root.is_dir());
        assert!(
            !i.paths
                .runtimes_dir()
                .join(r.provider.directory())
                .join(r.id)
                .exists()
        );
    }

    #[tokio::test]
    async fn transport_error_discards_signed_query() {
        let (_tmp, i) = fixture();
        let mut r = RuntimeCatalog::builtin().releases.remove(0);
        let url = serve("403 Forbidden", vec![]).await;
        r.download_url = format!("{url}?token=SYNTHETIC_SECRET_123");
        let error = i.install(&r).await.unwrap_err();
        assert!(matches!(error, CoreError::Download(_)));
        assert!(!format!("{error} {error:?}").contains("SYNTHETIC_SECRET_123"));
    }

    #[tokio::test]
    async fn invalid_segment_and_redirect_rejected() {
        let (_tmp, i) = fixture();
        let mut r = RuntimeCatalog::builtin().releases.remove(0);
        r.download_url = serve(
            "302 Found\r\nLocation: https://example.invalid/asset",
            vec![],
        )
        .await;
        assert!(matches!(
            i.install(&r).await,
            Err(CoreError::InvalidDownloadUrl)
        ));
        r.id = "../escape".into();
        assert!(matches!(
            i.install(&r).await,
            Err(CoreError::InvalidPath(_))
        ));
        assert_clean(&i);
    }
}
