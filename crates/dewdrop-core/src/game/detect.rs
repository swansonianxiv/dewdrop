use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{Result, clarity::open_regular, paths::AppPaths, prefix::detect_easy_play_data};

pub const DQX_WIN_GAME_DIR: &str = r"C:\Program Files (x86)\SquareEnix\DRAGON QUEST X\Game";
const COMMON_RELATIVE_ROOTS: &[&str] = &[
    "Program Files (x86)/SquareEnix/DRAGON QUEST X",
    "Program Files/SquareEnix/DRAGON QUEST X",
    "SquareEnix/DRAGON QUEST X",
    "Games/DRAGON QUEST X",
    "DRAGON QUEST X",
];
const SKIP_WALK_DIRS: &[&str] = &[
    "windows",
    "users",
    "dewdrop-tools",
    "dqxpenguin-tools",
    "dqxclarity",
];
const MAX_DRIVE_WALK_DEPTH: usize = 4;
const MAX_ANCESTOR_STEPS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedInstallation {
    pub root_dir: PathBuf,
    pub boot_exe: PathBuf,
    pub launcher_exe: Option<PathBuf>,
    pub game_exe: PathBuf,
    pub game_version: Option<String>,
    pub config_exe: Option<PathBuf>,
    pub updater_exe: Option<PathBuf>,
    pub title_exe: Option<PathBuf>,
}

impl DetectedInstallation {
    /// Return the Windows directory containing `DQXGame.exe` for `WINEPATH`.
    pub fn windows_root_dir(&self, prefix_dir: &Path) -> String {
        windows_path_for(
            prefix_dir,
            &self.root_dir,
            r"C:\Program Files (x86)\SquareEnix\DRAGON QUEST X",
        )
    }

    pub fn windows_game_dir(&self, prefix_dir: &Path) -> String {
        match self.game_exe.parent() {
            Some(game_parent) => windows_path_for(prefix_dir, game_parent, DQX_WIN_GAME_DIR),
            None => DQX_WIN_GAME_DIR.into(),
        }
    }
}

