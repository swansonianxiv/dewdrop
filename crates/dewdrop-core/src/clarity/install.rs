//! Install from a private snapshot, publishing only the audited release layout.
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufReader, Cursor, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use reqwest::{Client, Url, redirect};
use rustix::fs::{CWD, Mode, OFlags, RenameFlags, ResolveFlags, openat2, renameat_with};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use zip::ZipArchive;

use crate::{
    CoreError, Result,
    archive::{ArchiveFormat, ArchiveLimits, extract_safely},
    config::TranslationProviderKind,
    game::{DetectedInstallation, detect_dqx_in_prefix},
    hash::sha256_file,
    lock::PrefixLock,
    paths::{AppPaths, isolated_clarity_dir},
    runtime::catalog::validate_download_url,
};

use super::{
    ClpkDigestStatus, check_path, directory_exists, english_pack_newer_than_mods, game_directory,
    inspect_clpk, inspect_game_mods_populated, open_regular, provider_info, read_version,
    regular_exists, regular_sha256, scan_pack_files,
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
        .user_agent(concat!("Dewdrop/", env!("CARGO_PKG_VERSION")))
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

fn lock_pack_directory(prefix_dir: &Path) -> Result<(PrefixLock, PathBuf)> {
    if !directory_exists(prefix_dir)? {
        return Err(CoreError::InvalidPath(prefix_dir.into()));
    }
    regular_exists(&prefix_dir.join(crate::lock::PREFIX_LOCK_FILE))?;
    let lock = PrefixLock::acquire(prefix_dir)?;
    let install_dir = isolated_clarity_dir(prefix_dir);
    if !directory_exists(&install_dir)? {
        return Err(CoreError::ClarityMissing(install_dir.join(EXE)));
    }
    let packs = install_dir.join("language-packs");
    directory_exists(&packs)?;
    Ok((lock, packs))
}

fn validated_pack_sha(path: &Path) -> Result<String> {
    let inspection = inspect_clpk(path)?;
    if let ClpkDigestStatus::MismatchWithHeader { declared, actual } = inspection.digest_status {
        return Err(CoreError::DigestMismatch {
            expected: declared,
            actual,
        });
    }
    Ok(inspection.observed_file_sha256)
}

fn publish_pack(part: &Path, packs: &Path, dest: &Path, replace: bool, sha: &str) -> Result<()> {
    if !directory_exists(packs)? {
        fs::create_dir(packs)?;
    }
    let (mut file, staged) = tempfile::Builder::new()
        .suffix(".clpk.tmp")
        .tempfile_in(packs)?
        .into_parts();
    io::copy(
        &mut open_regular(part)?.take(CLARITY_MAX_ZIP_BYTES + 1),
        &mut file,
    )?;
    file.sync_all()?;
    drop(file);
    let actual = regular_sha256(&staged)?;
    if sha != actual {
        return Err(CoreError::DigestMismatch {
            expected: sha.into(),
            actual,
        });
    }
    if replace && regular_exists(dest)? {
        fs::rename(&staged, dest)?;
    } else {
        publish_new(&staged, dest)?;
    }
    Ok(())
}

fn rebuild_game_mods_from_clpk(game: &DetectedInstallation, clpk_path: &Path) -> Result<usize> {
    let game_dir = game_directory(game)?;
    let mods_dir = game_dir.join("mods");
    if !directory_exists(&mods_dir)? {
        return Err(CoreError::InvalidPath(mods_dir));
    }
    // Bind extraction to the exact bytes whose metadata and payload were inspected.
    let expected = validated_pack_sha(clpk_path)?;
    let mut bytes = Vec::new();
    open_regular(clpk_path)?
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
    let stage = tempfile::tempdir_in(game_dir)?;
    let staging_mods = stage.path().join("mods");
    fs::create_dir(&staging_mods)?;
    let count = extract_mods(&body[len..], &staging_mods)?;
    publish_mods(stage, &mods_dir)?;
    Ok(count)
}

fn publish_mods(stage: tempfile::TempDir, mods_dir: &Path) -> Result<()> {
    let backup = stage.path().join("old_mods");
    if !directory_exists(mods_dir)? {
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
    let mut offset = zip.central_directory_start();
    let mut seen = HashSet::new();
    let mut remaining = 512 * 1024 * 1024_u64;
    let mut extracted = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        // As in archive::extract_zip, raw duplicate names can hide central records.
        if entry.central_header_start() != offset {
            return Err(CoreError::InvalidClpk("duplicate ZIP entry"));
        }
        let lengths = payload
            .get(offset as usize + 28..offset as usize + 34)
            .ok_or(CoreError::InvalidClpk("truncated ZIP header"))?;
        offset += 46
            + lengths
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b) as u64)
                .sum::<u64>();

        let name = entry.name().replace('\\', "/");
        if entry.enclosed_name().is_none()
            || entry.is_symlink()
            || name.starts_with('/')
            || name.contains(':')
            || name.split('/').any(|part| part == "..")
        {
            return Err(CoreError::InvalidClpk("unsafe ZIP entry"));
        }
        if entry.is_dir() {
            continue;
        }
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
        let url = release_url(release_tag)?;
        if !directory_exists(prefix_dir)? {
            return Err(CoreError::InvalidPath(prefix_dir.into()));
        }
        regular_exists(&prefix_dir.join(crate::lock::PREFIX_LOCK_FILE))?;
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
        let (_lock, packs_dir) = lock_pack_directory(prefix_dir)?;
        let dest = packs_dir.join(ENGLISH_PACK_FILE);
        if regular_exists(&dest)? {
            return Ok(EnglishPackInstallResult {
                path: dest,
                status: EnglishPackStatus::AlreadyPresent,
                observed_file_sha256: None,
            });
        }
        let (part, sha) = self.download_english_pack(None).await?;
        publish_pack(&part, &packs_dir, &dest, false, &sha)?;
        Ok(EnglishPackInstallResult {
            path: dest,
            status: EnglishPackStatus::Installed,
            observed_file_sha256: Some(sha),
        })
    }

    async fn download_english_pack(
        &self,
        expected: Option<&str>,
    ) -> Result<(tempfile::TempPath, String)> {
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
        let sha = validated_pack_sha(&part)?;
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
        use EnglishPackUpdateStatus::*;
        let (_lock, packs_dir) = lock_pack_directory(prefix_dir)?;
        let dest = packs_dir.join(ENGLISH_PACK_FILE);
        let exists = regular_exists(&dest)?;
        let other_packs = scan_pack_files(&packs_dir)?.other_packs;
        let game = detect_dqx_in_prefix(prefix_dir)?;
        let hook_installed = match &game {
            Some(game) => regular_exists(&game_directory(game)?.join("version.dll"))?,
            None => false,
        };
        let populated = inspect_game_mods_populated(game.as_ref())?;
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
            let local = regular_sha256(&dest)?;
            if local.eq_ignore_ascii_case(expected) {
                let status = if let Some(game) = sync_game
                    && english_pack_newer_than_mods(&dest, Some(game))?
                {
                    UpdatedAndSynced {
                        extracted_files: rebuild_game_mods_from_clpk(game, &dest)?,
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

        let (part, sha) = self.download_english_pack(expected_file_sha256).await?;
        // Recheck after the network wait, before replacing any local files.
        if scan_pack_files(&packs_dir)?.other_packs != other_packs
            || regular_exists(&dest)? != exists
        {
            return Err(CoreError::InvalidLaunch(
                "Language packs changed during the update. Retry the update.",
            ));
        }
        publish_pack(&part, &packs_dir, &dest, exists, &sha)?;
        let status = if let Some(game) = sync_game {
            UpdatedAndSynced {
                extracted_files: rebuild_game_mods_from_clpk(game, &dest)?,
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
        let (_lock, packs_dir) = lock_pack_directory(prefix_dir)?;
        let dest = packs_dir.join(ENGLISH_PACK_FILE);
        if !regular_exists(&dest)? || scan_pack_files(&packs_dir)?.other_packs {
            return Err(CoreError::InvalidLaunch(
                "Sync requires en.clpk as the only language pack.",
            ));
        }
        let game =
            detect_dqx_in_prefix(prefix_dir)?.ok_or_else(|| CoreError::BaseGameNotInstalled {
                prefix: prefix_dir.into(),
            })?;
        let dir = game_directory(&game)?;
        if !regular_exists(&dir.join("version.dll"))? {
            return Err(CoreError::InvalidLaunch(
                "Install DragonHook before syncing English mods.",
            ));
        }
        rebuild_game_mods_from_clpk(&game, &dest)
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
        regular_exists(&prefix_dir.join(crate::lock::PREFIX_LOCK_FILE))?;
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
    use crate::clarity::{
        inspect_clarity_status,
        tests::{assert_untouched, watch_secret},
    };
    use std::{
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
            .update_english_pack(prefix, Some(&sha.to_uppercase()))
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
        let sha = regular_sha256(&dest).unwrap().to_uppercase();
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
