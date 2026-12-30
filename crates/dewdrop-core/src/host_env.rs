use crate::{CoreError, Result};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    env,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub const APPIMAGE_POLLUTED_ENVS: &[&str] = &[
    "LD_LIBRARY_PATH",
    "LD_PRELOAD",
    "APPDIR",
    "APPIMAGE",
    "OWD",
    "GTK_PATH",
    "GIO_MODULE_DIR",
    "GDK_PIXBUF_MODULE_FILE",
    "GSETTINGS_SCHEMA_DIR",
    "QT_PLUGIN_PATH",
    "QML2_IMPORT_PATH",
    "PERLLIB",
    "PYTHONHOME",
    "PYTHONPATH",
];
const ORIGINAL: &str = "APPIMAGE_ORIG_LD_LIBRARY_PATH";

type Environment = BTreeMap<String, String>;

/// Scrub inherited variables before adding launcher-specific overrides.
/// Removing by key preserves unrelated non-UTF-8 values in the host environment.
pub fn apply_scrubbed_env(command: &mut Command) {
    apply_appimage_env(command, |key| env::var_os(key));
}

fn apply_appimage_env(command: &mut Command, lookup: impl Fn(&str) -> Option<std::ffi::OsString>) {
    if lookup("APPIMAGE").is_none() && lookup("APPDIR").is_none() {
        return;
    }
    for &name in APPIMAGE_POLLUTED_ENVS {
        command.env_remove(name);
    }
    command.env_remove(ORIGINAL);
    if let Some(path) = lookup(ORIGINAL).filter(|v| !v.is_empty()) {
        command.env("LD_LIBRARY_PATH", path);
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum SandboxKind {
    None,
    Flatpak { app_id: Option<String> },
    AppImage { path: PathBuf },
}

impl SandboxKind {
    pub fn detect() -> Self {
        let vars = ["FLATPAK_ID", "APPIMAGE"]
            .into_iter()
            .filter_map(|name| env::var(name).ok().map(|v| (name.to_owned(), v)))
            .collect();
        Self::detect_from(&vars, Path::new("/.flatpak-info").is_file())
    }

    pub fn detect_from(vars: &Environment, flatpak_info: bool) -> Self {
        let app_id = vars.get("FLATPAK_ID").filter(|v| !v.is_empty()).cloned();
        if flatpak_info || app_id.is_some() {
            Self::Flatpak { app_id }
        } else if let Some(path) = vars.get("APPIMAGE").filter(|v| !v.is_empty()) {
            Self::AppImage { path: path.into() }
        } else {
            Self::None
        }
    }
}

pub fn find_in_path(binary: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    if binary.contains('/') || binary.is_empty() {
        return None;
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .chain(extra_dirs.iter().cloned())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(binary))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Resolve before changing the child working directory or applying environment overrides.
pub fn resolve_program(program: &Path) -> Result<PathBuf> {
    if program.is_absolute() {
        return Ok(program.to_owned());
    }
    // find_in_path rejects names containing a slash and ignores relative PATH entries.
    program
        .to_str()
        .and_then(|name| find_in_path(name, &[]))
        .ok_or_else(|| CoreError::Spawn {
            program: program.to_owned(),
            source: std::io::ErrorKind::NotFound.into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_appimage_launches_scrub_loader_variables() {
        for marker in [None, Some("APPIMAGE"), Some("APPDIR")] {
            let mut command = Command::new("wine");
            command
                .env("LD_PRELOAD", "overlay.so")
                .env("LD_LIBRARY_PATH", "/custom");
            apply_appimage_env(&mut command, |key| match key {
                ORIGINAL => Some("/host".into()),
                _ if Some(key) == marker => Some("".into()),
                _ => None,
            });
            let vars: BTreeMap<_, _> = command.get_envs().collect();
            let get = |key: &str| vars[std::ffi::OsStr::new(key)].and_then(|s| s.to_str());
            if marker.is_some() {
                assert_eq!(get("LD_PRELOAD"), None);
                assert_eq!(get("LD_LIBRARY_PATH"), Some("/host"));
                assert_eq!(get(ORIGINAL), None);
            } else {
                assert_eq!(get("LD_PRELOAD"), Some("overlay.so"));
                assert_eq!(get("LD_LIBRARY_PATH"), Some("/custom"));
            }
        }
    }

    #[test]
    fn sandbox_detection_and_priority() {
        let mut env = Environment::new();
        assert_eq!(SandboxKind::detect_from(&env, false), SandboxKind::None);
        env.insert("APPIMAGE".into(), "/app".into());
        assert_eq!(
            SandboxKind::detect_from(&env, false),
            SandboxKind::AppImage {
                path: "/app".into()
            }
        );
        assert_eq!(
            SandboxKind::detect_from(&env, true),
            SandboxKind::Flatpak { app_id: None }
        );
        env.insert("FLATPAK_ID".into(), "id".into());
        assert_eq!(
            SandboxKind::detect_from(&env, false),
            SandboxKind::Flatpak {
                app_id: Some("id".into())
            }
        );
    }

    #[test]
    fn program_resolution_ignores_relative_search_paths() {
        const CHILD: &str = "DEWDROP_TEST_RESOLVE_PROGRAM";
        const NAME: &str = "dewdrop-test-bin";
        if env::var_os(CHILD).is_some() {
            let cwd = env::current_dir().unwrap();
            let absolute = cwd.join(NAME);
            assert_eq!(resolve_program(&absolute).unwrap(), absolute);
            let assert_missing = |path: &Path| {
                assert!(matches!(
                    resolve_program(path),
                    Err(CoreError::Spawn { program, source })
                        if program == path && source.kind() == std::io::ErrorKind::NotFound
                ));
            };
            assert_missing(Path::new("./dewdrop-test-bin"));
            let path = env::var_os("PATH").unwrap();
            if path.is_empty() || path == "." {
                assert_missing(Path::new(NAME));
            } else {
                assert_eq!(
                    resolve_program(Path::new(NAME)).unwrap(),
                    cwd.join("bin").join(NAME)
                );
            }
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir(&bin).unwrap();
        for path in [tmp.path().join(NAME), bin.join(NAME)] {
            fs::write(&path, []).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        for path in [
            "".into(),
            ".".into(),
            env::join_paths([Path::new("."), &bin]).unwrap(),
        ] {
            let child = Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "host_env::tests::program_resolution_ignores_relative_search_paths",
                ])
                .current_dir(tmp.path())
                .env(CHILD, "1")
                .env("PATH", path)
                .output()
                .unwrap();
            assert!(child.status.success(), "{child:?}");
        }
    }

    #[test]
    fn executable_search_checks_type_and_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = [tmp.path().to_owned()];
        let name = "dewdrop-test-bin";
        let path = tmp.path().join(name);
        fs::create_dir(&path).unwrap();
        assert_eq!(find_in_path(name, &dirs), None);
        fs::remove_dir(&path).unwrap();
        fs::write(&path, b"").unwrap();
        assert_eq!(find_in_path(name, &dirs), None);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(find_in_path(name, &dirs), Some(path));
    }
}
