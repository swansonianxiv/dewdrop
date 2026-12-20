use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use serde::Serialize;

use crate::{CoreError, Result};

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
        fn app(root: &Path) -> Result<PathBuf> {
            if !root.is_absolute() || root.components().any(|c| c == Component::ParentDir) {
                return Err(CoreError::InvalidPath(root.into()));
            }
            Ok(root.components().collect::<PathBuf>().join("dqxpenguin"))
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

pub fn isolated_clarity_dir(prefix_dir: &Path) -> PathBuf {
    resolve_prefix_drive_c(prefix_dir).join("dqxpenguin-tools/dqxclarity")
}

pub fn safe_remove_dir_within(target: &Path, allowed_root: &Path) -> Result<()> {
    let root = allowed_root.canonicalize()?;
    let dir = target.canonicalize()?;
    if dir == root || !dir.starts_with(&root) || target.is_symlink() {
        return Err(CoreError::InvalidPath(target.into()));
    }
    Ok(fs::remove_dir_all(dir)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn xdg_and_profile_boundaries() {
        let p = AppPaths::from_roots("/a/./", "/b//", "/c", "/d").unwrap();
        assert_eq!(p.config_file(), Path::new("/a/dqxpenguin/config.toml"));
        assert_eq!(
            p.prefix_dir("one").unwrap(),
            Path::new("/b/dqxpenguin/prefixes/one")
        );
        assert_eq!(
            p.backups_dir("two").unwrap(),
            Path::new("/b/dqxpenguin/backups/two")
        );
        assert_eq!(p.downloads_dir(), Path::new("/c/dqxpenguin/downloads"));
        assert_eq!(p.logs_dir(), Path::new("/d/dqxpenguin/logs"));
        for bad in ["", ".", "..", "/x", "a/b", "../x", "x/"] {
            assert!(p.prefix_dir(bad).is_err());
            assert!(p.backups_dir(bad).is_err());
        }
        assert!(AppPaths::from_roots("a", "/b", "/c", "/d").is_err());
        assert!(AppPaths::from_roots("/a/../b", "/b", "/c", "/d").is_err());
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
            root.join("pfx/drive_c/dqxpenguin-tools/dqxclarity")
        );
        assert_eq!(
            default_dqx_dir(root),
            root.join("pfx/drive_c/Program Files (x86)/SquareEnix/DRAGON QUEST X")
        );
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
