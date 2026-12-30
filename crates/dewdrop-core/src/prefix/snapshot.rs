//! Metadata-only snapshots for Wine and Proton. No recursive prefix copies.
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use rustix::fs::{CWD, OFlags, RenameFlags, renameat_with};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use uuid::Uuid;

use super::real_dir;
use crate::{
    CoreError, Result,
    lock::PrefixLock,
    paths::{AppPaths, validate_profile},
};

pub const PREFIX_METADATA_FILES: &[&str] = &[
    "system.reg",
    "user.reg",
    "userdef.reg",
    ".update-timestamp",
    "version",
    "tracked_files",
    "config_info",
];

const MAX_FILE: u64 = 64 << 20;
const MAX_MANIFEST: u64 = 64 << 10;
const MANIFEST: &str = "snapshot-meta.json";

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SnapshotFileEntry {
    pub relative_path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PrefixSnapshotMeta {
    pub id: String,
    pub profile: String,
    pub created_at: DateTime<Utc>,
    pub runtime_id: Option<String>,
    pub files: Vec<SnapshotFileEntry>,
}

fn require_dir(path: &Path) -> Result<()> {
    if !real_dir(path)? {
        return Err(CoreError::InvalidPath(path.into()));
    }
    Ok(())
}

// Reject symlinks even when they point to an existing directory or dangle.
fn backups_dir(paths: &AppPaths, profile: &str, create: bool) -> Result<PathBuf> {
    let dir = paths.backups_dir(profile)?;
    for path in [&paths.data_dir.join("backups"), &dir] {
        if path.is_symlink() {
            return Err(CoreError::InvalidPath(path.clone()));
        }
        if create {
            crate::paths::ensure_private_dir(path)?;
        }
    }
    Ok(dir)
}

fn regular_file(path: &Path, limit: u64) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() || meta.nlink() != 1 => {
            Err(CoreError::InvalidPath(path.into()))
        }
        Ok(meta) if meta.len() > limit => Err(CoreError::PrefixFileTooLarge { path: path.into() }),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn open_file(path: &Path) -> Result<File> {
    let file = File::options()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(CoreError::InvalidPath(path.into()));
    }
    Ok(file)
}

// Bound the stream even if the source grows after the initial size check.
fn copy_metadata(root: &Path, relative: &str, mut dest: impl Write) -> Result<SnapshotFileEntry> {
    let path = root.join(relative);
    let mut source = open_file(&path)?;
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut buf = [0; 64 * 1024];
    loop {
        let n = source.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > MAX_FILE {
            return Err(CoreError::PrefixFileTooLarge { path });
        }
        dest.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
    }
    Ok(SnapshotFileEntry {
        relative_path: relative.into(),
        size,
        sha256: hex::encode(hash.finalize()),
    })
}

pub fn create_snapshot(
    paths: &AppPaths,
    profile: &str,
    prefix_dir: &Path,
    _lock: &PrefixLock,
    runtime_id: Option<String>,
) -> Result<PrefixSnapshotMeta> {
    require_dir(prefix_dir)?;
    let backups = backups_dir(paths, profile, true)?;
    let stage = tempfile::Builder::new()
        .prefix(".staging-")
        .tempdir_in(&backups)?;
    let mut files = Vec::new();
    for layout in ["", "pfx/"] {
        if !layout.is_empty() && !real_dir(&prefix_dir.join("pfx"))? {
            continue;
        }
        for name in PREFIX_METADATA_FILES {
            let relative = format!("{layout}{name}");
            if !regular_file(&prefix_dir.join(&relative), MAX_FILE)? {
                continue;
            }
            let dest = stage.path().join(&relative);
            if !layout.is_empty() {
                crate::paths::create_private_dir_all(&stage.path().join("pfx"))?;
            }
            let mut file = File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(dest)?;
            files.push(copy_metadata(prefix_dir, &relative, &mut file)?);
            file.sync_all()?;
        }
    }
    if files.is_empty() {
        return Err(CoreError::EmptyPrefix {
            path: prefix_dir.into(),
        });
    }
    let meta = PrefixSnapshotMeta {
        id: Uuid::new_v4().to_string(),
        profile: profile.into(),
        created_at: Utc::now(),
        runtime_id,
        files,
    };
    let bytes = serde_json::to_vec_pretty(&meta)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(CoreError::InvalidSnapshot("manifest too large"));
    }
    let mut manifest = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(stage.path().join(MANIFEST))?;
    manifest.write_all(&bytes)?;
    manifest.sync_all()?;
    if real_dir(&stage.path().join("pfx"))? {
        File::open(stage.path().join("pfx"))?.sync_all()?;
    }
    File::open(stage.path())?.sync_all()?;
    renameat_with(
        CWD,
        stage.path(),
        CWD,
        backups.join(&meta.id),
        RenameFlags::NOREPLACE,
    )
    .map_err(io::Error::from)?;
    let _ = stage.keep();
    File::open(backups)?.sync_all()?;
    Ok(meta)
}

