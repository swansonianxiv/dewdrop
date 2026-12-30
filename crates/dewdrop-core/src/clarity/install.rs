//! Install from a private snapshot, publishing only the audited release layout.
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufReader, Cursor, Read, Seek, Write},
    path::{Path, PathBuf},
};

use reqwest::Url;
use rustix::fs::{
    AtFlags, CWD, FileType, Mode, OFlags, RenameFlags, mkdirat, renameat_with, statat,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::http::{Client, Size};
use crate::{
    CoreError, Result,
    archive::{ArchiveFormat, ArchiveLimits, extract_safely},
    config::TranslationProviderKind,
    game::{DetectedInstallation, detect_dqx_in_prefix},
    hash::sha256_file,
    lock::PrefixLock,
    paths::{AppPaths, isolated_clarity_dir, open_beneath},
    runtime::catalog::validate_download_url,
};

use super::{
    ClpkDigestStatus, Root, check_path, clpk, english_pack_newer_than_mods, fd_path,
    game_directory, inspect_game_mods_populated, open_regular, provider_info, read_version,
    regular_sha256, scan_pack_files,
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
pub enum EnglishPackUpdateStatus {
    Installed,
    UpdatedPackOnly,
    UpdatedAndSynced { extracted_files: usize },
    AlreadyUpToDate,
    DeferredMultiplePacks,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnglishPackUpdateResult {
    pub path: PathBuf,
    pub status: EnglishPackUpdateStatus,
    pub observed_file_sha256: Option<String>,
}

fn validate_tag(tag: &str) -> Result<()> {
    if matches!(tag, "" | "." | "..")
        || !tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(CoreError::InvalidClarityTag);
    }
    Ok(())
}

fn release_url(tag: Option<&str>) -> Result<String> {
    let Some(tag) = tag else {
        return Ok(CLARITY_LATEST_ZIP_URL.into());
    };
    validate_tag(tag)?;
    Ok(format!(
        "https://github.com/dqx-translation-project/dqxclarity/releases/download/{tag}/dqxclarity.zip"
    ))
}

fn english_pack_url(tag: Option<&str>) -> Result<String> {
    let Some(tag) = tag else {
        return Ok(CLARITY_ENGLISH_PACK_URL.into());
    };
    validate_tag(tag)?;
    Ok(format!(
        "https://github.com/dqx-translation-project/dqxclarity/releases/download/{tag}/english.clpk"
    ))
}

fn validated_sha256(expected: &str) -> Result<&str> {
    let expected = expected.trim();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CoreError::InvalidDigest(64));
    }
    Ok(expected)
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
    let client = Client::new(
        20,
        60,
        5,
        move |url| policy.allows(url),
        CoreError::ClarityDownload,
    )?;
    client
        .download_to_file(
            client.get(url)?,
            Size::AtMost(
                CLARITY_MAX_ZIP_BYTES,
                CoreError::ArchiveLimitExceeded("Clarity ZIP bytes"),
            ),
            file,
        )
        .await
}

// Reject unrecognized entries before writing *any* archive member, including
// settings or cookies smuggled into a purported release.
fn release_layout(path: &Path) -> Result<&'static str> {
    let archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let mut root = None;
    for name in archive.file_names() {
        let name = name?.replace('\\', "/");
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

// Create missing components relative to their verified parent, including
// installations where neither drive_c nor the tools directory exists yet.
fn ensure_directory(root: &Root, path: &Path) -> Result<File> {
    check_path(path)?;
    let mut dir = root.fd.try_clone()?;
    for name in root.relative(path)? {
        match mkdirat(&dir, name, Mode::RWXU) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(io::Error::from(e).into()),
        }
        dir = open_beneath(
            &dir,
            Path::new(name),
            OFlags::PATH | OFlags::DIRECTORY,
            Mode::empty(),
        )?;
    }
    Ok(dir)
}

fn publish(stage: &Path, parent: &File, target: &Path) -> Result<bool> {
    let source = Root::new(stage)?;
    if !source.regular_exists(&stage.join(EXE))?
        || source.open_regular(&stage.join(EXE))?.metadata()?.len() == 0
        || read_version(&source, stage)?.is_none_or(|v| v.is_empty())
    {
        return Err(CoreError::InvalidClarityLayout);
    }
    let name = target.file_name().ok_or(CoreError::InvalidClarityLayout)?;
    let fd = match open_beneath(
        parent,
        Path::new(name),
        OFlags::PATH | OFlags::DIRECTORY,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            publish_new(stage, &fd_path(parent).join(name))?;
            return Ok(false);
        }
        Err(e) => return Err(e.into()),
    };
    let install = Root {
        path: target.into(),
        fd,
    };
    // Preflight every destination before modifying the existing installation.
    // Never enumerate the installation or move its enclosing directory.
    install.regular_exists(&target.join(EXE))?;
    install.regular_exists(&target.join(VERSION))?;
    if source.regular_exists(&stage.join(DB))? {
        let misc = ensure_directory(&install, &target.join("misc_files"))?;
        if !install.regular_exists(&target.join(DB))? {
            let name = Path::new(DB)
                .file_name()
                .ok_or(CoreError::InvalidClarityLayout)?;
            publish_new(&stage.join(DB), &fd_path(&misc).join(name))?;
        }
    }
    // Each replacement is atomic. Publish the version marker last.
    for name in [EXE, VERSION] {
        fs::rename(stage.join(name), fd_path(&install.fd).join(name))?;
    }
    Ok(true)
}