fn windows_path_for(prefix_dir: &Path, target: &Path, fallback: &str) -> String {
    let norm_prefix = normalize_path(prefix_dir);
    for layout in ["drive_c", "pfx/drive_c"] {
        let drive = norm_prefix.join(layout);
        if let Ok(rel) = target.strip_prefix(&drive) {
            let parts: Vec<_> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();
            if parts.iter().any(|p| p.chars().any(char::is_control)) {
                return fallback.into();
            }
            if !parts.is_empty() {
                return format!(r"C:\{}", parts.join(r"\"));
            }
        }
    }
    fallback.into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscoveredInstall {
    pub prefix_dir: PathBuf,
    pub installation: DetectedInstallation,
    pub easy_play_detected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PrefixSelection {
    /// Resolved prefix root (directly picked, enclosing a picked subfolder, or uniquely nested).
    Prefix {
        prefix_dir: PathBuf,
        auto_adjusted: bool,
    },
    /// Multiple DQX prefixes exist directly beneath the picked container folder.
    MultiplePrefixes(Vec<DiscoveredInstall>),
    /// Standalone DQX game files found with no enclosing Wine prefix (`drive_c`).
    StandaloneGame(DetectedInstallation),
    /// No DQX found; normalized path to use as a fresh prefix directory.
    Unresolved(PathBuf),
}

pub(super) fn normalize_path(path: &Path) -> PathBuf {
    path.components().collect()
}

pub(super) fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    // Linux follows a final symlink even for lstat when given a trailing slash.
    let path = normalize_path(path);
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
    let path = normalize_path(&path);
    Ok(metadata(&path)?.filter(|m| m.is_file()).map(|_| path))
}

fn find_child_dir(parent: &Path, expected: &str) -> Result<Option<PathBuf>> {
    let exact = parent.join(expected);
    if let Some(meta) = metadata(&exact)? {
        return Ok(meta.is_dir().then_some(exact));
    }
    let Ok(entries) = fs::read_dir(parent) else {
        return Ok(None);
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(expected))
        {
            let path = entry.path();
            if real_dir(&path)? {
                return Ok(Some(path));
            }
            return Ok(None);
        }
    }
    Ok(None)
}

fn find_child_file(parent: &Path, expected: &str) -> Result<Option<PathBuf>> {
    let exact = parent.join(expected);
    if let Some(meta) = metadata(&exact)? {
        return Ok(meta.is_file().then_some(exact));
    }
    let Ok(entries) = fs::read_dir(parent) else {
        return Ok(None);
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(expected))
        {
            return regular_file(entry.path());
        }
    }
    Ok(None)
}

fn read_game_version(game: &Path) -> Option<String> {
    if !real_dir(game).ok()? {
        return None;
    }
    let path = find_child_file(game, "Game.ver").ok()??;
    let file = open_regular(&path).ok()?;
    if file.metadata().ok()?.len() > 64 {
        return None;
    }
    let mut value = String::new();
    file.take(64).read_to_string(&mut value).ok()?;
    let version = value.trim_ascii();
    ((1..=32).contains(&version.len()) && version.bytes().all(|b| (b' '..=b'~').contains(&b)))
        .then(|| version.to_owned())
}

pub fn detect_dqx_at(root_dir: &Path) -> Result<Option<DetectedInstallation>> {
    let root_dir = normalize_path(root_dir);
    if !real_dir(&root_dir)? {
        return Ok(None);
    }
    let Some(boot) = find_child_dir(&root_dir, "Boot")? else {
        return Ok(None);
    };
    let Some(game) = find_child_dir(&root_dir, "Game")? else {
        return Ok(None);
    };
    let Some(boot_exe) = find_child_file(&boot, "DQXBoot.exe")? else {
        return Ok(None);
    };
    let Some(game_exe) = find_child_file(&game, "DQXGame.exe")? else {
        return Ok(None);
    };
    Ok(Some(DetectedInstallation {
        root_dir,
        boot_exe,
        launcher_exe: find_child_file(&boot, "DQXLauncher.exe")?,
        game_exe,
        game_version: read_game_version(&game),
        config_exe: find_child_file(&game, "DQXConfig.exe")?,
        updater_exe: find_child_file(&boot, "DQXUpdater.exe")?,
        title_exe: find_child_file(&boot, "DQXTitle.exe")?,
    }))
}

fn detect_in_drive_shallow(dir: &Path, depth: usize) -> Result<Option<DetectedInstallation>> {
    if depth > MAX_DRIVE_WALK_DEPTH {
        return Ok(None);
    }
    if depth > 0
        && let Some(found) = detect_dqx_at(dir)?
    {
        return Ok(Some(found));
    }
    if depth == MAX_DRIVE_WALK_DEPTH {
        return Ok(None);
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(None);
    };
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if SKIP_WALK_DIRS
            .iter()
            .any(|s| name_str.eq_ignore_ascii_case(s))
        {
            continue;
        }
        let path = entry.path();
        if real_dir(&path)? {
            subdirs.push(path);
        }
    }
    subdirs.sort();
    for sub in subdirs {
        if let Some(found) = detect_in_drive_shallow(&sub, depth + 1)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

pub fn detect_dqx_in_prefix(prefix_dir: &Path) -> Result<Option<DetectedInstallation>> {
    detect_in_prefix(prefix_dir, true)
}

fn detect_dqx_in_common_paths(prefix_dir: &Path) -> Result<Option<DetectedInstallation>> {
    detect_in_prefix(prefix_dir, false)
}

fn detect_in_prefix(prefix_dir: &Path, walk: bool) -> Result<Option<DetectedInstallation>> {
    let prefix_dir = normalize_path(prefix_dir);
    if !real_dir(&prefix_dir)? {
        return Ok(None);
    }
    // UMU may use pfx -> . alongside the actual drive_c. Inspect each component
    // before descending, never following symlinks.
    for drive_layout in ["drive_c", "pfx/drive_c"] {
        let mut drive = prefix_dir.clone();
        let mut valid_drive = true;
        for component in Path::new(drive_layout).iter() {
            drive.push(component);
            if !real_dir(&drive)? {
                valid_drive = false;
                break;
            }
        }
        if !valid_drive {
            continue;
        }
        'common: for rel in COMMON_RELATIVE_ROOTS {
            let mut root = drive.clone();
            for component in Path::new(rel).iter() {
                root.push(component);
                if !real_dir(&root)? {
                    continue 'common;
                }
            }
            if let Some(installation) = detect_dqx_at(&root)? {
                return Ok(Some(installation));
            }
        }
        if walk && let Some(installation) = detect_in_drive_shallow(&drive, 0)? {
            return Ok(Some(installation));
        }
    }
    Ok(None)
}

fn has_real_drive_c(prefix: &Path) -> bool {
    real_dir(&prefix.join("drive_c")).unwrap_or(false)
        || (real_dir(&prefix.join("pfx")).unwrap_or(false)
            && real_dir(&prefix.join("pfx/drive_c")).unwrap_or(false))
}

type Detector = fn(&Path) -> Result<Option<DetectedInstallation>>;

fn record_if_installed(
    detect: Detector,
    prefix: PathBuf,
    seen: &mut BTreeSet<PathBuf>,
    found: &mut Vec<DiscoveredInstall>,
) {
    let prefix = normalize_path(&prefix);
    if !real_dir(&prefix).unwrap_or(false) {
        return;
    }
    let Ok(canonical) = fs::canonicalize(&prefix) else {
        return;
    };
    if !seen.insert(canonical) {
        return;
    }
    if let Ok(Some(installation)) = detect(&prefix) {
        let easy_play_detected = detect_easy_play_data(&prefix).is_ok_and(|info| info.is_some());
        found.push(DiscoveredInstall {
            prefix_dir: prefix,
            installation,
            easy_play_detected,
        });
    }
}

pub fn discover_installations_in_roots(
    prefix_dirs: &[PathBuf],
    container_dirs: &[PathBuf],
) -> Vec<DiscoveredInstall> {
    discover_in_roots(prefix_dirs, container_dirs, detect_dqx_in_common_paths)
}

fn discover_in_roots(
    prefix_dirs: &[PathBuf],
    container_dirs: &[PathBuf],
    detect_child: Detector,
) -> Vec<DiscoveredInstall> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for prefix in prefix_dirs {
        record_if_installed(detect_dqx_in_prefix, prefix.clone(), &mut seen, &mut found);
    }
    for container in container_dirs {
        let container = normalize_path(container);
        if !real_dir(&container).unwrap_or(false) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&container) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            record_if_installed(detect_child, child, &mut seen, &mut found);
        }
    }
    found.sort_by(|a, b| a.prefix_dir.cmp(&b.prefix_dir));
    found
}

