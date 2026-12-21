//! Install from a private snapshot, publishing only the audited release layout.
use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use reqwest::{Client, Url, redirect};
use rustix::fs::{CWD, Mode, OFlags, RenameFlags, ResolveFlags, openat2, renameat_with};
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use zip::ZipArchive;

use crate::{
    CoreError, Result,
    archive::{ArchiveFormat, ArchiveLimits, extract_safely},
    config::TranslationProviderKind,
    game::detect_dqx_in_prefix,
    hash::sha256_file,
    lock::PrefixLock,
    paths::{AppPaths, isolated_clarity_dir},
    runtime::catalog::validate_download_url,
};

use super::{
    ClpkDigestStatus, directory_exists, inspect_clpk, open_regular, provider_info, read_version,
    regular_exists,
};

pub const CLARITY_LATEST_ZIP_URL: &str =
    "https://github.com/dqx-translation-project/dqxclarity/releases/latest/download/dqxclarity.zip";
pub const CLARITY_ENGLISH_PACK_URL: &str =
    "https://github.com/dqx-translation-project/dqxclarity/releases/latest/download/english.clpk";
pub const ENGLISH_PACK_FILE: &str = "en.clpk";
pub const CLARITY_MAX_ZIP_BYTES: u64 = 256 * 1024 * 1024;
pub const KNOWN_DRAGONHOOK_V690_SHA256: &str =
    "3d8e1effc07bf650487f6f35996c2ff9c555eaef96f62defc30d014a2a4db84e";
const EXE: &str = "dqxclarity.exe";
const VERSION: &str = "version.update";
const DB: &str = "misc_files/clarity_dialog.db";
const DEFAULT_WIN_ROOT_DIR: &str = r"C:\Program Files (x86)\SquareEnix\DRAGON QUEST X";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClarityInstallResult {
    pub install_dir: PathBuf,
    pub executable: PathBuf,
    pub version_tag: Option<String>,
    pub observed_zip_sha256: String,
    pub preserved_existing_user_data: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum EnglishPackStatus {
    Installed,
    AlreadyPresent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnglishPackInstallResult {
    pub path: PathBuf,
    pub status: EnglishPackStatus,
    pub observed_file_sha256: Option<String>,
}

fn release_url(tag: Option<&str>) -> Result<String> {
    let Some(tag) = tag else {
        return Ok(CLARITY_LATEST_ZIP_URL.into());
    };
    if matches!(tag, "" | "." | "..")
        || !tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(CoreError::InvalidClarityTag);
    }
    Ok(format!(
        "https://github.com/dqx-translation-project/dqxclarity/releases/download/{tag}/dqxclarity.zip"
    ))
}

#[derive(Clone, Copy)]
enum Policy {
    Production,
    #[cfg(test)]
    Loopback,
}

impl Policy {
    fn allows(self, url: &Url) -> bool {
        match self {
            Self::Production => validate_download_url(url.as_str()).is_ok(),
            #[cfg(test)]
            Self::Loopback => {
                url.scheme() == "http"
                    && url.host_str() == Some("127.0.0.1")
                    && url.username().is_empty()
                    && url.password().is_none()
            }
        }
    }
}

async fn download(file: File, url: &str, policy: Policy) -> Result<()> {
    let url = Url::parse(url)
        .ok()
        .filter(|url| policy.allows(url))
        .ok_or(CoreError::InvalidDownloadUrl)?;
    let transport = |e: reqwest::Error| CoreError::ClarityDownload(e.without_url());
    let builder = Client::builder()
        .user_agent(concat!("DQXPenguin/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .referer(false)
        .redirect(redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() <= 5 && policy.allows(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }));
    #[cfg(test)]
    let builder = if matches!(policy, Policy::Loopback) {
        builder.no_proxy()
    } else {
        builder
    };
    let mut response = builder
        .build()
        .map_err(transport)?
        .get(url)
        .send()
        .await
        .map_err(transport)?
        .error_for_status()
        .map_err(transport)?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(CoreError::InvalidDownloadUrl);
    }
    let mut remaining = CLARITY_MAX_ZIP_BYTES;
    if response.content_length().is_some_and(|n| n > remaining) {
        return Err(CoreError::ArchiveLimitExceeded("Clarity ZIP bytes"));
    }
    let mut file = tokio::fs::File::from_std(file);
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        remaining = remaining
            .checked_sub(chunk.len() as u64)
            .ok_or(CoreError::ArchiveLimitExceeded("Clarity ZIP bytes"))?;
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(())
}

// Reject unrecognized entries before writing *any* archive member, including
// settings or cookies smuggled into a purported release.
fn release_layout(path: &Path) -> Result<&'static str> {
    let archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let mut root = None;
    for name in archive.file_names() {
        let name = name.replace('\\', "/");
        let (prefix, member) = match name.strip_prefix("dqxclarity/") {
            Some(member) => ("dqxclarity", member),
            None => ("", name.as_str()),
        };
        if root.replace(prefix).is_some_and(|prev| prev != prefix)
            || !matches!(member, "" | "misc_files/" | EXE | VERSION | DB)
        {
            return Err(CoreError::InvalidClarityLayout);
        }
    }
    root.ok_or(CoreError::InvalidClarityLayout)
}