fn lock_prefix(prefix_dir: &Path) -> Result<(PrefixLock, Root, PathBuf)> {
    let root = Root::prefix(prefix_dir)?;
    root.regular_exists(&prefix_dir.join(crate::lock::PREFIX_LOCK_FILE))?;
    let lock = PrefixLock::acquire(&fd_path(&root.fd))?;
    let install = isolated_clarity_dir(prefix_dir);
    root.directory_exists(&install)?;
    Ok((lock, root, install))
}

fn lock_pack_directory(prefix_dir: &Path) -> Result<(PrefixLock, Root, PathBuf)> {
    let (lock, root, install_dir) = lock_prefix(prefix_dir)?;
    if !root.directory_exists(&install_dir)? {
        return Err(CoreError::ClarityMissing(install_dir.join(EXE)));
    }
    let packs = install_dir.join("language-packs");
    root.directory_exists(&packs)?;
    Ok((lock, root, packs))
}

fn validated_pack_sha(path: &Path, file: File) -> Result<String> {
    let inspection = clpk::inspect_file(path, file)?;
    if let ClpkDigestStatus::MismatchWithHeader { declared, actual } = inspection.digest_status {
        return Err(CoreError::DigestMismatch {
            expected: declared,
            actual,
        });
    }
    Ok(inspection.observed_file_sha256)
}

fn publish_pack(
    root: &Root,
    mut part: File,
    packs: &Path,
    dest: &Path,
    replace: bool,
    sha: &str,
) -> Result<()> {
    let dir = ensure_directory(root, packs)?;
    let (mut file, staged) = tempfile::Builder::new()
        .suffix(".clpk.tmp")
        .tempfile_in(fd_path(&dir))?
        .into_parts();
    part.rewind()?;
    io::copy(&mut part.take(CLARITY_MAX_ZIP_BYTES + 1), &mut file)?;
    file.sync_all()?;
    file.rewind()?;
    let actual = regular_sha256(file)?;
    if sha != actual {
        return Err(CoreError::DigestMismatch {
            expected: sha.into(),
            actual,
        });
    }
    let target = fd_path(&dir).join(ENGLISH_PACK_FILE);
    if replace && root.regular_exists(dest)? {
        fs::rename(&staged, target)?;
    } else {
        publish_new(&staged, &target)?;
    }
    Ok(())
}