/// Scan standard Linux Wine/UMU/Steam/Heroic/Bottles prefix locations (read-only).
pub fn discover_existing_installations(paths: &AppPaths) -> Vec<DiscoveredInstall> {
    let mut prefix_dirs = Vec::new();
    let mut container_dirs = vec![paths.prefixes_dir()];
    if let Some(data_root) = paths.data_dir.parent() {
        for rel in [
            "dewdrop/prefixes",
            "dqxpenguin/prefixes",
            "dqxpenguin-poc/prefixes",
            "umu",
            "umu/prefixes",
            "bottles/bottles",
            "Steam/steamapps/compatdata",
        ] {
            container_dirs.push(data_root.join(rel));
        }
    }
    if let Some(home) = dirs::home_dir() {
        prefix_dirs.push(home.join(".wine"));
        for rel in [
            "Games",
            "Games/Heroic/Prefixes",
            ".steam/steam/steamapps/compatdata",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/compatdata",
            ".var/app/com.usebottles.bottles/data/bottles/bottles",
        ] {
            container_dirs.push(home.join(rel));
        }
    }
    discover_installations_in_roots(&prefix_dirs, &container_dirs)
}

/// Resolve a user-picked folder (prefix root, `drive_c/`, `pfx/`, `DRAGON QUEST X/`,
/// `Boot/`, `Game/`, or a parent container folder) to the enclosing prefix when possible.
pub fn resolve_prefix_selection(selected: &Path) -> Result<PrefixSelection> {
    let norm = normalize_path(selected);
    if detect_dqx_in_prefix(&norm)?.is_some() {
        return Ok(PrefixSelection::Prefix {
            prefix_dir: norm,
            auto_adjusted: false,
        });
    }
    for ancestor in norm.ancestors().skip(1).take(MAX_ANCESTOR_STEPS) {
        if ancestor.parent().is_none() {
            break;
        }
        if detect_dqx_in_prefix(ancestor)?.is_some() {
            return Ok(PrefixSelection::Prefix {
                prefix_dir: ancestor.to_path_buf(),
                auto_adjusted: true,
            });
        }
    }
    if norm
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("drive_c") || n.eq_ignore_ascii_case("pfx"))
        && let Some(parent) = norm.parent()
        && parent.parent().is_some()
        && real_dir(parent)?
        && has_real_drive_c(parent)
    {
        return Ok(PrefixSelection::Prefix {
            prefix_dir: parent.to_path_buf(),
            auto_adjusted: true,
        });
    }
    if real_dir(&norm)? {
        let mut containers = vec![norm.clone()];
        if let Ok(entries) = fs::read_dir(&norm) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if ["prefixes", "compatdata", "bottles"]
                    .iter()
                    .any(|sub| name_str.eq_ignore_ascii_case(sub))
                    && real_dir(&entry.path()).unwrap_or(false)
                {
                    containers.push(entry.path());
                }
            }
        }
        let matches = discover_in_roots(&[], &containers, detect_dqx_in_prefix);
        match matches.len() {
            1 => {
                return Ok(PrefixSelection::Prefix {
                    prefix_dir: matches[0].prefix_dir.clone(),
                    auto_adjusted: true,
                });
            }
            n if n > 1 => return Ok(PrefixSelection::MultiplePrefixes(matches)),
            _ => {}
        }
    }
    if let Some(install) = detect_dqx_at(&norm)? {
        return Ok(PrefixSelection::StandaloneGame(install));
    }
    if norm
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("boot") || n.eq_ignore_ascii_case("game"))
        && let Some(parent) = norm.parent()
        && let Some(install) = detect_dqx_at(parent)?
    {
        return Ok(PrefixSelection::StandaloneGame(install));
    }
    Ok(PrefixSelection::Unresolved(norm))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    const DEFAULT_ROOT: &str = "Program Files (x86)/SquareEnix/DRAGON QUEST X";

    fn install(root: &Path) {
        for exe in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let file = root.join(exe);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, []).unwrap();
        }
    }

    #[test]
    fn game_version_is_optional_bounded_and_printable() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        install(root);
        let version = || detect_dqx_at(root).unwrap().unwrap().game_version;
        assert_eq!(version(), None);
        let path = root.join("Game/gAmE.VER");
        fs::write(&path, " 8.1.0a \r\n").unwrap();
        assert_eq!(version().as_deref(), Some("8.1.0a"));
        for invalid in [
            " ",
            "8\n1",
            "8\0",
            "8\x7f",
            "版",
            &"1".repeat(33),
            &format!("8{}", " ".repeat(64)),
        ] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(version(), None);
        }
        fs::remove_file(&path).unwrap();
        let target = root.join("version");
        fs::write(&target, "8.1").unwrap();
        symlink(&target, &path).unwrap();
        assert_eq!(version(), None);
        fs::remove_file(&path).unwrap();
        fs::hard_link(&target, &path).unwrap();
        assert_eq!(version(), None);
    }

    #[test]
    fn version_allows_home_aliases_but_rejects_game_directory_links() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home_link");
        symlink(tmp.path(), &home).unwrap();
        let game = home.join("prefix/drive_c/Games/DRAGON QUEST X/Game");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("Game.ver"), "8.1.0").unwrap();
        assert_eq!(read_game_version(&game).as_deref(), Some("8.1.0"));
        let link = home.join("alias");
        symlink(game, &link).unwrap();
        assert_eq!(read_game_version(&link), None);
    }

    #[test]
    fn windows_paths_fall_back_for_control_characters() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        install(&prefix.join("drive_c/Games/DQX\nTest"));
        let game = detect_dqx_in_prefix(prefix).unwrap().unwrap();
        assert_eq!(
            game.windows_root_dir(prefix),
            r"C:\Program Files (x86)\SquareEnix\DRAGON QUEST X"
        );
        assert_eq!(game.windows_game_dir(prefix), DQX_WIN_GAME_DIR);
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
            assert_eq!(found.windows_game_dir(prefix), DQX_WIN_GAME_DIR);
            assert_eq!(
                found.windows_root_dir(prefix),
                r"C:\Program Files (x86)\SquareEnix\DRAGON QUEST X"
            );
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

    #[test]
    fn resolves_subfolders_containers_and_empty_drive_c() {
        let tmp = tempfile::tempdir().unwrap();
        let container = tmp.path().join("prefixes");
        let prefix = container.join("umu-default");
        let root = prefix.join("drive_c").join(DEFAULT_ROOT);
        install(&root);
        symlink(".", prefix.join("pfx")).unwrap();
        for picked in [
            prefix.join("drive_c"),
            prefix.join("drive_c/"),
            prefix.join("pfx"),
            root.clone(),
            root.join("Boot"),
            root.join("Game"),
            container.clone(),
        ] {
            assert_eq!(
                resolve_prefix_selection(&picked).unwrap(),
                PrefixSelection::Prefix {
                    prefix_dir: prefix.clone(),
                    auto_adjusted: true,
                },
                "failed for {}",
                picked.display()
            );
        }
        assert_eq!(
            resolve_prefix_selection(&prefix).unwrap(),
            PrefixSelection::Prefix {
                prefix_dir: prefix.clone(),
                auto_adjusted: false,
            }
        );
        let empty = container.join("empty");
        fs::create_dir_all(empty.join("drive_c")).unwrap();
        assert_eq!(
            resolve_prefix_selection(&empty.join("drive_c/")).unwrap(),
            PrefixSelection::Prefix {
                prefix_dir: empty,
                auto_adjusted: true,
            }
        );
        let second = container.join("second");
        install(&second.join("drive_c/Games/DRAGON QUEST X"));
        assert!(matches!(
            resolve_prefix_selection(&container).unwrap(),
            PrefixSelection::MultiplePrefixes(items) if items.len() == 2
        ));
    }

    #[test]
    fn finds_custom_in_prefix_case_insensitive_and_standalone_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path().join("custom");
        let custom = prefix.join("drive_c/MyGames/dqx");
        for exe in ["boot/dqxboot.exe", "game/dqxgame.exe"] {
            let p = custom.join(exe);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, []).unwrap();
        }
        let found = detect_dqx_in_prefix(&prefix).unwrap().unwrap();
        assert_eq!(found.root_dir, custom);
        assert_eq!(found.windows_game_dir(&prefix), r"C:\MyGames\dqx\game");

        let standalone = tmp.path().join("standalone/DRAGON QUEST X");
        install(&standalone);
        assert!(matches!(
            resolve_prefix_selection(&standalone).unwrap(),
            PrefixSelection::StandaloneGame(info) if info.root_dir == standalone
        ));
        assert!(matches!(
            resolve_prefix_selection(&standalone.join("Game")).unwrap(),
            PrefixSelection::StandaloneGame(info) if info.root_dir == standalone
        ));
    }

    #[test]
    fn automatic_container_discovery_only_checks_common_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let container = tmp.path().join("compatdata");
        let custom = container.join("1");
        install(&custom.join("drive_c/one/two/three/custom"));
        let common = container.join("2");
        install(&common.join("pfx/drive_c/Games/DRAGON QUEST X"));
        let found = discover_installations_in_roots(&[], std::slice::from_ref(&container));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].prefix_dir, common);
        assert_eq!(discover_installations_in_roots(&[custom], &[]).len(), 1);
        assert!(matches!(resolve_prefix_selection(&container).unwrap(),
            PrefixSelection::MultiplePrefixes(items) if items.len() == 2));
    }

    #[test]
    fn discovers_across_roots_dedupes_and_skips_symlinks_and_private_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let direct = tmp.path().join("wine");
        let container = tmp.path().join("games");
        let nested = container.join("slot");
        install(&direct.join("drive_c").join(DEFAULT_ROOT));
        install(&nested.join("drive_c/Games/DRAGON QUEST X"));
        symlink(&nested, container.join("alias")).unwrap();
        // Should never discover game binaries parked inside users/ or dqxclarity/.
        let skipped = container.join("ignored");
        install(&skipped.join("drive_c/users/alice/DRAGON QUEST X"));
        install(&skipped.join("drive_c/dqxclarity/DRAGON QUEST X"));
        let found =
            discover_installations_in_roots(&[direct.clone(), direct.clone()], &[container]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].prefix_dir, container_or(&nested, &direct).0);
        assert_eq!(found[1].prefix_dir, container_or(&nested, &direct).1);
    }

    fn container_or(a: &Path, b: &Path) -> (PathBuf, PathBuf) {
        if a <= b {
            (a.to_path_buf(), b.to_path_buf())
        } else {
            (b.to_path_buf(), a.to_path_buf())
        }
    }
}