fn publish_new(src: &Path, dest: &Path) -> Result<()> {
    renameat_with(CWD, src, CWD, dest, RenameFlags::NOREPLACE).map_err(io::Error::from)?;
    Ok(())
}

fn publish(stage: &Path, target: &Path) -> Result<bool> {
    if !regular_exists(&stage.join(EXE))?
        || stage.join(EXE).metadata()?.len() == 0
        || read_version(stage)?.is_none_or(|v| v.is_empty())
    {
        return Err(CoreError::InvalidClarityLayout);
    }
    if !directory_exists(target)? {
        publish_new(stage, target)?;
        return Ok(false);
    }

    // Preflight every destination before modifying the existing installation.
    // Never enumerate the installation or move its enclosing directory.
    regular_exists(&target.join(EXE))?;
    regular_exists(&target.join(VERSION))?;
    if regular_exists(&stage.join(DB))? {
        let misc = target.join("misc_files");
        if !directory_exists(&misc)? {
            fs::create_dir(&misc)?;
        }
        if !regular_exists(&target.join(DB))? {
            publish_new(&stage.join(DB), &target.join(DB))?;
        }
    }
    // Each replacement is atomic. Publish the version marker last.
    for name in [EXE, VERSION] {
        fs::rename(stage.join(name), target.join(name))?;
    }
    Ok(true)
}

pub struct ClarityManager {
    paths: AppPaths,
    #[cfg(test)]
    loopback_url: Option<String>,
    #[cfg(test)]
    loopback_pack_url: Option<String>,
}

