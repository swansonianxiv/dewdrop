use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::Result;

pub const DQX_WIN_GAME_DIR: &str = r"C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game";
const DEFAULT_ROOT: &str = "Program Files (x86)/SquareEnix/DRAGON QUEST X";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedInstallation {
    pub root_dir: PathBuf,
    pub boot_exe: PathBuf,
    pub launcher_exe: Option<PathBuf>,
    pub game_exe: PathBuf,
    pub config_exe: Option<PathBuf>,
    pub updater_exe: Option<PathBuf>,
    pub title_exe: Option<PathBuf>,
}

pub(super) fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    // Linux follows a final symlink even for lstat when given a trailing slash.
    let path = path.components().as_path();
    match path.symlink_metadata() {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn real_dir(path: &Path) -> Result<bool> {
    Ok(metadata(path)?.is_some_and(|m| m.is_dir()))
}

pub(super) fn regular_file(path: PathBuf) -> Result<Option<PathBuf>> {
    Ok(metadata(&path)?.filter(|m| m.is_file()).map(|_| path))
}

pub fn detect_dqx_at(root_dir: &Path) -> Result<Option<DetectedInstallation>> {
    let boot = root_dir.join("Boot");
    let game = root_dir.join("Game");
    if !real_dir(root_dir)? || !real_dir(&boot)? || !real_dir(&game)? {
        return Ok(None);
    }
    let Some(boot_exe) = regular_file(boot.join("DQXBoot.exe"))? else {
        return Ok(None);
    };
    let Some(game_exe) = regular_file(game.join("DQXGame.exe"))? else {
        return Ok(None);
    };
    Ok(Some(DetectedInstallation {
        root_dir: root_dir.into(),
        boot_exe,
        launcher_exe: regular_file(boot.join("DQXLauncher.exe"))?,
        game_exe,
        config_exe: regular_file(game.join("DQXConfig.exe"))?,
        updater_exe: regular_file(boot.join("DQXUpdater.exe"))?,
        title_exe: regular_file(boot.join("DQXTitle.exe"))?,
    }))
}

pub fn detect_dqx_in_prefix(prefix_dir: &Path) -> Result<Option<DetectedInstallation>> {
    if !real_dir(prefix_dir)? {
        return Ok(None);
    }
    // UMU may use pfx -> . alongside the actual drive_c. Inspect each component
    // before descending, including the publisher and Program Files directories.
    'layout: for drive in ["drive_c", "pfx/drive_c"] {
        let mut root = prefix_dir.to_owned();
        for component in Path::new(drive).iter().chain(Path::new(DEFAULT_ROOT)) {
            root.push(component);
            if !real_dir(&root)? {
                continue 'layout;
            }
        }
        if let Some(installation) = detect_dqx_at(&root)? {
            return Ok(Some(installation));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn install(root: &Path) {
        for exe in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let file = root.join(exe);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, []).unwrap();
        }
    }

    #[test]
    fn detects_both_layouts_and_optional_executables() {
        for layout in ["drive_c", "pfx/drive_c"] {
            let tmp = tempfile::tempdir().unwrap();
            let prefix = tmp.path();
            fs::create_dir(prefix.join("drive_c")).unwrap();
            if layout == "drive_c" {
                symlink(".", prefix.join("pfx")).unwrap();
            }
            assert_eq!(detect_dqx_in_prefix(prefix).unwrap(), None);
            let root = prefix.join(layout).join(DEFAULT_ROOT);
            install(&root);
            let minimal = detect_dqx_at(&root).unwrap().unwrap();
            assert_eq!(minimal.launcher_exe, None);
            for file in [
                "Boot/DQXLauncher.exe",
                "Boot/DQXUpdater.exe",
                "Boot/DQXTitle.exe",
                "Game/DQXConfig.exe",
            ] {
                fs::write(root.join(file), []).unwrap();
            }
            let found = detect_dqx_in_prefix(prefix).unwrap().unwrap();
            assert_eq!(found.root_dir, root);
            assert_eq!(found.launcher_exe, Some(root.join("Boot/DQXLauncher.exe")));
            assert_eq!(found.config_exe, Some(root.join("Game/DQXConfig.exe")));
            assert_eq!(found.updater_exe, Some(root.join("Boot/DQXUpdater.exe")));
            assert_eq!(found.title_exe, Some(root.join("Boot/DQXTitle.exe")));
        }
    }

    #[test]
    fn ignores_symlinks_and_incomplete_installs() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let root = prefix.join("pfx/drive_c").join(DEFAULT_ROOT);
        install(&root);
        symlink("DQXBoot.exe", root.join("Boot/DQXLauncher.exe")).unwrap();
        assert_eq!(detect_dqx_at(&root).unwrap().unwrap().launcher_exe, None);
        for path in [
            prefix.join("pfx"),
            prefix.join("pfx/drive_c"),
            prefix.join("pfx/drive_c/Program Files (x86)"),
            root.clone(),
            root.join("Boot"),
            root.join("Game"),
            root.join("Boot/DQXBoot.exe"),
            root.join("Game/DQXGame.exe"),
        ] {
            let real = prefix.join("moved");
            fs::rename(&path, &real).unwrap();
            assert_eq!(detect_dqx_in_prefix(prefix).unwrap(), None);
            symlink(&real, &path).unwrap();
            assert_eq!(detect_dqx_in_prefix(prefix).unwrap(), None);
            if path == root {
                assert_eq!(detect_dqx_at(&root.join("")).unwrap(), None);
            }
            if path.starts_with(&root) {
                assert_eq!(detect_dqx_at(&root).unwrap(), None);
            }
            fs::remove_file(&path).unwrap();
            fs::rename(&real, &path).unwrap();
        }
    }
}
