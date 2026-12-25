//! Operations on dedicated Dewdrop prefixes.
pub mod deps;
pub mod snapshot;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Serialize;
use walkdir::WalkDir;

use crate::{
    CoreError, Result,
    lock::PrefixLock,
    paths::{AppPaths, safe_remove_dir_within},
    runtime::{CompatibilityBackend, LaunchRequest, ProcessRunner, SystemWineBackend},
};

#[derive(Debug, Serialize)]
pub struct EasyPlaySaveInfo {
    pub path: PathBuf,
    pub file_count: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct CacheClearReport {
    pub removed_paths: Vec<PathBuf>,
}

// Treat missing paths as absent, but never turn an inspection failure into permission to delete.
fn real_dir(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.is_dir()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

// Check intermediate components too. Wine can redirect Documents to the host.
fn real_subdir(root: &Path, relative: &str) -> Result<Option<PathBuf>> {
    let mut path = root.to_owned();
    for name in Path::new(relative) {
        path.push(name);
        if !real_dir(&path)? {
            return Ok(None);
        }
    }
    Ok(Some(path))
}

// Scan both layouts so a second drive_c cannot mask an older user's saves.
fn user_dirs(prefix: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut users = Vec::new();
    if !real_dir(prefix)? {
        return Ok(users);
    }
    for layout in ["drive_c", "pfx/drive_c"] {
        let Some(drive) = real_subdir(prefix, layout)? else {
            continue;
        };
        let dir = drive.join("users");
        if real_dir(&dir)? {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    users.push((drive.clone(), entry.path()));
                }
            }
        }
    }
    Ok(users)
}

/// Return the first nonempty save directory, counting regular files without reading them.
pub fn detect_easy_play_data(prefix_dir: &Path) -> Result<Option<EasyPlaySaveInfo>> {
    for (_, user) in user_dirs(prefix_dir)? {
        let Some(path) = real_subdir(&user, "Documents/My Games/DRAGON QUEST X")? else {
            continue;
        };
        let mut file_count = 0;
        for entry in WalkDir::new(&path)
            .follow_links(false)
            .follow_root_links(false)
        {
            if entry?.file_type().is_file() {
                file_count += 1;
            }
        }
        if file_count > 0 {
            return Ok(Some(EasyPlaySaveInfo { path, file_count }));
        }
    }
    Ok(None)
}

/// Only for a dedicated game prefix. Shared prefixes may contain other .NET apps.
pub fn clear_runtime_caches(prefix_dir: &Path, _lock: &PrefixLock) -> Result<CacheClearReport> {
    let mut report = CacheClearReport::default();
    for (drive, user) in user_dirs(prefix_dir)? {
        for relative in ["AppData/Local/Temp/.net", "AppData/Local/dxvk"] {
            if let Some(path) = real_subdir(&user, relative)? {
                safe_remove_dir_within(&path, &drive)?;
                report.removed_paths.push(path);
            }
        }
    }
    Ok(report)
}

pub struct PrefixManager {
    paths: AppPaths,
}

impl PrefixManager {
    pub fn new(paths: AppPaths) -> Self {
        Self { paths }
    }

    pub fn init_system_wine(
        backend: &SystemWineBackend,
        runner: &dyn ProcessRunner,
        prefix_dir: &Path,
        locale: Option<&str>,
    ) -> Result<()> {
        let spec = backend.build_launch_spec(&LaunchRequest {
            executable: "wineboot".into(),
            args: vec!["--init".into()],
            prefix_dir: prefix_dir.into(),
            locale: locale.map(str::to_owned),
            ..Default::default()
        })?;
        if prefix_dir.is_symlink() {
            return Err(CoreError::InvalidPath(prefix_dir.into()));
        }
        let _lock = PrefixLock::acquire(prefix_dir)?;
        let status = runner.run(&spec)?.status_code;
        if status != Some(0) {
            return Err(CoreError::PrefixInitFailed { status });
        }
        Ok(())
    }