impl ClarityManager {
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            #[cfg(test)]
            loopback_url: None,
            #[cfg(test)]
            loopback_pack_url: None,
        }
    }

    pub async fn install_or_update(
        &self,
        prefix_dir: &Path,
        local_zip: Option<&Path>,
        release_tag: Option<&str>,
    ) -> Result<ClarityInstallResult> {
        let url = release_url(release_tag)?;
        if !directory_exists(prefix_dir)? {
            return Err(CoreError::InvalidPath(prefix_dir.into()));
        }
        regular_exists(&prefix_dir.join(".dqxpenguin.lock"))?;
        let _lock = PrefixLock::acquire(prefix_dir)?;
        let install_dir = isolated_clarity_dir(prefix_dir);
        directory_exists(&install_dir)?;
        let downloads = self.paths.downloads_dir();
        if !directory_exists(&downloads)? {
            fs::create_dir_all(&downloads)?;
        }
        let (mut file, part) = tempfile::Builder::new()
            .suffix(".part")
            .tempfile_in(downloads)?
            .into_parts();
        if let Some(local) = local_zip {
            // Hash and extract the same bytes even if the original is replaced.
            let mut source = open_regular(local)?.take(CLARITY_MAX_ZIP_BYTES + 1);
            if io::copy(&mut source, &mut file)? > CLARITY_MAX_ZIP_BYTES {
                return Err(CoreError::ArchiveLimitExceeded("Clarity ZIP bytes"));
            }
            drop(file);
        } else {
            let (url, policy) = (url.as_str(), Policy::Production);
            #[cfg(test)]
            let (url, policy) = self
                .loopback_url
                .as_deref()
                .map(|u| (u, Policy::Loopback))
                .unwrap_or((url, policy));
            download(file, url, policy).await?;
        }
        let observed_zip_sha256 = sha256_file(&part)?;
        let root = release_layout(&part)?;
        let parent = install_dir
            .parent()
            .ok_or(CoreError::InvalidClarityLayout)?;
        if !directory_exists(parent)? {
            fs::create_dir_all(parent)?;
        }
        let staging = tempfile::tempdir_in(parent)?;
        let tree = staging.path().join("release");
        // extract_safely always uses SymlinkPolicy::RejectAll.
        extract_safely(
            &part,
            &tree,
            ArchiveFormat::Zip,
            ArchiveLimits::new(512 * 1024 * 1024, 8),
        )?;
        let preserved_existing_user_data = publish(&tree.join(root), &install_dir)?;
        Ok(ClarityInstallResult {
            executable: install_dir.join(EXE),
            install_dir,
            version_tag: release_tag.map(str::to_owned),
            observed_zip_sha256,
            preserved_existing_user_data,
        })
    }

    pub async fn install_english_pack(
        &self,
        prefix_dir: &Path,
    ) -> Result<EnglishPackInstallResult> {
        if !directory_exists(prefix_dir)? {
            return Err(CoreError::InvalidPath(prefix_dir.into()));
        }
        regular_exists(&prefix_dir.join(".dqxpenguin.lock"))?;
        let _lock = PrefixLock::acquire(prefix_dir)?;
        let install_dir = isolated_clarity_dir(prefix_dir);
        if !directory_exists(&install_dir)? {
            return Err(CoreError::ClarityMissing(install_dir.join(EXE)));
        }
        let packs_dir = install_dir.join("language-packs");
        let dest = packs_dir.join(ENGLISH_PACK_FILE);
        if directory_exists(&packs_dir)? && regular_exists(&dest)? {
            return Ok(EnglishPackInstallResult {
                path: dest,
                status: EnglishPackStatus::AlreadyPresent,
                observed_file_sha256: None,
            });
        }
        let downloads = self.paths.downloads_dir();
        if !directory_exists(&downloads)? {
            fs::create_dir_all(&downloads)?;
        }
        let (file, part) = tempfile::Builder::new()
            .suffix(".clpk.part")
            .tempfile_in(downloads)?
            .into_parts();
        let (url, policy) = (CLARITY_ENGLISH_PACK_URL, Policy::Production);
        #[cfg(test)]
        let (url, policy) = self
            .loopback_pack_url
            .as_deref()
            .map(|u| (u, Policy::Loopback))
            .unwrap_or((url, policy));
        download(file, url, policy).await?;
        let inspection = inspect_clpk(&part)?;
        if let ClpkDigestStatus::MismatchWithHeader { declared, actual } = inspection.digest_status
        {
            return Err(CoreError::DigestMismatch {
                expected: declared,
                actual,
            });
        }
        if !directory_exists(&packs_dir)? {
            fs::create_dir(&packs_dir)?;
        }
        // Stage inside packs_dir so atomic NOREPLACE publication never crosses filesystems.
        let (mut staged_file, staged_path) = tempfile::Builder::new()
            .suffix(".clpk.tmp")
            .tempfile_in(&packs_dir)?
            .into_parts();
        io::copy(&mut open_regular(&part)?, &mut staged_file)?;
        staged_file.sync_all()?;
        drop(staged_file);
        publish_new(&staged_path, &dest)?;
        Ok(EnglishPackInstallResult {
            path: dest,
            status: EnglishPackStatus::Installed,
            observed_file_sha256: Some(inspection.observed_file_sha256),
        })
    }

    /// Create-only non-secret bootstrap for a missing DQXClarity `user_settings.ini`.
    /// Returns `Ok(false)` without opening or reading the file if it already exists.
    pub fn bootstrap_fresh_settings(
        &self,
        prefix_dir: &Path,
        provider: TranslationProviderKind,
    ) -> Result<bool> {
        if !directory_exists(prefix_dir)? {
            return Err(CoreError::InvalidPath(prefix_dir.into()));
        }
        regular_exists(&prefix_dir.join(".dqxpenguin.lock"))?;
        let _lock = PrefixLock::acquire(prefix_dir)?;
        let install_dir = isolated_clarity_dir(prefix_dir);
        if !directory_exists(&install_dir)? {
            return Err(CoreError::ClarityMissing(install_dir.join(EXE)));
        }
        let install_dir_win = detect_dqx_in_prefix(prefix_dir)?
            .map_or_else(
                || DEFAULT_WIN_ROOT_DIR.to_owned(),
                |game| game.windows_root_dir(prefix_dir),
            )
            .replace('\\', "/");
        let packs_dir = install_dir.join("language-packs");
        let has_en_pack =
            directory_exists(&packs_dir)? && regular_exists(&packs_dir.join(ENGLISH_PACK_FILE))?;
        let service = provider_info(provider).clarity_key;
        let first_run_done = if has_en_pack { "True" } else { "False" };
        let active_packs = if has_en_pack { ENGLISH_PACK_FILE } else { "" };
        let contents = format!(
            "[translation]\n\
translate_service = {service}\n\
ollama_url = http://127.0.0.1:11434\n\
target_language = en\n\
target_language_name = English\n\
\n\
[config]\n\
installdirectory = {install_dir_win}\n\
\n\
[launcher]\n\
nameplates_player = True\n\
nameplates_npc = True\n\
nameplates_monster = True\n\
simultaneouslaunch = True\n\
directlogin = False\n\
seenwelcomemessage = True\n\
languagepackfirstrundone = {first_run_done}\n\
automaticlanguagepackupdates = True\n\
activelanguagepacks = {active_packs}\n"
        );
        let ini_path = install_dir.join("user_settings.ini");
        if regular_exists(&ini_path)? {
            return Ok(false);
        }
        let fd = match openat2(
            CWD,
            &ini_path,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
            ResolveFlags::NO_SYMLINKS,
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::EXIST) => return Ok(false),
            Err(e) => return Err(io::Error::from(e).into()),
        };
        let mut file = File::from(fd);
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clarity::tests::{assert_untouched, watch_secret};
    use sha2::{Digest, Sha256};
    use std::{
        io::Cursor,
        net::TcpListener,
        os::unix::fs::{PermissionsExt, symlink},
    };
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn manager(root: &Path) -> ClarityManager {
        ClarityManager::new(AppPaths::from_roots(root, root, root, root).unwrap())
    }

    fn fixture(root: &str, version: &str, extra: Option<&str>) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in [EXE, VERSION, DB].into_iter().chain(extra) {
            zip.start_file(format!("{root}{name}"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(version.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn serve(headers: &str, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let headers = headers.to_owned();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            write!(stream, "HTTP/1.1 {headers}\r\nConnection: close\r\n\r\n").unwrap();
            stream.write_all(&body).unwrap();
        });
        format!("http://{addr}/release?signature=SYNTHETIC_TOKEN")
    }

    #[tokio::test]
    async fn loopback_install_and_update_preserve_private_data() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let mut m = manager(prefix);
        let zip = fixture("dqxclarity/", "first", None);
        let sha = hex::encode(Sha256::digest(&zip));
        m.loopback_url = Some(serve("200 OK", zip));
        let first = m.install_or_update(prefix, None, Some("v1")).await.unwrap();
        assert_eq!(first.observed_zip_sha256, sha);
        assert!(!first.preserved_existing_user_data);
        assert_eq!(first.version_tag.as_deref(), Some("v1"));
        let dir = first.install_dir;
        assert_eq!(dir, prefix.join("drive_c/dqxpenguin-tools/dqxclarity"));
        let settings = dir.join("user_settings.ini");
        fs::write(&settings, "SYNTHETIC_SECRET").unwrap();
        let watcher = watch_secret(&settings);
        let keep = [
            DB,
            "language-packs/en.clpk",
            "logs/log",
            "misc_files/other",
            "../launcher-data",
        ];
        for name in keep {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "keep").unwrap();
        }
        m.loopback_url = Some(serve("200 OK", fixture("", "second", None)));
        let second = m.install_or_update(prefix, None, None).await.unwrap();
        assert!(second.preserved_existing_user_data);
        for name in [EXE, VERSION] {
            assert_eq!(fs::read(dir.join(name)).unwrap(), b"second");
        }
        for name in keep {
            assert_eq!(fs::read(dir.join(name)).unwrap(), b"keep");
        }
        fs::remove_file(dir.join(DB)).unwrap();
        let local = tmp.path().join("local.zip");
        fs::write(&local, fixture("", "third", None)).unwrap();
        m.install_or_update(prefix, Some(&local), None)
            .await
            .unwrap();
        assert_eq!(fs::read(dir.join(DB)).unwrap(), b"third");
        assert_eq!(fs::read_dir(m.paths.downloads_dir()).unwrap().count(), 0);
        assert_untouched(&watcher);
    }

    #[tokio::test]
    async fn lock_links_and_unexpected_entries_prevent_publication() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let m = manager(prefix);
        let local = prefix.join("local.zip");
        let target = isolated_clarity_dir(prefix);
        for name in ["../escape", "user_settings.ini", "misc_files/other.dll"] {
            fs::write(&local, fixture("", "bad", Some(name))).unwrap();
            assert!(
                m.install_or_update(prefix, Some(&local), None)
                    .await
                    .is_err()
            );
            assert!(!target.exists());
        }
        fs::write(&local, fixture("", "new", None)).unwrap();
        let lock = PrefixLock::acquire(prefix).unwrap();
        assert!(matches!(
            m.install_or_update(prefix, Some(&local), None).await,
            Err(CoreError::PrefixLocked { .. })
        ));
        drop(lock);
        symlink(prefix, prefix.join("drive_c")).unwrap();
        assert!(
            m.install_or_update(prefix, Some(&local), None)
                .await
                .is_err()
        );
        assert!(!target.exists());
        fs::remove_file(prefix.join("drive_c")).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join(EXE), "old").unwrap();
        symlink(prefix, target.join("misc_files")).unwrap();
        assert!(
            m.install_or_update(prefix, Some(&local), None)
                .await
                .is_err()
        );
        assert_eq!(fs::read(target.join(EXE)).unwrap(), b"old");
        assert!(!prefix.join("clarity_dialog.db").exists());
    }

    #[tokio::test]
    async fn limits_tags_redirects_and_redacts_transport_errors() {
        assert_eq!(release_url(None).unwrap(), CLARITY_LATEST_ZIP_URL);
        assert!(
            release_url(Some("v1.0_rc-1"))
                .unwrap()
                .ends_with("/download/v1.0_rc-1/dqxclarity.zip")
        );
        for tag in ["", ".", "..", "a/b", "a b", "?x", "%2F"] {
            assert!(release_url(Some(tag)).is_err());
        }
        assert!(Policy::Production.allows(&Url::parse(CLARITY_LATEST_ZIP_URL).unwrap()));
        for url in [
            "http://127.0.0.1",
            "https://github.com:8443",
            "https://user@github.com",
            "https://github.com.invalid",
        ] {
            assert!(!Policy::Production.allows(&Url::parse(url).unwrap()));
        }
        for headers in [
            "302 Found\r\nLocation: https://example.invalid/",
            "200 OK\r\nContent-Length: 268435457",
            "404 Not Found",
        ] {
            let url = serve(headers, vec![]);
            let err = download(tempfile::tempfile().unwrap(), &url, Policy::Loopback)
                .await
                .unwrap_err();
            assert!(!format!("{err} {err:?}").contains("SYNTHETIC_TOKEN"));
            match headers.as_bytes()[0] {
                b'3' => assert!(matches!(err, CoreError::InvalidDownloadUrl)),
                b'2' => assert!(matches!(err, CoreError::ArchiveLimitExceeded(_))),
                _ => assert!(matches!(err, CoreError::ClarityDownload(_))),
            }
        }
    }

    fn clpk_fixture(sha_mode: &str) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("data.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"english").unwrap();
        let payload = zip.finish().unwrap().into_inner();
        let sha = if sha_mode == "match" {
            hex::encode(Sha256::digest(&payload))
        } else {
            sha_mode.to_owned()
        };
        let header = serde_json::json!({
            "language": "en",
            "author": "test",
            "builtAt": 1234,
            "sha": sha,
        })
        .to_string();
        [
            b"CLPK\x01",
            (header.len() as u16).to_be_bytes().as_slice(),
            header.as_bytes(),
            &payload,
        ]
        .concat()
    }

    #[tokio::test]
    async fn english_pack_install_validates_digest_and_preserves_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let dir = isolated_clarity_dir(prefix);
        fs::create_dir_all(&dir).unwrap();
        let mut m = manager(prefix);

        let bad_pack = clpk_fixture("0000");
        m.loopback_pack_url = Some(serve("200 OK", bad_pack));
        assert!(matches!(
            m.install_english_pack(prefix).await,
            Err(CoreError::DigestMismatch { .. })
        ));
        let dest = dir.join("language-packs").join(ENGLISH_PACK_FILE);
        assert!(!dest.exists());

        let good_pack = clpk_fixture("match");
        let expected_sha = hex::encode(Sha256::digest(&good_pack));
        m.loopback_pack_url = Some(serve("200 OK", good_pack.clone()));
        let installed = m.install_english_pack(prefix).await.unwrap();
        assert_eq!(installed.status, EnglishPackStatus::Installed);
        assert_eq!(installed.path, dest);
        assert_eq!(
            installed.observed_file_sha256.as_deref(),
            Some(expected_sha.as_str())
        );
        assert_eq!(fs::read(&dest).unwrap(), good_pack);

        let existing = m.install_english_pack(prefix).await.unwrap();
        assert_eq!(existing.status, EnglishPackStatus::AlreadyPresent);
        assert_eq!(existing.observed_file_sha256, None);
        assert_eq!(fs::read(&dest).unwrap(), good_pack);
        assert_eq!(fs::read_dir(m.paths.downloads_dir()).unwrap().count(), 0);
    }

    #[test]
    fn bootstrap_fresh_settings_is_create_only_non_secret_and_never_touches_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let m = manager(prefix);
        assert!(matches!(
            m.bootstrap_fresh_settings(prefix, TranslationProviderKind::Ollama),
            Err(CoreError::ClarityMissing(_))
        ));

        let dir = isolated_clarity_dir(prefix);
        fs::create_dir_all(&dir).unwrap();
        let game = prefix.join("drive_c/Games/DQX");
        for exe in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let path = game.join(exe);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        let ini = dir.join("user_settings.ini");

        // Without en.clpk: inactive packs, forward-slash installdirectory, 0600 permissions.
        assert!(
            m.bootstrap_fresh_settings(prefix, TranslationProviderKind::Ollama)
                .unwrap()
        );
        assert_eq!(
            fs::metadata(&ini).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let text = fs::read_to_string(&ini).unwrap();
        assert!(text.contains("translate_service = ollama\n"));
        assert!(text.contains("ollama_url = http://127.0.0.1:11434\n"));
        assert!(text.contains("installdirectory = C:/Games/DQX\n"));
        assert!(text.contains("simultaneouslaunch = True\n"));
        assert!(text.contains("directlogin = False\n"));
        assert!(text.contains("languagepackfirstrundone = False\n"));
        assert!(text.contains("activelanguagepacks = \n"));
        for forbidden in ["[players]", "translate_key", "password", "communityapikey"] {
            assert!(!text.contains(forbidden));
        }

        // Calling again on an existing file returns Ok(false) without touching it.
        let watcher = watch_secret(&ini);
        assert!(
            !m.bootstrap_fresh_settings(prefix, TranslationProviderKind::DeepL)
                .unwrap()
        );
        assert_untouched(&watcher);

        // Fresh bootstrap with en.clpk present activates en.clpk.
        fs::remove_file(&ini).unwrap();
        fs::create_dir_all(dir.join("language-packs")).unwrap();
        fs::write(dir.join("language-packs").join(ENGLISH_PACK_FILE), b"pack").unwrap();
        assert!(
            m.bootstrap_fresh_settings(prefix, TranslationProviderKind::GoogleFree)
                .unwrap()
        );
        let text = fs::read_to_string(&ini).unwrap();
        assert!(text.contains("translate_service = googlefree\n"));
        assert!(text.contains("languagepackfirstrundone = True\n"));
        assert!(text.contains("activelanguagepacks = en.clpk\n"));

        // Symlink at user_settings.ini must fail without writing through the link.
        fs::remove_file(&ini).unwrap();
        let target = tmp.path().join("outside.ini");
        fs::write(&target, b"keep").unwrap();
        symlink(&target, &ini).unwrap();
        assert!(
            m.bootstrap_fresh_settings(prefix, TranslationProviderKind::GoogleFree)
                .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"keep");
    }
}