fn read_manifest(root: &Path, profile: &str, id: &str) -> Result<PrefixSnapshotMeta> {
    require_dir(root)?;
    let path = root.join(MANIFEST);
    if !regular_file(&path, MAX_MANIFEST)? {
        return Err(CoreError::InvalidSnapshot("missing manifest"));
    }
    let mut bytes = Vec::new();
    open_file(&path)?
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(CoreError::InvalidSnapshot("manifest too large"));
    }
    let meta: PrefixSnapshotMeta = serde_json::from_slice(&bytes)
        .map_err(|_| CoreError::InvalidSnapshot("malformed manifest"))?;
    if meta.profile != profile || meta.id != id || meta.files.is_empty() {
        return Err(CoreError::InvalidSnapshot("empty or mismatched manifest"));
    }
    let mut seen = HashSet::new();
    for entry in &meta.files {
        let relative = entry.relative_path.as_str();
        let name = relative.strip_prefix("pfx/").unwrap_or(relative);
        if !PREFIX_METADATA_FILES.contains(&name)
            || !seen.insert(relative)
            || entry.size > MAX_FILE
            || entry.sha256.len() != 64
            || !entry.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(CoreError::InvalidSnapshot("invalid file entry"));
        }
    }
    Ok(meta)
}

pub fn list_snapshots(paths: &AppPaths, profile: &str) -> Result<Vec<PrefixSnapshotMeta>> {
    let backups = backups_dir(paths, profile, false)?;
    let dirs = match fs::read_dir(backups) {
        Ok(dirs) => dirs,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut snapshots = Vec::new();
    for dir in dirs {
        let dir = dir?;
        let name = dir.file_name();
        let Some(id) = name.to_str() else { continue };
        if dir.file_type()?.is_dir() && !id.starts_with('.') {
            match read_manifest(&dir.path(), profile, id) {
                Ok(meta) => snapshots.push(meta),
                Err(err) => {
                    tracing::warn!(snapshot = %id, error = %err, "skipping unreadable prefix snapshot")
                }
            }
        }
    }
    snapshots.sort_by_key(|meta| std::cmp::Reverse(meta.created_at));
    Ok(snapshots)
}

fn verify_copy(root: &Path, entry: &SnapshotFileEntry, dest: impl Write) -> Result<()> {
    let actual = copy_metadata(root, &entry.relative_path, dest)?;
    if !actual.sha256.eq_ignore_ascii_case(&entry.sha256) {
        return Err(CoreError::DigestMismatch {
            expected: entry.sha256.clone(),
            actual: actual.sha256,
        });
    }
    if actual.size != entry.size {
        return Err(CoreError::InvalidSnapshot("file size mismatch"));
    }
    Ok(())
}

/// Verify the whole snapshot before staging anything in the prefix. Publication
/// is atomic per file, so an interrupted restore can be rerun from the snapshot.
pub fn restore_snapshot(
    paths: &AppPaths,
    profile: &str,
    prefix_dir: &Path,
    _lock: &PrefixLock,
    snapshot_id: &str,
) -> Result<PrefixSnapshotMeta> {
    validate_profile(snapshot_id)?;
    let root = backups_dir(paths, profile, false)?.join(snapshot_id);
    let meta = read_manifest(&root, profile, snapshot_id)?;
    require_dir(prefix_dir)?;
    let has_pfx = meta
        .files
        .iter()
        .any(|f| f.relative_path.starts_with("pfx/"));
    let pfx = prefix_dir.join("pfx");
    if has_pfx {
        require_dir(&root.join("pfx"))?;
        if pfx.is_symlink() || (pfx.try_exists()? && !real_dir(&pfx)?) {
            return Err(CoreError::InvalidPath(pfx));
        }
    }
    for entry in &meta.files {
        regular_file(&prefix_dir.join(&entry.relative_path), MAX_FILE)?;
        regular_file(&root.join(&entry.relative_path), MAX_FILE)?;
        verify_copy(&root, entry, io::sink())?;
    }
    if has_pfx && !real_dir(&pfx)? {
        fs::create_dir(&pfx)?;
    }
    let mut staged = Vec::new();
    for entry in &meta.files {
        let dest = prefix_dir.join(&entry.relative_path);
        let mut tmp = NamedTempFile::new_in(dest.parent().expect("allowlisted file has a parent"))?;
        verify_copy(&root, entry, &mut tmp)?;
        tmp.as_file().sync_all()?;
        staged.push((tmp, dest));
    }
    for (tmp, dest) in staged {
        tmp.persist(dest).map_err(|e| e.error)?;
    }
    if has_pfx {
        File::open(pfx)?.sync_all()?;
    }
    File::open(prefix_dir)?.sync_all()?;
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn fixture(root: &Path) -> (AppPaths, PathBuf, PrefixLock) {
        let paths = AppPaths::from_roots(root, root, root, root).unwrap();
        let prefix = paths.prefix_dir("test").unwrap();
        let lock = PrefixLock::acquire(&prefix).unwrap();
        (paths, prefix, lock)
    }

    #[test]
    fn unreadable_snapshot_does_not_hide_valid_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let (paths, prefix, lock) = fixture(tmp.path());
        fs::write(prefix.join("version"), b"before").unwrap();
        let snapshot = create_snapshot(&paths, "test", &prefix, &lock, None).unwrap();
        let backups = paths.backups_dir("test").unwrap();
        for dir in [backups.as_path(), backups.parent().unwrap()] {
            assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
        }
        fs::create_dir(backups.join("stray")).unwrap();
        let listed = list_snapshots(&paths, "test").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, snapshot.id);
    }

    #[test]
    fn round_trip_both_layouts_and_reject_late_corruption_before_replacing_anything() {
        let tmp = tempfile::tempdir().unwrap();
        let (paths, prefix, lock) = fixture(tmp.path());
        let game = prefix.join("pfx/drive_c/game");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("data"), b"do not copy").unwrap();
        fs::write(prefix.join("system.reg"), b"old").unwrap();
        fs::write(prefix.join("pfx/user.reg"), b"save").unwrap();
        assert!(list_snapshots(&paths, "test").unwrap().is_empty());
        let first = create_snapshot(&paths, "test", &prefix, &lock, Some("wine".into())).unwrap();
        let backup = paths.backups_dir("test").unwrap().join(&first.id);
        assert_eq!(
            first
                .files
                .iter()
                .map(|f| f.relative_path.as_str())
                .collect::<Vec<_>>(),
            ["system.reg", "pfx/user.reg"]
        );
        assert!(!backup.join("pfx/drive_c").exists());
        assert_eq!(first.files[1].size, 4);
        assert_eq!(
            first.files[1].sha256,
            crate::hash::sha256_file(&backup.join("pfx/user.reg")).unwrap()
        );
        fs::write(prefix.join("system.reg"), b"new").unwrap();
        fs::write(prefix.join("pfx/user.reg"), b"live").unwrap();
        let second = create_snapshot(&paths, "test", &prefix, &lock, None).unwrap();
        let list = list_snapshots(&paths, "test").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], second);
        assert_eq!(list[1], first);

        fs::write(backup.join("pfx/user.reg"), b"evil").unwrap();
        let restore = || restore_snapshot(&paths, "test", &prefix, &lock, &first.id);
        assert!(matches!(restore(), Err(CoreError::DigestMismatch { .. })));
        assert_eq!(fs::read(prefix.join("system.reg")).unwrap(), b"new");
        assert_eq!(fs::read(prefix.join("pfx/user.reg")).unwrap(), b"live");
        fs::write(backup.join("pfx/user.reg"), b"save").unwrap();
        assert_eq!(restore().unwrap(), first);
        assert_eq!(fs::read(prefix.join("system.reg")).unwrap(), b"old");
        assert_eq!(fs::read(prefix.join("pfx/user.reg")).unwrap(), b"save");
        assert_eq!(fs::read(game.join("data")).unwrap(), b"do not copy");
    }

    #[test]
    fn empty_oversized_or_linked_sources_cannot_publish() {
        let tmp = tempfile::tempdir().unwrap();
        let (paths, prefix, lock) = fixture(tmp.path());
        let create = || create_snapshot(&paths, "test", &prefix, &lock, None);
        symlink(".", prefix.join("pfx")).unwrap();
        assert!(matches!(create(), Err(CoreError::EmptyPrefix { .. })));
        let reg = prefix.join("system.reg");
        File::create(&reg).unwrap().set_len(MAX_FILE + 1).unwrap();
        assert!(matches!(
            create(),
            Err(CoreError::PrefixFileTooLarge { .. })
        ));
        fs::remove_file(&reg).unwrap();
        symlink("/dev/null", &reg).unwrap();
        assert!(matches!(create(), Err(CoreError::InvalidPath(_))));
        assert_eq!(
            fs::read_dir(paths.backups_dir("test").unwrap())
                .unwrap()
                .count(),
            0
        );
        fs::remove_file(&reg).unwrap();
        fs::write(&reg, b"ok").unwrap();
        assert_eq!(create().unwrap().files.len(), 1);
    }

    #[test]
    fn manifest_scope_and_paths_are_strict() {
        let tmp = tempfile::tempdir().unwrap();
        let (paths, prefix, lock) = fixture(tmp.path());
        fs::write(prefix.join("version"), b"before").unwrap();
        let mut meta = create_snapshot(&paths, "test", &prefix, &lock, None).unwrap();
        let manifest = paths
            .backups_dir("test")
            .unwrap()
            .join(&meta.id)
            .join(MANIFEST);
        fs::write(prefix.join("version"), b"after").unwrap();
        let restore = |id: &str| restore_snapshot(&paths, "test", &prefix, &lock, id);
        assert!(restore("../test").is_err());
        for bad in [
            "../version",
            "/version",
            "pfx/../version",
            "pfx//version",
            "pfx/pfx/version",
            "drive_c/version",
            "user_settings.ini",
        ] {
            meta.files[0].relative_path = bad.into();
            fs::write(&manifest, serde_json::to_vec(&meta).unwrap()).unwrap();
            assert!(matches!(
                restore(&meta.id),
                Err(CoreError::InvalidSnapshot(_))
            ));
        }
        meta.files[0].relative_path = "version".into();
        meta.profile = "other".into();
        fs::write(&manifest, serde_json::to_vec(&meta).unwrap()).unwrap();
        assert!(matches!(
            restore(&meta.id),
            Err(CoreError::InvalidSnapshot(_))
        ));
        assert_eq!(fs::read(prefix.join("version")).unwrap(), b"after");
    }

    #[test]
    fn refuse_linked_backup_and_live_destinations() {
        let tmp = tempfile::tempdir().unwrap();
        let (paths, prefix, lock) = fixture(tmp.path());
        let live = prefix.join("pfx");
        fs::create_dir(&live).unwrap();
        fs::write(live.join("version"), b"before").unwrap();
        let meta = create_snapshot(&paths, "test", &prefix, &lock, None).unwrap();
        let backup = paths
            .backups_dir("test")
            .unwrap()
            .join(&meta.id)
            .join("pfx");
        let restore = || restore_snapshot(&paths, "test", &prefix, &lock, &meta.id);
        let outside = tmp.path().join("version");
        fs::write(&outside, b"before").unwrap();
        fs::remove_dir_all(&live).unwrap();
        symlink(tmp.path(), &live).unwrap();
        assert!(restore().is_err());
        fs::remove_file(&live).unwrap();
        fs::remove_file(backup.join("version")).unwrap();
        symlink(&outside, backup.join("version")).unwrap();
        assert!(restore().is_err());
        assert!(!live.exists());
        fs::remove_file(backup.join("version")).unwrap();
        fs::write(backup.join("version"), b"before").unwrap();
        restore().unwrap();
        assert_eq!(fs::read(live.join("version")).unwrap(), b"before");
        assert_eq!(fs::read(&outside).unwrap(), b"before");
    }
}
