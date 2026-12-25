//! Build launch commands separately from executing them on the host.
pub mod catalog;
pub mod installer;
pub mod umu;
pub mod wine;

use serde::Serialize;
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    process::Command,
};

pub use crate::config::BackendKind;
use crate::{CoreError, Result, host_env};
pub use catalog::{RuntimeCatalog, RuntimeChannelStatus, RuntimeProvider, RuntimeRelease};
pub use installer::{InstalledRuntime, RuntimeInstaller, RuntimeState};
pub use umu::{DiscoveredProton, ProtonSource, UmuProtonBackend};
pub use wine::{SystemWineBackend, WineWow64Mode};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpawnSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: BTreeMap<String, String>,
    pub scrub_appimage_env: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProcessOutput {
    pub status_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub trait ProcessRunner {
    fn run(&self, spec: &SpawnSpec) -> Result<ProcessOutput>;
}

pub struct OsProcessRunner;

impl ProcessRunner for OsProcessRunner {
    fn run(&self, spec: &SpawnSpec) -> Result<ProcessOutput> {
        let mut command = Command::new(&spec.program);
        if spec.scrub_appimage_env {
            host_env::apply_scrubbed_env(&mut command);
        }
        if let Some(cwd) = &spec.cwd {
            command.current_dir(cwd);
        }
        let out = command
            .args(&spec.args)
            .envs(&spec.env)
            .output()
            .map_err(|source| CoreError::Spawn {
                program: spec.program.clone(),
                source,
            })?;
        Ok(ProcessOutput {
            status_code: out.status.code(),
            stdout: out.stdout,
            stderr: out.stderr,
        })
    }
}

#[derive(Default)]
pub struct FakeProcessRunner {
    pub calls: RefCell<Vec<SpawnSpec>>,
    pub outputs: RefCell<VecDeque<Result<ProcessOutput>>>,
}

impl ProcessRunner for FakeProcessRunner {
    fn run(&self, spec: &SpawnSpec) -> Result<ProcessOutput> {
        self.calls.borrow_mut().push(spec.clone());
        self.outputs
            .borrow_mut()
            .pop_front()
            .expect("unscripted process call")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProtonVerb {
    #[default]
    WaitForExitAndRun,
    Run,
    RunInPrefix,
}

impl ProtonVerb {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WaitForExitAndRun => "waitforexitandrun",
            Self::Run => "run",
            Self::RunInPrefix => "runinprefix",
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct LaunchRequest {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub prefix_dir: PathBuf,
    pub wine_path: Option<String>,
    pub dll_overrides: Vec<(String, String)>,
    pub dxvk_device_filter: Option<String>,
    pub dri_prime: Option<String>,
    pub use_gamescope: bool,
    pub gamescope_resolution: Option<(u32, u32)>,
    pub enable_proton_log: bool,
    pub proton_log_dir: Option<PathBuf>,
    pub disable_xalia: bool,
    pub use_wined3d: bool,
    pub locale: Option<String>,
    pub proton_verb: ProtonVerb,
    pub extra_env: BTreeMap<String, String>,
}

/// Last entry wins for a given DLL. Reject malformed lists as a whole.
pub fn format_dll_overrides(entries: &[(String, String)]) -> Option<String> {
    let mut overrides = BTreeMap::new();
    for (name, order) in entries {
        let name = name.trim().to_ascii_lowercase();
        let name = name.strip_suffix(".dll").unwrap_or(&name);
        let order = order.trim().to_ascii_lowercase();
        if !name.bytes().any(|b| b.is_ascii_alphanumeric())
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            || !matches!(
                order.as_str(),
                "n" | "b"
                    | "n,b"
                    | "b,n"
                    | "native"
                    | "builtin"
                    | "native,builtin"
                    | "builtin,native"
                    | ""
            )
        {
            return None;
        }
        overrides.insert(name.to_owned(), order);
    }
    (!overrides.is_empty()).then(|| {
        overrides
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(";")
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct BackendCapabilities {
    pub kind: BackendKind,
    pub executable: Option<PathBuf>,
    pub version: Option<String>,
    pub wow64_mode: WineWow64Mode,
    pub proton_builds: Vec<DiscoveredProton>,
    pub steamrt4_cached: bool,
    pub wine_gecko: bool,
    pub warnings: Vec<String>,
}

impl BackendCapabilities {
    fn probe(kind: BackendKind, executable: Option<PathBuf>, runner: &dyn ProcessRunner) -> Self {
        let mut warnings = vec![];
        let version = executable.as_ref().and_then(|program| {
            let out = runner
                .run(&SpawnSpec {
                    program: program.clone(),
                    args: vec!["--version".into()],
                    scrub_appimage_env: true,
                    ..Default::default()
                })
                .ok()?;
            if out.status_code != Some(0) {
                return None;
            }
            [&out.stdout, &out.stderr].into_iter().find_map(|bytes| {
                String::from_utf8_lossy(bytes)
                    .lines()
                    .find(|s| !s.trim().is_empty())
                    .map(|s| s.trim().to_owned())
            })
        });
        if executable.is_none() {
            warnings.push("Executable not found".into());
        } else if version.is_none() {
            warnings.push("Version probe failed".into());
        }
        Self {
            kind,
            executable,
            version,
            wow64_mode: WineWow64Mode::Unknown,
            proton_builds: vec![],
            steamrt4_cached: false,
            wine_gecko: false,
            warnings,
        }
    }
}

pub trait CompatibilityBackend {
    fn kind(&self) -> BackendKind;
    fn build_launch_spec(&self, req: &LaunchRequest) -> Result<SpawnSpec>;
    fn capabilities(&self) -> BackendCapabilities;
}

fn path_arg(path: &Path) -> Result<String> {
    path.to_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| CoreError::InvalidPath(path.into()))
}

pub const DQX_JAPANESE_LOCALE: &str = "ja_JP.UTF-8";

fn launch_spec(program: &Path, req: &LaunchRequest) -> Result<SpawnSpec> {
    if !req.prefix_dir.is_absolute() {
        return Err(CoreError::InvalidLaunch("expected an absolute prefix path"));
    }
    let mut env = req.extra_env.clone();
    env.insert("WINEPREFIX".into(), path_arg(&req.prefix_dir)?);
    for (key, value) in [
        ("WINEPATH", &req.wine_path),
        ("DRI_PRIME", &req.dri_prime),
        ("DXVK_FILTER_DEVICE_NAME", &req.dxvk_device_filter),
        ("LANG", &req.locale),
        ("LC_ALL", &req.locale),
        ("LC_CTYPE", &req.locale),
        ("HOST_LC_ALL", &req.locale),
    ] {
        if let Some(value) = value {
            env.insert(key.into(), value.clone());
        }
    }
    if !req.dll_overrides.is_empty() {
        env.insert(
            "WINEDLLOVERRIDES".into(),
            format_dll_overrides(&req.dll_overrides)
                .ok_or(CoreError::InvalidLaunch("invalid DLL override"))?,
        );
    }
    let mut args = vec![];
    let program = if req.use_gamescope {
        let (w, h) = req.gamescope_resolution.unwrap_or((1280, 800));
        args.extend([
            "-W".into(),
            w.to_string(),
            "-H".into(),
            h.to_string(),
            "--".into(),
            path_arg(program)?,
        ]);
        "gamescope".into()
    } else {
        program.to_owned()
    };
    args.push(path_arg(&req.executable)?);
    args.extend(req.args.iter().cloned());
    Ok(SpawnSpec {
        program,
        args,
        env,
        cwd: req.cwd.clone(),
        scrub_appimage_env: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_normalized_and_checked() {
        let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        assert_eq!(
            format_dll_overrides(&[pair("Version.DLL", "b"), pair("version", "n,b")]).as_deref(),
            Some("version=n,b")
        );
        for entry in [pair("foo;bar", "n"), pair("a", "n;b=n"), pair(".dll", "b")] {
            assert_eq!(format_dll_overrides(&[entry]), None);
        }
        assert_eq!(format_dll_overrides(&[]), None);
    }

    #[test]
    fn literal_argv_and_scrub_then_override() {
        let tmp = tempfile::tempdir().unwrap();
        let mut spec = SpawnSpec {
            program: "/usr/bin/printf".into(),
            args: vec!["%s".into(), "$(false) ; *".into()],
            cwd: Some(tmp.path().into()),
            scrub_appimage_env: true,
            ..Default::default()
        };
        assert_eq!(OsProcessRunner.run(&spec).unwrap().stdout, b"$(false) ; *");
        spec.program = "/usr/bin/printenv".into();
        spec.args = vec!["APPDIR".into()];
        spec.env.insert("APPDIR".into(), "explicit".into());
        assert_eq!(OsProcessRunner.run(&spec).unwrap().stdout, b"explicit\n");
    }
}
