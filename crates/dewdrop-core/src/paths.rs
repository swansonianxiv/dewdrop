use std::{
    fs::{self, File},
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
};

use rustix::fs::{Mode, OFlags, ResolveFlags, open, openat2};
use serde::Serialize;

use crate::{CoreError, Result};

pub const APP_DIR_NAME: &str = "dewdrop";
pub const LEGACY_APP_DIR_NAME: &str = "dqxpenguin";

#[derive(Debug, Serialize)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub state_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let root = |dir: Option<PathBuf>, name: &str| {
            dir.ok_or_else(|| CoreError::InvalidPath(name.into()))
        };
        Self::from_roots(
            root(dirs::config_dir(), "XDG_CONFIG_HOME")?,
            root(dirs::data_dir(), "XDG_DATA_HOME")?,
            root(dirs::cache_dir(), "XDG_CACHE_HOME")?,
            root(dirs::state_dir(), "XDG_STATE_HOME")?,
        )
    }

    /// Takes XDG base directories, without the application name.
    pub fn from_roots(
        config: impl AsRef<Path>,
        data: impl AsRef<Path>,
        cache: impl AsRef<Path>,
        state: impl AsRef<Path>,
    ) -> Result<Self> {
        fn exists_any(path: &Path) -> bool {
            fs::symlink_metadata(path).is_ok()
        }
        fn app(root: &Path) -> Result<PathBuf> {
            if !root.is_absolute() || root.components().any(|c| c == Component::ParentDir) {
                return Err(CoreError::InvalidPath(root.into()));
            }
            let base = root.components().collect::<PathBuf>();
            let primary = base.join(APP_DIR_NAME);
            if !exists_any(&primary) {
                let legacy = base.join(LEGACY_APP_DIR_NAME);
                if is_real_dir(&legacy) {
                    return Ok(legacy);
                }
            }
            Ok(primary)
        }
        Ok(Self {
            config_dir: app(config.as_ref())?,
            data_dir: app(data.as_ref())?,
            cache_dir: app(cache.as_ref())?,
            state_dir: app(state.as_ref())?,
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }
    pub fn runtimes_dir(&self) -> PathBuf {
        self.data_dir.join("runtimes")
    }
    pub fn prefixes_dir(&self) -> PathBuf {
        self.data_dir.join("prefixes")
    }
    pub fn prefix_dir(&self, profile: &str) -> Result<PathBuf> {
        validate_profile(profile)?;
        Ok(self.prefixes_dir().join(profile))
    }
    pub fn backups_dir(&self, profile: &str) -> Result<PathBuf> {
        validate_profile(profile)?;
        Ok(self.data_dir.join("backups").join(profile))
    }
    pub fn manifests_dir(&self) -> PathBuf {
        self.data_dir.join("manifests")
    }
    pub fn downloads_dir(&self) -> PathBuf {
        self.cache_dir.join("downloads")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.state_dir.join("logs")
    }
}

/// Leave existing directories alone, including pinned /proc/self/fd handles.
pub fn create_private_dir_all(path: &Path) -> Result<()> {
    if !path.is_dir() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)?;
    }
    Ok(())
}

