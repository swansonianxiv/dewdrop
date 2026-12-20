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

pub fn scrub_external_env(mut base_env: Environment) -> Environment {
    for &name in APPIMAGE_POLLUTED_ENVS {
        base_env.remove(name);
    }
    if let Some(path) = base_env.remove(ORIGINAL).filter(|v| !v.is_empty()) {
        base_env.insert("LD_LIBRARY_PATH".into(), path);
    }
    base_env
}

/// Scrub inherited variables before adding launcher-specific overrides.
/// Removing by key preserves unrelated non-UTF-8 values in the host environment.
pub fn apply_scrubbed_env(command: &mut Command) {
    for &name in APPIMAGE_POLLUTED_ENVS {
        command.env_remove(name);
    }
    command.env_remove(ORIGINAL);
    if let Some(path) = env::var_os(ORIGINAL).filter(|v| !v.is_empty()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scrub_and_restore_only_nonempty_library_path() {
        let mut env: Environment = APPIMAGE_POLLUTED_ENVS
            .iter()
            .map(|&k| (k.into(), "bad".into()))
            .collect();
        env.insert("PATH".into(), "/bin".into());
        env.insert(ORIGINAL.into(), "".into());
        assert_eq!(
            scrub_external_env(env.clone()),
            Environment::from([("PATH".into(), "/bin".into())])
        );
        env.insert(ORIGINAL.into(), "/host".into());
        assert_eq!(
            scrub_external_env(env),
            Environment::from([
                ("PATH".into(), "/bin".into()),
                ("LD_LIBRARY_PATH".into(), "/host".into())
            ])
        );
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
    fn executable_search_checks_type_and_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = [tmp.path().to_owned()];
        let name = "dqxpenguin-test-bin";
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