fn rebuild_game_mods_from_clpk(
    root: &Root,
    game: &DetectedInstallation,
    clpk_path: &Path,
) -> Result<usize> {
    let game_dir = game_directory(root, game)?;
    let mods_dir = game_dir.join("mods");
    if !root.directory_exists(&mods_dir)? {
        return Err(CoreError::InvalidPath(mods_dir));
    }
    // Bind extraction to the exact bytes whose metadata and payload were inspected.
    let expected = validated_pack_sha(clpk_path, root.open_regular(clpk_path)?)?;
    let mut bytes = Vec::new();
    root.open_regular(clpk_path)?
        .take(CLARITY_MAX_ZIP_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > CLARITY_MAX_ZIP_BYTES {
        return Err(CoreError::ArchiveLimitExceeded("CLPK bytes"));
    }
    let actual = hex::encode(Sha256::digest(&bytes));
    if actual != expected {
        return Err(CoreError::DigestMismatch { expected, actual });
    }
    let [b'C', b'L', b'P', b'K', 1, hi, lo, body @ ..] = bytes.as_slice() else {
        return Err(CoreError::InvalidClpk("invalid CLPK v1 header"));
    };
    let len = usize::from(u16::from_be_bytes([*hi, *lo]));
    if len == 0 || len >= body.len() {
        return Err(CoreError::InvalidClpk(
            "empty or truncated metadata or payload",
        ));
    }
    let game_fd = root
        .directory(game_dir)?
        .ok_or_else(|| CoreError::InvalidPath(game_dir.into()))?;
    let stage = tempfile::tempdir_in(fd_path(&game_fd))?;
    let staging_mods = stage.path().join("mods");
    fs::create_dir(&staging_mods)?;
    let count = extract_mods(&body[len..], &staging_mods)?;
    publish_mods(stage, &fd_path(&game_fd).join("mods"))?;
    Ok(count)
}

fn publish_mods(stage: tempfile::TempDir, mods_dir: &Path) -> Result<()> {
    let backup = stage.path().join("old_mods");
    if !mods_dir.symlink_metadata()?.is_dir() {
        return Err(CoreError::InvalidPath(mods_dir.into()));
    }
    fs::rename(mods_dir, &backup)?;
    if let Err(error) = publish_new(&stage.path().join("mods"), mods_dir) {
        if let Err(restore_error) = fs::rename(&backup, mods_dir) {
            // Preserve the backup even if a concurrent writer prevents rollback.
            let _ = stage.keep();
            return Err(restore_error.into());
        }
        return Err(error);
    }
    Ok(())
}

fn extract_mods(payload: &[u8], root: &Path) -> Result<usize> {
    let mut zip = ZipArchive::new(Cursor::new(payload))?;
    if zip.len() > clpk::MAX_CLPK_ENTRIES {
        return Err(CoreError::ArchiveLimitExceeded("CLPK entry count"));
    }
    let mut offset = zip.central_directory_start();
    let mut seen = HashSet::new();
    let mut remaining = 512 * 1024 * 1024_u64;
    let mut extracted = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(name) = clpk::checked_file_name(payload, &mut offset, &entry)? else {
            continue;
        };
        let normalized = name
            .split('/')
            .filter(|s| !matches!(*s, "" | "."))
            .collect::<Vec<_>>()
            .join("/");
        let lower = normalized.to_ascii_lowercase();
        let pack_data = lower == "dqxclarity" || lower.starts_with("dqxclarity/");
        if normalized.is_empty() || !seen.insert(lower) {
            return Err(CoreError::InvalidClpk("empty or duplicate ZIP path"));
        }
        if seen.len() > 4096 {
            return Err(CoreError::ArchiveLimitExceeded("CLPK file count"));
        }
        let size = entry.size();
        remaining = remaining
            .checked_sub(size)
            .ok_or(CoreError::ArchiveLimitExceeded("CLPK uncompressed bytes"))?;
        if pack_data {
            continue;
        }
        let out = root.join(normalized);
        check_path(&out)?;
        fs::create_dir_all(
            out.parent()
                .ok_or_else(|| CoreError::InvalidPath(out.clone()))?,
        )?;
        let mut file = File::create_new(&out)?;
        if io::copy(&mut entry.by_ref().take(size + 1), &mut file)? != size {
            return Err(CoreError::InvalidClpk("ZIP entry size mismatch"));
        }
        extracted += 1;
    }
    Ok(extracted)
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
        self.install_or_update_verified(prefix_dir, local_zip, release_tag, None)
            .await
    }

    pub async fn install_or_update_verified(
        &self,
        prefix_dir: &Path,
        local_zip: Option<&Path>,
        release_tag: Option<&str>,
        expected_zip_sha256: Option<&str>,
    ) -> Result<ClarityInstallResult> {
        let url = release_url(release_tag)?;
        let expected_zip_sha256 = expected_zip_sha256.map(validated_sha256).transpose()?;
        let (_lock, prefix, install_dir) = lock_prefix(prefix_dir)?;
        let mut file = self.download_file()?;
        let part = fd_path(&file);
        if let Some(local) = local_zip {
            // Hash and extract the same bytes even if the original is replaced.
            let local = std::path::absolute(local)?;
            let source = if let Ok(relative) = local.strip_prefix(std::path::absolute(prefix_dir)?)
            {
                prefix.open_regular(&prefix_dir.join(relative))?
            } else if local.starts_with(self.paths.downloads_dir()) {
                Root::new(&self.paths.downloads_dir())?.open_regular(&local)?
            } else {
                open_regular(&local)?
            };
            let mut source = source.take(CLARITY_MAX_ZIP_BYTES + 1);
            if io::copy(&mut source, &mut file)? > CLARITY_MAX_ZIP_BYTES {
                return Err(CoreError::ArchiveLimitExceeded("Clarity ZIP bytes"));
            }
        } else {
            let (url, policy) = (url.as_str(), Policy::Production);
            #[cfg(test)]
            let (url, policy) = self
                .loopback_url
                .as_deref()
                .map(|u| (u, Policy::Loopback))
                .unwrap_or((url, policy));
            download(file.try_clone()?, url, policy).await?;
        }
        let observed_zip_sha256 = sha256_file(&part)?;
        if let Some(expected) = expected_zip_sha256 {
            crate::hash::verify_sha256(&part, expected)?;
        }
        let root = release_layout(&part)?;
        let parent = install_dir
            .parent()
            .ok_or(CoreError::InvalidClarityLayout)?;
        let parent = ensure_directory(&prefix, parent)?;
        let staging = tempfile::tempdir_in(fd_path(&parent))?;
        let tree = staging.path().join("release");
        // extract_safely always uses SymlinkPolicy::RejectAll.
        extract_safely(
            &part,
            &tree,
            ArchiveFormat::Zip,
            ArchiveLimits::new(512 * 1024 * 1024, 8),
        )?;
        let preserved_existing_user_data = publish(&tree.join(root), &parent, &install_dir)?;
        Ok(ClarityInstallResult {
            executable: install_dir.join(EXE),
            install_dir,
            version_tag: release_tag.map(str::to_owned),
            observed_zip_sha256,
            preserved_existing_user_data,
        })
    }

    // Keep downloads anonymous, so hashing, inspection and extraction always
    // use the same inode and never reopen a replaceable .part path.
    fn download_file(&self) -> Result<File> {
        let downloads = self.paths.downloads_dir();
        check_path(&downloads)?;
        crate::paths::create_private_dir_all(&downloads)?;
        let root = Root::new(&downloads)?;
        Ok(tempfile::tempfile_in(fd_path(&root.fd))?)
    }

    async fn download_english_pack(
        &self,
        url: &str,
        expected: Option<&str>,
    ) -> Result<(File, String)> {
        let mut part = self.download_file()?;
        let policy = Policy::Production;
        #[cfg(test)]
        let (url, policy) = self
            .loopback_pack_url
            .as_deref()
            .map(|u| (u, Policy::Loopback))
            .unwrap_or((url, policy));
        download(part.try_clone()?, url, policy).await?;
        part.rewind()?;
        let sha = validated_pack_sha(Path::new(ENGLISH_PACK_FILE), part.try_clone()?)?;
        if let Some(expected) = expected
            && !sha.eq_ignore_ascii_case(expected)
        {
            return Err(CoreError::DigestMismatch {
                expected: expected.into(),
                actual: sha,
            });
        }
        Ok((part, sha))
    }

    pub async fn update_english_pack(
        &self,
        prefix_dir: &Path,
        expected_file_sha256: Option<&str>,
    ) -> Result<EnglishPackUpdateResult> {
        self.update_english_pack_for_tag(prefix_dir, None, expected_file_sha256)
            .await
    }

    pub async fn update_english_pack_for_tag(
        &self,
        prefix_dir: &Path,
        release_tag: Option<&str>,
        expected_file_sha256: Option<&str>,
    ) -> Result<EnglishPackUpdateResult> {
        use EnglishPackUpdateStatus::*;
        let url = english_pack_url(release_tag)?;
        let expected_file_sha256 = expected_file_sha256.map(validated_sha256).transpose()?;
        let (_lock, root, packs_dir) = lock_pack_directory(prefix_dir)?;
        let dest = packs_dir.join(ENGLISH_PACK_FILE);
        let exists = root.regular_exists(&dest)?;
        let other_packs = scan_pack_files(&root, &packs_dir)?.other_packs;
        let game = detect_dqx_in_prefix(prefix_dir)?;
        let hook_installed = match &game {
            Some(game) => root.regular_exists(&game_directory(&root, game)?.join("version.dll"))?,
            None => false,
        };
        let populated = inspect_game_mods_populated(&root, game.as_ref())?;
        if other_packs && exists && populated {
            return Ok(EnglishPackUpdateResult {
                path: dest,
                status: DeferredMultiplePacks,
                observed_file_sha256: None,
            });
        }
        let sync_game = game
            .as_ref()
            .filter(|_| !other_packs && hook_installed && populated);
        if exists && let Some(expected) = expected_file_sha256 {
            let local = regular_sha256(root.open_regular(&dest)?)?;
            if local.eq_ignore_ascii_case(expected) {
                let status = if let Some(game) = sync_game
                    && english_pack_newer_than_mods(&root, &dest, Some(game))?
                {
                    UpdatedAndSynced {
                        extracted_files: rebuild_game_mods_from_clpk(&root, game, &dest)?,
                    }
                } else {
                    AlreadyUpToDate
                };
                return Ok(EnglishPackUpdateResult {
                    path: dest,
                    status,
                    observed_file_sha256: Some(local),
                });
            }
        }

        let (part, sha) = self
            .download_english_pack(&url, expected_file_sha256)
            .await?;
        // Recheck after the network wait, before replacing any local files.
        if scan_pack_files(&root, &packs_dir)?.other_packs != other_packs
            || root.regular_exists(&dest)? != exists
        {
            return Err(CoreError::InvalidLaunch(
                "Language packs changed during the update. Retry the update.",
            ));
        }
        publish_pack(&root, part, &packs_dir, &dest, exists, &sha)?;
        let status = if let Some(game) = sync_game {
            UpdatedAndSynced {
                extracted_files: rebuild_game_mods_from_clpk(&root, game, &dest)?,
            }
        } else if exists {
            UpdatedPackOnly
        } else {
            Installed
        };
        Ok(EnglishPackUpdateResult {
            path: dest,
            status,
            observed_file_sha256: Some(sha),
        })
    }

    pub fn sync_english_pack_mods(&self, prefix_dir: &Path) -> Result<usize> {
        let (_lock, root, packs_dir) = lock_pack_directory(prefix_dir)?;
        let dest = packs_dir.join(ENGLISH_PACK_FILE);
        if !root.regular_exists(&dest)? || scan_pack_files(&root, &packs_dir)?.other_packs {
            return Err(CoreError::InvalidLaunch(
                "Sync requires en.clpk as the only language pack.",
            ));
        }
        let game =
            detect_dqx_in_prefix(prefix_dir)?.ok_or_else(|| CoreError::BaseGameNotInstalled {
                prefix: prefix_dir.into(),
            })?;
        let dir = game_directory(&root, &game)?;
        if !root.regular_exists(&dir.join("version.dll"))? {
            return Err(CoreError::InvalidLaunch(
                "Install DragonHook before syncing English mods.",
            ));
        }
        rebuild_game_mods_from_clpk(&root, &game, &dest)
    }

    /// Create-only non-secret bootstrap for a missing DQXClarity `user_settings.ini`.
    /// Returns `Ok(false)` without opening or reading the file if it already exists.
    pub fn bootstrap_fresh_settings(
        &self,
        prefix_dir: &Path,
        provider: TranslationProviderKind,
    ) -> Result<bool> {
        let (_lock, root, install_dir) = lock_prefix(prefix_dir)?;
        let Some(install) = root.directory(&install_dir)? else {
            return Err(CoreError::ClarityMissing(install_dir.join(EXE)));
        };
        let install_dir_win = match detect_dqx_in_prefix(prefix_dir)? {
            Some(game) => {
                if game
                    .root_dir
                    .to_string_lossy()
                    .chars()
                    .any(char::is_control)
                {
                    return Err(CoreError::InvalidPath(game.root_dir));
                }
                game.windows_root_dir(prefix_dir)
            }
            None => DEFAULT_WIN_ROOT_DIR.to_owned(),
        }
        .replace('\\', "/");
        if install_dir_win.chars().any(char::is_control) {
            return Err(CoreError::InvalidPath(install_dir_win.into()));
        }
        let packs_dir = install_dir.join("language-packs");
        let has_en_pack = root.directory_exists(&packs_dir)?
            && root.regular_exists(&packs_dir.join(ENGLISH_PACK_FILE))?;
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
        const SETTINGS: &str = "user_settings.ini";
        match statat(&install, SETTINGS, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat)
                if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
                    && stat.st_nlink == 1 =>
            {
                return Ok(false);
            }
            Ok(_) => return Err(CoreError::InvalidPath(install_dir.join(SETTINGS))),
            Err(rustix::io::Errno::NOENT) => {}
            Err(e) => return Err(io::Error::from(e).into()),
        }
        let mut file = match open_beneath(
            &install,
            Path::new(SETTINGS),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
            Mode::RUSR | Mode::WUSR,
        ) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clarity::{
        inspect_clarity_status,
        tests::{assert_untouched, watch_secret},
    };
    use std::{
        net::TcpListener,
        os::unix::fs::{PermissionsExt, symlink},
        time::Duration,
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
    async fn home_alias_works_for_install_status_launch_and_bootstrap() {
        use crate::{
            clarity::{build_clarity_launch_spec, inspect_clpk},
            runtime::UmuProtonBackend,
        };

        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home_link");
        let real = tmp.path().join("real_home");
        fs::create_dir(&real).unwrap();
        symlink(&real, &home).unwrap();
        let prefix = home.join("prefix");
        fs::create_dir_all(prefix.join("pfx/drive_c")).unwrap();
        let m = manager(&home);
        let local = home.join("inputs/local.zip");
        fs::create_dir(home.join("inputs")).unwrap();
        fs::write(&local, fixture("", "1.0", None)).unwrap();
        let install = m
            .install_or_update(&prefix, Some(&local), None)
            .await
            .unwrap();
        let dir = install.install_dir;
        assert!(dir.starts_with(prefix.join("pfx/drive_c")));
        let packs = dir.join("language-packs");
        fs::create_dir(&packs).unwrap();
        let pack = packs.join(ENGLISH_PACK_FILE);
        fs::write(&pack, clpk_fixture("match")).unwrap();
        assert!(inspect_clpk(&pack).is_ok());
        let status = inspect_clarity_status(&prefix).unwrap();
        assert!(status.installed && status.only_english_pack_present);
        assert_eq!(status.version_update.as_deref(), Some("1.0"));
        assert_eq!(status.language_packs.len(), 1);
        let backend = UmuProtonBackend {
            umu_run: "/bin/umu-run".into(),
            proton_path: "/fake/proton".into(),
        };
        let launch = || build_clarity_launch_spec(&backend, &prefix, &Default::default());
        assert_eq!(launch().unwrap().cwd, Some(dir.clone()));
        let bootstrap = || m.bootstrap_fresh_settings(&prefix, TranslationProviderKind::Ollama);
        assert!(bootstrap().unwrap());
        assert!(!bootstrap().unwrap());
        // A ZIP selected inside the prefix cannot reset the trust boundary
        // to a real directory reached through an internal symlink.
        symlink(&home, prefix.join("outside")).unwrap();
        let redirected = prefix.join("outside/inputs/local.zip");
        assert!(
            m.install_or_update(&prefix, Some(&redirected), None)
                .await
                .is_err()
        );
        let moved = tmp.path().join("moved");
        for path in [
            &prefix,
            &prefix.join("pfx"),
            &prefix.join("pfx/drive_c"),
            dir.parent().unwrap(),
            &dir,
        ] {
            fs::rename(path, &moved).unwrap();
            symlink(&moved, path).unwrap();
            assert!(inspect_clarity_status(&prefix).is_err(), "{path:?}");
            assert!(launch().is_err(), "{path:?}");
            assert!(bootstrap().is_err(), "{path:?}");
            assert!(
                m.install_or_update(&prefix, Some(&local), None)
                    .await
                    .is_err(),
                "{path:?}"
            );
            fs::remove_file(path).unwrap();
            fs::rename(&moved, path).unwrap();
        }
        for path in [&local, local.parent().unwrap(), &m.paths.downloads_dir()] {
            fs::rename(path, &moved).unwrap();
            symlink(&moved, path).unwrap();
            assert!(
                m.install_or_update(&prefix, Some(&local), None)
                    .await
                    .is_err(),
                "{path:?}"
            );
            fs::remove_file(path).unwrap();
            fs::rename(&moved, path).unwrap();
        }
        for path in [&packs, &pack] {
            fs::rename(path, &moved).unwrap();
            symlink(&moved, path).unwrap();
            assert!(inspect_clpk(&pack).is_err());
            assert!(inspect_clarity_status(&prefix).is_err());
            assert!(bootstrap().is_err());
            fs::remove_file(path).unwrap();
            fs::rename(&moved, path).unwrap();
        }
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
        assert_eq!(dir, prefix.join("drive_c/dewdrop-tools/dqxclarity"));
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
    async fn verified_install_checks_the_snapshot_before_publication() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let m = manager(prefix);
        let local = prefix.join("local.zip");
        fs::write(&local, fixture("", "verified", None)).unwrap();
        let sha = sha256_file(&local).unwrap();
        let target = isolated_clarity_dir(prefix);
        assert!(matches!(
            m.install_or_update_verified(prefix, Some(&local), None, Some("abc"))
                .await,
            Err(CoreError::InvalidDigest(64))
        ));
        assert!(matches!(
            m.install_or_update_verified(prefix, Some(&local), None, Some(&"0".repeat(64))).await,
            Err(CoreError::DigestMismatch { actual, .. }) if actual == sha
        ));
        assert!(!target.exists());
        let expected = format!(" {}\n", sha.to_uppercase());
        let result = m
            .install_or_update_verified(prefix, Some(&local), None, Some(&expected))
            .await
            .unwrap();
        assert_eq!(result.observed_zip_sha256, sha);
        assert_eq!(fs::read(target.join(EXE)).unwrap(), b"verified");

        fs::write(&local, b"invalid archive").unwrap();
        assert!(matches!(
            m.install_or_update_verified(prefix, Some(&local), None, Some(&sha))
                .await,
            Err(CoreError::DigestMismatch { .. })
        ));
        assert_eq!(fs::read(target.join(EXE)).unwrap(), b"verified");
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
        assert_eq!(english_pack_url(None).unwrap(), CLARITY_ENGLISH_PACK_URL);
        assert_eq!(
            english_pack_url(Some("v1.0_rc-1")).unwrap(),
            "https://github.com/dqx-translation-project/dqxclarity/releases/download/v1.0_rc-1/english.clpk"
        );
        assert!(
            release_url(Some("v1.0_rc-1"))
                .unwrap()
                .ends_with("/download/v1.0_rc-1/dqxclarity.zip")
        );
        for tag in ["", ".", "..", "a/b", "a b", "?x", "%2F"] {
            assert!(matches!(
                release_url(Some(tag)),
                Err(CoreError::InvalidClarityTag)
            ));
            assert!(matches!(
                english_pack_url(Some(tag)),
                Err(CoreError::InvalidClarityTag)
            ));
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
        pack_with_files(sha_mode, &["data.txt"])
    }

    fn pack_with_files(sha_mode: &str, files: &[&str]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"english").unwrap();
        }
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

    #[test]
    fn extract_mods_rejects_excess_directories_and_unsafe_entries() {
        use clpk::fixtures::{directories, first_header, special_file};
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        assert_eq!(extract_mods(&directories(1), root).unwrap(), 0);
        assert!(matches!(
            extract_mods(&directories(clpk::MAX_CLPK_ENTRIES + 1), root),
            Err(CoreError::ArchiveLimitExceeded("CLPK entry count"))
        ));
        let mut nonempty = directories(1);
        first_header(&mut nonempty)[24..28].copy_from_slice(&1u32.to_le_bytes());
        for payload in [special_file(0o010000), nonempty] {
            assert!(matches!(
                extract_mods(&payload, root),
                Err(CoreError::InvalidClpk("unsafe ZIP entry"))
            ));
        }
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    fn failed_publication_restores_previous_mods() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("mods");
        fs::create_dir(&mods).unwrap();
        fs::write(mods.join("old"), "keep").unwrap();
        // A missing staged tree forces NOREPLACE to fail after the backup rename.
        let stage = tempfile::tempdir_in(tmp.path()).unwrap();
        assert!(publish_mods(stage, &mods).is_err());
        assert_eq!(fs::read(mods.join("old")).unwrap(), b"keep");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn sync_rejects_unsafe_and_duplicate_paths_before_replacing_mods() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (m, dest, mods) = installed_pack(prefix);
        for bad in [
            "../escape",
            "/absolute",
            r"..\escape",
            "C:bad",
            "common/./FILE",
            r"COMMON\file",
            "user_settings.ini",
        ] {
            fs::write(&dest, pack_with_files("match", &["common/file", bad])).unwrap();
            assert!(m.sync_english_pack_mods(prefix).is_err(), "{bad}");
            assert_eq!(fs::read(mods.join("old")).unwrap(), b"old mod");
        }
        fs::write(&dest, clpk_fixture("bad")).unwrap();
        assert!(matches!(
            m.sync_english_pack_mods(prefix),
            Err(CoreError::DigestMismatch { .. })
        ));
        assert_eq!(fs::read(mods.join("old")).unwrap(), b"old mod");
    }

    fn installed_pack(prefix: &Path) -> (ClarityManager, PathBuf, PathBuf) {
        let mut m = manager(prefix);
        m.loopback_pack_url = Some("invalid".into());
        let dir = isolated_clarity_dir(prefix);
        let packs = dir.join("language-packs");
        fs::create_dir_all(&packs).unwrap();
        fs::write(dir.join(EXE), []).unwrap();
        let dest = packs.join(ENGLISH_PACK_FILE);
        fs::write(&dest, clpk_fixture("match")).unwrap();
        let root = crate::paths::default_dqx_dir(prefix);
        let mods = root.join("Game/mods");
        fs::create_dir_all(&mods).unwrap();
        fs::create_dir(root.join("Boot")).unwrap();
        for name in ["Boot/DQXBoot.exe", "Game/DQXGame.exe", "Game/version.dll"] {
            fs::write(root.join(name), []).unwrap();
        }
        fs::write(mods.join("old"), b"old mod").unwrap();
        (m, dest, mods)
    }

    #[tokio::test]
    async fn tagged_pack_validates_inputs_before_local_digest_or_download() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (m, dest, _) = installed_pack(prefix);
        let sha = sha256_file(&dest).unwrap();
        assert!(matches!(
            m.update_english_pack_for_tag(prefix, Some("../bad"), Some(&sha))
                .await,
            Err(CoreError::InvalidClarityTag)
        ));
        for malformed in ["abc", &"g".repeat(64)] {
            assert!(matches!(
                m.update_english_pack_for_tag(prefix, Some("v1"), Some(malformed))
                    .await,
                Err(CoreError::InvalidDigest(64))
            ));
        }
        let expected = format!(" {}\n", sha.to_uppercase());
        let result = m
            .update_english_pack_for_tag(prefix, Some("v1"), Some(&expected))
            .await
            .unwrap();
        assert_eq!(result.status, EnglishPackUpdateStatus::AlreadyUpToDate);
        assert!(!m.paths.downloads_dir().exists());
    }

    #[tokio::test]
    async fn pack_update_rebuilds_only_mod_files_and_leaves_secrets_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (mut m, dest, mods) = installed_pack(prefix);
        let ini = isolated_clarity_dir(prefix).join("user_settings.ini");
        let cache = prefix.join("drive_c/users/steamuser/AppData/Roaming/dqxclarity/cache");
        fs::create_dir_all(&cache).unwrap();
        let cookie = cache.join("session.cookie");
        fs::write(&ini, "SYNTHETIC").unwrap();
        fs::write(&cookie, "SYNTHETIC").unwrap();
        let watchers = [&ini, &cache, &cookie].map(|path| watch_secret(path));
        let pack = pack_with_files(
            "match",
            &[
                "common/file",
                r"menu\file",
                "plugins/test.dll",
                "dqxclarity/json/dict",
                "DqxClarity/hidden",
                "DQXCLARITY",
            ],
        );
        let sha = hex::encode(Sha256::digest(&pack));
        m.loopback_pack_url = Some(serve("200 OK", pack.clone()));
        let result = m
            .update_english_pack_for_tag(
                prefix,
                Some("v1"),
                Some(&format!(" {}\n", sha.to_uppercase())),
            )
            .await
            .unwrap();
        assert_eq!(
            result.status,
            EnglishPackUpdateStatus::UpdatedAndSynced { extracted_files: 3 }
        );
        assert_eq!(result.observed_file_sha256.as_deref(), Some(sha.as_str()));
        assert_eq!(fs::read(&dest).unwrap(), pack);
        for name in ["common/file", "menu/file", "plugins/test.dll"] {
            assert_eq!(fs::read(mods.join(name)).unwrap(), b"english");
        }
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 3);
        assert!(!mods.join("old").exists());
        let current = m.update_english_pack(prefix, Some(&sha)).await.unwrap();
        assert_eq!(current.status, EnglishPackUpdateStatus::AlreadyUpToDate);
        assert_eq!(current.observed_file_sha256, Some(sha));
        for watch in &watchers {
            assert_untouched(watch);
        }
    }

    #[tokio::test]
    async fn pack_update_rejects_both_digest_mismatches_before_publication() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (mut m, dest, mods) = installed_pack(prefix);
        let old = fs::read(&dest).unwrap();
        for (pack, expected) in [
            (clpk_fixture("bad"), None),
            (clpk_fixture("match"), Some("00".repeat(32))),
        ] {
            m.loopback_pack_url = Some(serve("200 OK", pack));
            assert!(matches!(
                m.update_english_pack(prefix, expected.as_deref()).await,
                Err(CoreError::DigestMismatch { .. })
            ));
            assert_eq!(fs::read(&dest).unwrap(), old);
            assert_eq!(fs::read(mods.join("old")).unwrap(), b"old mod");
        }
    }

    #[tokio::test]
    async fn multiple_packs_defer_before_download_even_for_uninspectable_packs() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (m, dest, mods) = installed_pack(prefix);
        let old = fs::read(&dest).unwrap();
        for name in ["es.clpk", "another.ZIP"] {
            let extra = dest.with_file_name(name);
            fs::write(&extra, []).unwrap();
            assert!(
                !inspect_clarity_status(prefix)
                    .unwrap()
                    .only_english_pack_present
            );
            let result = m.update_english_pack(prefix, None).await.unwrap();
            assert_eq!(
                result.status,
                EnglishPackUpdateStatus::DeferredMultiplePacks
            );
            assert_eq!(result.observed_file_sha256, None);
            assert!(m.sync_english_pack_mods(prefix).is_err());
            assert_eq!(fs::read(&dest).unwrap(), old);
            assert_eq!(fs::read(mods.join("old")).unwrap(), b"old mod");
            fs::remove_file(extra).unwrap();
        }
        assert!(!m.paths.downloads_dir().exists());
    }

    #[tokio::test]
    async fn fresh_pack_without_hook_never_creates_mods() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (mut m, dest, mods) = installed_pack(prefix);
        fs::remove_dir_all(&mods).unwrap();
        fs::remove_file(mods.with_file_name("version.dll")).unwrap();
        fs::remove_dir_all(dest.parent().unwrap()).unwrap();
        for expected in [
            EnglishPackUpdateStatus::Installed,
            EnglishPackUpdateStatus::UpdatedPackOnly,
        ] {
            let pack = clpk_fixture("match");
            m.loopback_pack_url = Some(serve("200 OK", pack.clone()));
            let result = m.update_english_pack(prefix, None).await.unwrap();
            assert_eq!(result.status, expected);
            assert_eq!(fs::read(&dest).unwrap(), pack);
            assert!(m.sync_english_pack_mods(prefix).is_err());
            assert!(!mods.exists());
        }
    }

    #[tokio::test]
    async fn stale_mods_can_be_synced_explicitly_or_with_matching_pack_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (m, dest, mods) = installed_pack(prefix);
        let sha = regular_sha256(open_regular(&dest).unwrap())
            .unwrap()
            .to_uppercase();
        let time = dest.symlink_metadata().unwrap().modified().unwrap();
        let stale = File::open(mods.join("old")).unwrap();
        stale.set_modified(time - Duration::from_secs(2)).unwrap();
        assert!(
            !inspect_clarity_status(prefix)
                .unwrap()
                .english_pack_newer_than_mods
        );
        stale.set_modified(time - Duration::from_secs(3)).unwrap();
        let status = inspect_clarity_status(prefix).unwrap();
        assert!(status.only_english_pack_present && status.english_pack_newer_than_mods);
        assert_eq!(m.sync_english_pack_mods(prefix).unwrap(), 1);
        assert!(!mods.join("old").exists());
        assert!(
            !inspect_clarity_status(prefix)
                .unwrap()
                .english_pack_newer_than_mods
        );
        File::open(mods.join("data.txt"))
            .unwrap()
            .set_modified(time - Duration::from_secs(10))
            .unwrap();
        let result = m.update_english_pack(prefix, Some(&sha)).await.unwrap();
        assert_eq!(
            result.status,
            EnglishPackUpdateStatus::UpdatedAndSynced { extracted_files: 1 }
        );
        assert!(
            !inspect_clarity_status(prefix)
                .unwrap()
                .english_pack_newer_than_mods
        );
    }

    #[test]
    fn mod_timestamps_ignore_symlinks_and_descendants_beyond_depth_three() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (_, dest, mods) = installed_pack(prefix);
        let time = dest.symlink_metadata().unwrap().modified().unwrap();
        let deep = mods.join("a/b/c");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("too-deep"), []).unwrap();
        let outside = prefix.join("outside");
        fs::create_dir(&outside).unwrap();
        symlink(&outside, mods.join("link")).unwrap();
        let watch = watch_secret(&outside);
        for name in ["old", "a", "a/b", "a/b/c"] {
            File::open(mods.join(name))
                .unwrap()
                .set_modified(time - Duration::from_secs(5))
                .unwrap();
        }
        assert!(
            inspect_clarity_status(prefix)
                .unwrap()
                .english_pack_newer_than_mods
        );
        File::open(deep).unwrap().set_modified(time).unwrap();
        assert!(
            !inspect_clarity_status(prefix)
                .unwrap()
                .english_pack_newer_than_mods
        );
        assert_untouched(&watch);
    }

    #[tokio::test]
    async fn update_and_sync_refuse_links_and_busy_prefixes() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let (m, dest, mods) = installed_pack(prefix);
        let lock = PrefixLock::acquire(prefix).unwrap();
        assert!(matches!(
            m.update_english_pack(prefix, None).await,
            Err(CoreError::PrefixLocked { .. })
        ));
        assert!(matches!(
            m.sync_english_pack_mods(prefix),
            Err(CoreError::PrefixLocked { .. })
        ));
        drop(lock);
        let old = fs::read(&dest).unwrap();
        for path in [&dest, &mods, dest.parent().unwrap()] {
            let target = prefix.join("outside");
            fs::rename(path, &target).unwrap();
            symlink(&target, path).unwrap();
            let watch = watch_secret(&target);
            assert!(m.update_english_pack(prefix, None).await.is_err());
            assert!(m.sync_english_pack_mods(prefix).is_err());
            assert_untouched(&watch);
            fs::remove_file(path).unwrap();
            fs::rename(&target, path).unwrap();
            assert_eq!(fs::read(&dest).unwrap(), old);
            assert_eq!(fs::read(mods.join("old")).unwrap(), b"old mod");
        }
        fs::hard_link(&dest, prefix.join("duplicate")).unwrap();
        assert!(m.update_english_pack(prefix, None).await.is_err());
        assert!(m.sync_english_pack_mods(prefix).is_err());
    }

    #[test]
    fn bootstrap_rejects_control_characters_before_creating_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let dir = isolated_clarity_dir(prefix);
        fs::create_dir_all(&dir).unwrap();
        let game = prefix.join("drive_c/Games/DQX\n[launcher]\ndirectlogin = True");
        for exe in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let path = game.join(exe);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        assert!(matches!(
            manager(prefix).bootstrap_fresh_settings(prefix, TranslationProviderKind::Ollama),
            Err(CoreError::InvalidPath(path)) if path == game
        ));
        assert!(!dir.join("user_settings.ini").try_exists().unwrap());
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