    pub fn safe_delete_prefix(&self, profile: &str, confirm_easy_play_loss: bool) -> Result<()> {
        let root = self.paths.prefixes_dir();
        let prefix = self.paths.prefix_dir(profile)?;
        if !real_dir(&root)? || !real_dir(&prefix)? {
            return Err(CoreError::InvalidPath(prefix));
        }
        let _lock = PrefixLock::acquire(&prefix)?;
        if !confirm_easy_play_loss && let Some(info) = detect_easy_play_data(&prefix)? {
            return Err(CoreError::EasyPlayDataPresent { path: info.path });
        }
        safe_remove_dir_within(&prefix, &root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{FakeProcessRunner, ProcessOutput, WineWow64Mode};
    use std::os::unix::fs::symlink;

    #[test]
    fn wineboot_uses_backend_env_and_exclusive_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("new prefix");
        let runner = FakeProcessRunner::default();
        let backend = SystemWineBackend {
            wine: "/opt/wine".into(),
            mode: WineWow64Mode::Multilib,
            wine_major: 11,
        };
        let init = || PrefixManager::init_system_wine(&backend, &runner, &dir, Some("ja_JP.UTF-8"));
        for code in [0, 1] {
            runner.outputs.borrow_mut().push_back(Ok(ProcessOutput {
                status_code: Some(code),
                ..Default::default()
            }));
        }
        init().unwrap();
        assert!(matches!(
            init(),
            Err(CoreError::PrefixInitFailed { status: Some(1) })
        ));
        let _lock = PrefixLock::acquire(&dir).unwrap();
        assert!(matches!(init(), Err(CoreError::PrefixLocked { .. })));
        let spec = &runner.calls.borrow()[0];
        assert_eq!(spec.program, backend.wine);
        assert_eq!(spec.args, ["wineboot", "--init"]);
        assert!(spec.scrub_appimage_env);
        assert_eq!(spec.env["WINEPREFIX"], dir.to_str().unwrap());
        assert_eq!(spec.env["WINEARCH"], "wow64");
        assert_eq!(spec.env["LC_ALL"], "ja_JP.UTF-8");
    }

    #[test]
    fn saves_guard_deletion_even_with_two_layouts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let paths = AppPaths::from_roots(root, root, root, root).unwrap();
        let prefix = paths.prefix_dir("test").unwrap();
        let manager = PrefixManager::new(paths);
        let saves = prefix.join("drive_c/users/player/Documents/My Games/DRAGON QUEST X");
        fs::create_dir_all(prefix.join("pfx/drive_c")).unwrap();
        fs::create_dir_all(saves.join("sub")).unwrap();
        symlink(root, saves.join("link")).unwrap();
        assert!(detect_easy_play_data(&prefix).unwrap().is_none());
        fs::write(saves.join("sub/save"), b"test").unwrap();
        let info = detect_easy_play_data(&prefix).unwrap().unwrap();
        assert_eq!(info.path, saves);
        assert_eq!(info.file_count, 1);
        assert!(
            matches!(manager.safe_delete_prefix("test", false), Err(CoreError::EasyPlayDataPresent { path }) if path == saves)
        );
        assert!(saves.join("sub/save").is_file());
        let lock = PrefixLock::acquire(&prefix).unwrap();
        assert!(matches!(
            manager.safe_delete_prefix("test", true),
            Err(CoreError::PrefixLocked { .. })
        ));
        drop(lock);
        manager.safe_delete_prefix("test", true).unwrap();
        assert!(!prefix.exists());
    }

    #[test]
    fn redirected_documents_and_linked_prefix_are_never_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let paths = AppPaths::from_roots(root, root, root, root).unwrap();
        let prefix = paths.prefix_dir("test").unwrap();
        let user = prefix.join("pfx/drive_c/users/player");
        let external = root.join("My Games/DRAGON QUEST X");
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&external).unwrap();
        fs::write(external.join("keep"), b"keep").unwrap();
        symlink(root, user.join("Documents")).unwrap();
        assert!(detect_easy_play_data(&prefix).unwrap().is_none());
        symlink(root, paths.prefix_dir("linked").unwrap()).unwrap();
        let manager = PrefixManager::new(paths);
        assert!(manager.safe_delete_prefix("linked", true).is_err());
        assert!(!root.join(crate::lock::PREFIX_LOCK_FILE).exists());
        manager.safe_delete_prefix("test", false).unwrap();
        assert!(external.join("keep").is_file());
    }

    #[test]
    fn cleanup_only_removes_real_cache_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path().join("prefix");
        let lock = PrefixLock::acquire(&prefix).unwrap();
        let users = prefix.join("pfx/drive_c/users");
        let local = users.join("player/AppData/Local");
        let net = local.join("Temp/.net");
        let dxvk = local.join("dxvk");
        for dir in [&net, &dxvk, &local.join("Temp/keep")] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("test"), b"cached").unwrap();
        }
        let external = tmp.path().join("external");
        fs::create_dir_all(external.join("dxvk")).unwrap();
        fs::create_dir_all(users.join("other/AppData")).unwrap();
        symlink(&external, users.join("other/AppData/Local")).unwrap();
        symlink(&external, prefix.join("drive_c")).unwrap();
        let report = clear_runtime_caches(&prefix, &lock).unwrap();
        assert_eq!(report.removed_paths, [net.clone(), dxvk.clone()]);
        assert!(!net.exists() && !dxvk.exists());
        assert!(local.join("Temp/keep/test").exists());
        symlink(&external, &net).unwrap();
        symlink(&external, &dxvk).unwrap();
        assert!(
            clear_runtime_caches(&prefix, &lock)
                .unwrap()
                .removed_paths
                .is_empty()
        );
        assert!(net.is_symlink() && dxvk.is_symlink() && external.join("dxvk").is_dir());
    }
}