/// Only tighten directories owned by the application, never a symlink target.
pub fn ensure_private_dir(path: &Path) -> Result<()> {
    let path: PathBuf = path.components().collect();
    match create_private_dir_all(&path) {
        Err(CoreError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(CoreError::InvalidPath(path));
        }
        result => result?,
    }
    if !fs::symlink_metadata(&path)?.is_dir() {
        return Err(CoreError::InvalidPath(path));
    }
    // Pin the directory so a replacement symlink cannot redirect chmod.
    let dir = open_root(&path, OFlags::PATH)?;
    fs::set_permissions(fd_path(&dir), fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// Reject traversal and locations reserved for private data before accessing them.
pub fn is_protected_path(path: &Path, reject_machine_id: bool) -> bool {
    let Ok(absolute) = std::path::absolute(path) else {
        return true;
    };
    let mut clarity = false;
    for part in absolute.components() {
        let name = part.as_os_str();
        if part == Component::ParentDir
            || name.eq_ignore_ascii_case("user_settings.ini")
            || (reject_machine_id && name.eq_ignore_ascii_case("machine-id"))
            || (clarity && name.eq_ignore_ascii_case("cache"))
        {
            return true;
        }
        clarity = name.eq_ignore_ascii_case("dqxclarity");
    }
    false
}

// Use the pinned descriptor for APIs such as read_dir and tempfile that only
// take paths. The caller must retain the file for the duration of the operation.
pub(crate) fn fd_path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// Follow host aliases above the trust boundary only. Normalize trailing
/// separators so the kernel cannot follow a final symlink before NOFOLLOW.
pub(crate) fn open_root(path: &Path, flags: OFlags) -> io::Result<File> {
    let path: PathBuf = path.components().collect();
    let fd = open(
        &path,
        flags | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW,
        Mode::empty(),
    )?;
    Ok(File::from(fd))
}

pub(crate) fn open_beneath(
    root: &File,
    relative: &Path,
    flags: OFlags,
    mode: Mode,
) -> io::Result<File> {
    Ok(File::from(openat2(
        root,
        relative,
        flags | OFlags::CLOEXEC,
        mode,
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
    )?))
}

pub(crate) fn validate_profile(profile: &str) -> Result<()> {
    if profile.trim().is_empty()
        || profile.contains(['/', '\\', '\0'])
        || matches!(profile, "." | "..")
    {
        return Err(CoreError::InvalidPath(profile.into()));
    }
    Ok(())
}

pub fn resolve_prefix_drive_c(prefix_dir: &Path) -> PathBuf {
    let pfx = prefix_dir.join("pfx");
    if !pfx.is_symlink() && pfx.join("drive_c").is_dir() {
        pfx.join("drive_c")
    } else {
        prefix_dir.join("drive_c")
    }
}

pub fn default_dqx_dir(prefix_dir: &Path) -> PathBuf {
    resolve_prefix_drive_c(prefix_dir).join("Program Files (x86)/SquareEnix/DRAGON QUEST X")
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

pub fn isolated_clarity_dir(prefix_dir: &Path) -> PathBuf {
    let drive_c = resolve_prefix_drive_c(prefix_dir);
    let primary = drive_c.join("dewdrop-tools/dqxclarity");
    if fs::symlink_metadata(&primary).is_err() {
        let legacy_parent = drive_c.join("dqxpenguin-tools");
        let legacy = legacy_parent.join("dqxclarity");
        if is_real_dir(&legacy_parent) && is_real_dir(&legacy) {
            return legacy;
        }
    }
    primary
}

pub fn safe_remove_dir_within(target: &Path, allowed_root: &Path) -> Result<()> {
    let root_fd = open_root(allowed_root, OFlags::PATH)?;
    let root: PathBuf = allowed_root.components().collect();
    let target: PathBuf = target.components().collect();
    // Reject parent traversal and reserved data paths before resolving any child.
    if is_protected_path(&target, false) {
        return Err(CoreError::InvalidPath(target));
    }
    let invalid = || CoreError::InvalidPath(target.clone());
    let rel = target.strip_prefix(root).map_err(|_| invalid())?;
    let leaf = rel.file_name().ok_or_else(invalid)?;
    let flags = OFlags::PATH | OFlags::DIRECTORY;
    let target_fd = open_beneath(&root_fd, rel, flags, Mode::empty())?;
    let resolved = fs::read_link(fd_path(&target_fd))?;
    if resolved == fs::read_link(fd_path(&root_fd))? || is_protected_path(&resolved, false) {
        return Err(invalid());
    }
    // Keep the parent pinned while remove_dir_all operates on the leaf by name.
    let parent_fd = match rel.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(parent) => open_beneath(&root_fd, parent, flags, Mode::empty())?,
        None => root_fd,
    };
    fs::remove_dir_all(fd_path(&parent_fd).join(leaf))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn protected_names_are_case_insensitive_and_machine_id_is_optional() {
        for path in [
            "../report",
            "some/User_Settings.INI",
            "/var/DQXClarity/Cache/sub/file",
        ] {
            assert!(is_protected_path(Path::new(path), false));
        }
        let id = Path::new("/etc/machine-id");
        assert!(!is_protected_path(id, false));
        assert!(is_protected_path(id, true));
        assert!(!is_protected_path(Path::new("cache/dewdrop/report"), true));
    }

    #[test]
    fn xdg_and_profile_boundaries() {
        let p = AppPaths::from_roots("/a/./", "/b//", "/c", "/d").unwrap();
        assert_eq!(p.config_file(), Path::new("/a/dewdrop/config.toml"));
        assert_eq!(
            p.prefix_dir("one").unwrap(),
            Path::new("/b/dewdrop/prefixes/one")
        );
        assert_eq!(
            p.backups_dir("two").unwrap(),
            Path::new("/b/dewdrop/backups/two")
        );
        assert_eq!(p.downloads_dir(), Path::new("/c/dewdrop/downloads"));
        assert_eq!(p.logs_dir(), Path::new("/d/dewdrop/logs"));
        for bad in ["", ".", "..", "/x", "a/b", "../x", "x/"] {
            assert!(p.prefix_dir(bad).is_err());
            assert!(p.backups_dir(bad).is_err());
        }
        assert!(AppPaths::from_roots("a", "/b", "/c", "/d").is_err());
        assert!(AppPaths::from_roots("/a/../b", "/b", "/c", "/d").is_err());
    }

    #[test]
    fn legacy_dqxpenguin_paths_fallback_safely() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let target = root.join("elsewhere");
        fs::create_dir_all(&target).unwrap();

        // Symlinked legacy XDG directory is ignored.
        let cfg = root.join("cfg");
        let data = root.join("data");
        fs::create_dir_all(&cfg).unwrap();
        fs::create_dir_all(&data).unwrap();
        symlink(&target, cfg.join("dqxpenguin")).unwrap();
        fs::create_dir_all(data.join("dqxpenguin")).unwrap();
        let paths = AppPaths::from_roots(&cfg, &data, root, root).unwrap();
        assert_eq!(paths.config_dir, cfg.join("dewdrop"));
        assert_eq!(paths.data_dir, data.join("dqxpenguin"));

        // Primary takes precedence once created.
        fs::create_dir_all(data.join("dewdrop")).unwrap();
        let paths = AppPaths::from_roots(&cfg, &data, root, root).unwrap();
        assert_eq!(paths.data_dir, data.join("dewdrop"));

        // Isolated clarity dir: real legacy directory used when primary absent; symlinks ignored.
        let prefix = root.join("prefix");
        let drive_c = prefix.join("drive_c");
        fs::create_dir_all(&drive_c).unwrap();
        symlink(&target, drive_c.join("dqxpenguin-tools")).unwrap();
        assert_eq!(
            isolated_clarity_dir(&prefix),
            drive_c.join("dewdrop-tools/dqxclarity")
        );
        fs::remove_file(drive_c.join("dqxpenguin-tools")).unwrap();
        fs::create_dir_all(drive_c.join("dqxpenguin-tools")).unwrap();
        symlink(&target, drive_c.join("dqxpenguin-tools/dqxclarity")).unwrap();
        assert_eq!(
            isolated_clarity_dir(&prefix),
            drive_c.join("dewdrop-tools/dqxclarity")
        );
        fs::remove_file(drive_c.join("dqxpenguin-tools/dqxclarity")).unwrap();
        fs::create_dir_all(drive_c.join("dqxpenguin-tools/dqxclarity")).unwrap();
        assert_eq!(
            isolated_clarity_dir(&prefix),
            drive_c.join("dqxpenguin-tools/dqxclarity")
        );
        fs::create_dir_all(drive_c.join("dewdrop-tools/dqxclarity")).unwrap();
        assert_eq!(
            isolated_clarity_dir(&prefix),
            drive_c.join("dewdrop-tools/dqxclarity")
        );
    }

    #[test]
    fn prefix_layouts_and_isolation() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        symlink(".", root.join("pfx")).unwrap();
        assert_eq!(resolve_prefix_drive_c(root), root.join("drive_c"));
        fs::remove_file(root.join("pfx")).unwrap();
        fs::create_dir(root.join("pfx")).unwrap();
        assert_eq!(resolve_prefix_drive_c(root), root.join("drive_c"));
        fs::create_dir(root.join("pfx/drive_c")).unwrap();
        assert_eq!(
            isolated_clarity_dir(root),
            root.join("pfx/drive_c/dewdrop-tools/dqxclarity")
        );
        assert_eq!(
            default_dqx_dir(root),
            root.join("pfx/drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X")
        );
    }

    #[test]
    fn private_directories_support_pinned_handles_and_reject_redirected_chmod() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("real");
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let pinned = File::open(&dir).unwrap();
        create_private_dir_all(&fd_path(&pinned)).unwrap();
        let alias = tmp.path().join("alias");
        symlink(&dir, &alias).unwrap();
        for path in [&alias, &alias.join(".")] {
            assert!(matches!(
                ensure_private_dir(path),
                Err(CoreError::InvalidPath(_))
            ));
        }
        assert_eq!(
            pinned.metadata().unwrap().permissions().mode() & 0o777,
            0o755
        );
        ensure_private_dir(&dir).unwrap();
        assert_eq!(
            pinned.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        let file = tmp.path().join("file");
        fs::write(&file, []).unwrap();
        assert!(matches!(
            ensure_private_dir(&file),
            Err(CoreError::InvalidPath(_))
        ));
    }

    #[test]
    fn removal_rejects_protected_paths_internal_symlinks_and_linked_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let real = root.join("real");
        let alias = root.join("alias");
        fs::create_dir_all(real.join("sub")).unwrap();
        let protected = real.join("dqxclarity/cache");
        fs::create_dir_all(&protected).unwrap();
        assert!(safe_remove_dir_within(&protected, root).is_err());
        assert!(protected.is_dir());
        symlink(&real, &alias).unwrap();
        assert!(safe_remove_dir_within(&alias.join("sub"), root).is_err());
        assert!(safe_remove_dir_within(&alias.join("sub"), &alias.join(".")).is_err());
        assert!(safe_remove_dir_within(&alias.join("."), root).is_err());
        assert!(real.join("sub").is_dir());
        safe_remove_dir_within(&real.join("sub"), root).unwrap();
        assert!(!real.join("sub").exists());
    }

    #[test]
    fn removal_requires_strict_descendant() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("data");
        let other = tmp.path().join("data2");
        fs::create_dir_all(root.join("child")).unwrap();
        fs::create_dir_all(other.join("keep")).unwrap();
        symlink(&other, root.join("out")).unwrap();
        for path in [
            &root,
            &other,
            &root.join("out/keep"),
            &root.join("child/.."),
        ] {
            assert!(safe_remove_dir_within(path, &root).is_err());
        }
        safe_remove_dir_within(&root.join("child"), &root).unwrap();
        assert!(!root.join("child").exists());
        assert!(other.join("keep").is_dir());
    }
}
