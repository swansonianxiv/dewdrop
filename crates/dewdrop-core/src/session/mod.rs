//! Read-only readiness checks and exclusive, supervised DQX launches.
pub mod state;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use serde::Serialize;

use crate::{
    CoreError, Result,
    clarity::{
        ClarityLaunchOptions, ClarityStatus, build_clarity_launch_spec, inspect_clarity_status,
    },
    game::{DetectedInstallation, detect_dqx_in_prefix},
    host_env,
    lock::PrefixLock,
    prefix::{
        EasyPlaySaveInfo,
        deps::{DependencyReport, collect_dependencies},
        detect_easy_play_data,
    },
    runtime::{
        BackendCapabilities, BackendKind, CompatibilityBackend, LaunchRequest, ProcessOutput,
        ProcessRunner, ProtonVerb, SpawnSpec, SystemWineBackend, UmuProtonBackend,
    },
};

pub use state::{LaunchMode, SessionEvent, SessionMachine, SessionState};

#[derive(Debug, Clone)]
pub struct SessionLaunchOptions {
    pub dxvk_device_filter: Option<String>,
    pub dri_prime: Option<String>,
    pub use_gamescope: bool,
    pub gamescope_resolution: Option<(u32, u32)>,
    pub enable_proton_log: bool,
    pub proton_log_dir: Option<PathBuf>,
    pub disable_xalia: bool,
    pub use_wined3d: bool,
    pub locale: Option<String>,
    pub extra_dll_overrides: Vec<(String, String)>,
    /// Total attempts including the initial launch, which always runs once.
    pub max_relaunch_attempts: u32,
}

impl Default for SessionLaunchOptions {
    fn default() -> Self {
        Self {
            dxvk_device_filter: None,
            dri_prime: None,
            use_gamescope: false,
            gamescope_resolution: None,
            enable_proton_log: false,
            proton_log_dir: None,
            disable_xalia: false,
            use_wined3d: false,
            locale: Some(crate::runtime::DQX_JAPANESE_LOCALE.into()),
            extra_dll_overrides: vec![],
            max_relaunch_attempts: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionSummary {
    pub mode: LaunchMode,
    pub attempts: u32,
    pub last_exit_code: Option<i32>,
    pub final_state: SessionState,
    pub easy_play_detected: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PreflightSummary {
    pub profile: Option<String>,
    pub prefix_dir: PathBuf,
    pub backend_kind: BackendKind,
    pub umu_caps: BackendCapabilities,
    pub wine_caps: BackendCapabilities,
    pub dependencies: DependencyReport,
    pub game: Option<DetectedInstallation>,
    pub easy_play: Option<EasyPlaySaveInfo>,
    pub clarity: ClarityStatus,
    pub ready_for_japanese_play: bool,
    pub ready_for_english_play: bool,
    pub warnings: Vec<String>,
}

const EASY_PLAY_WARNING: &str = "Local DQX data detected. Deleting this prefix can permanently erase unregistered Easy Play characters.";

pub fn run_preflight_check(
    prefix_dir: &Path,
    backend_kind: BackendKind,
    profile: Option<String>,
    runner: &dyn ProcessRunner,
) -> Result<PreflightSummary> {
    preflight_with_backends(
        prefix_dir,
        backend_kind,
        profile,
        runner,
        UmuProtonBackend::detect(runner),
        SystemWineBackend::detect(runner),
    )
}

fn preflight_with_backends(
    prefix_dir: &Path,
    backend_kind: BackendKind,
    profile: Option<String>,
    runner: &dyn ProcessRunner,
    umu_caps: BackendCapabilities,
    wine_caps: BackendCapabilities,
) -> Result<PreflightSummary> {
    let clarity = inspect_clarity_status(prefix_dir)?;
    let game = detect_dqx_in_prefix(prefix_dir)?;
    let easy_play = detect_easy_play_data(prefix_dir)?;
    let dependencies = collect_dependencies(prefix_dir, runner);
    let selected = match backend_kind {
        BackendKind::UmuProton => &umu_caps,
        BackendKind::SystemWine => &wine_caps,
    };
    let ready_for_japanese_play = game.is_some()
        && selected.executable.is_some()
        && (backend_kind == BackendKind::SystemWine || !umu_caps.proton_builds.is_empty());
    let ready_for_english_play = ready_for_japanese_play && clarity.installed;
    let mut warnings = selected.warnings.clone();
    warnings.extend_from_slice(&dependencies.warnings);
    warnings.extend_from_slice(&clarity.warnings);
    if game.is_none() {
        warnings.push("DQX is missing. Install the game or check the prefix path.".into());
    }
    if easy_play.is_some() {
        warnings.push(EASY_PLAY_WARNING.into());
    }
    Ok(PreflightSummary {
        profile,
        prefix_dir: prefix_dir.into(),
        backend_kind,
        umu_caps,
        wine_caps,
        dependencies,
        game,
        easy_play,
        clarity,
        ready_for_japanese_play,
        ready_for_english_play,
        warnings,
    })
}

/// Game processes can be long-lived and produce sensitive output. Discard their
/// streams at the OS boundary instead of buffering them like a version probe.
pub struct SessionProcessRunner;

impl ProcessRunner for SessionProcessRunner {
    fn run(&self, spec: &SpawnSpec) -> Result<ProcessOutput> {
        let mut command = Command::new(host_env::resolve_program(&spec.program)?);
        if spec.scrub_appimage_env {
            host_env::apply_scrubbed_env(&mut command);
        }
        if let Some(dir) = &spec.cwd {
            command.current_dir(dir);
        }
        let status = command
            .args(&spec.args)
            .envs(&spec.env)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|source| CoreError::Spawn {
                program: spec.program.clone(),
                source,
            })?;
        if let Some(prefix) = spec.env.get("WINEPREFIX") {
            // A launcher can exit before its successor finishes starting.
            let prefix = fs::canonicalize(prefix).unwrap_or_else(|_| PathBuf::from(prefix));
            loop {
                thread::sleep(Duration::from_millis(500));
                if !dqx_process_present(Path::new("/proc"), &prefix) {
                    break;
                }
            }
        }
        Ok(ProcessOutput {
            status_code: status.code(),
            ..Default::default()
        })
    }
}

// Best effort when procfs is restricted. Check only process names and paths,
// never command lines or environment variables. Ignore other DQX prefixes.
fn dqx_process_present(proc_root: &Path, prefix: &Path) -> bool {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return false;
    };
    entries.flatten().any(|entry| {
        if !entry
            .file_name()
            .as_encoded_bytes()
            .iter()
            .all(u8::is_ascii_digit)
        {
            return false;
        }
        let pid = entry.path();
        let Ok(name) = fs::read_to_string(pid.join("comm")) else {
            return false;
        };
        let name = name.trim_end().to_ascii_lowercase();
        // Linux comm contains at most 15 bytes, often cutting off the installer suffix.
        if !(name.starts_with("dqx") && (name.ends_with(".exe") || name.len() == 15)) {
            return false;
        }
        if fs::read_link(pid.join("cwd")).is_ok_and(|cwd| cwd.starts_with(prefix)) {
            return true;
        }
        // Wine may use a working directory outside the prefix. Look for a
        // mapped DQX executable there instead, retaining spaces in the path.
        fs::read_to_string(pid.join("maps")).is_ok_and(|maps| {
            maps.lines()
                .filter_map(|line| line.find('/').map(|i| Path::new(&line[i..])))
                .any(|file| {
                    file.starts_with(prefix)
                        && file
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                })
        })
    })
}

#[derive(Debug, Default)]
pub struct GameSessionSupervisor {
    machine: SessionMachine,
}

impl GameSessionSupervisor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn machine(&self) -> &SessionMachine {
        &self.machine
    }

    pub fn build_session_spec(
        backend: &dyn CompatibilityBackend,
        prefix_dir: &Path,
        mode: LaunchMode,
        opts: &SessionLaunchOptions,
    ) -> Result<SpawnSpec> {
        let game =
            detect_dqx_in_prefix(prefix_dir)?.ok_or_else(|| CoreError::BaseGameNotInstalled {
                prefix: prefix_dir.into(),
            })?;
        let wine_path = game.windows_game_dir(prefix_dir);
        let executable = match mode {
            LaunchMode::JapaneseBase | LaunchMode::UpdateOnly => game.boot_exe,
            LaunchMode::ConfigUtility => {
                game.config_exe
                    .ok_or_else(|| CoreError::ConfigUtilityMissing {
                        prefix: prefix_dir.into(),
                    })?
            }
            LaunchMode::EnglishClarity { autorun } => {
                return build_clarity_launch_spec(
                    backend,
                    prefix_dir,
                    &ClarityLaunchOptions {
                        autorun,
                        dxvk_device_filter: opts.dxvk_device_filter.clone(),
                        dri_prime: opts.dri_prime.clone(),
                        use_gamescope: opts.use_gamescope,
                        gamescope_resolution: opts.gamescope_resolution,
                        enable_proton_log: opts.enable_proton_log,
                        proton_log_dir: opts.proton_log_dir.clone(),
                        disable_xalia: opts.disable_xalia,
                        use_wined3d: opts.use_wined3d,
                        locale: opts.locale.clone(),
                        extra_dll_overrides: opts.extra_dll_overrides.clone(),
                    },
                );
            }
        };
        backend.build_launch_spec(&LaunchRequest {
            cwd: executable.parent().map(Path::to_owned),
            executable,
            prefix_dir: prefix_dir.into(),
            wine_path: Some(wine_path),
            proton_verb: ProtonVerb::WaitForExitAndRun,
            dxvk_device_filter: opts.dxvk_device_filter.clone(),
            dri_prime: opts.dri_prime.clone(),
            use_gamescope: opts.use_gamescope,
            gamescope_resolution: opts.gamescope_resolution,
            enable_proton_log: opts.enable_proton_log,
            proton_log_dir: opts.proton_log_dir.clone(),
            disable_xalia: opts.disable_xalia,
            use_wined3d: opts.use_wined3d,
            locale: opts.locale.clone(),
            dll_overrides: opts.extra_dll_overrides.clone(),
            ..Default::default()
        })
    }

    pub fn run_session<F>(
        &mut self,
        backend: &dyn CompatibilityBackend,
        runner: &dyn ProcessRunner,
        prefix_dir: &Path,
        mode: LaunchMode,
        opts: &SessionLaunchOptions,
        mut should_relaunch: F,
    ) -> Result<SessionSummary>
    where
        F: FnMut(u32, Option<i32>) -> bool,
    {
        use SessionEvent::*;

        if self.machine.state() == SessionState::Idle {
            self.machine.apply(StartPrepare)?;
        }
        let result = (|| {
            // PrefixLock creates missing directories. Reject typos and symlinks first.
            let prefix_dir = prefix_dir.components().as_path();
            if !prefix_dir.is_absolute() || prefix_dir.is_symlink() {
                return Err(CoreError::InvalidPath(prefix_dir.into()));
            }
            if !prefix_dir.try_exists()? {
                return Err(CoreError::BaseGameNotInstalled {
                    prefix: prefix_dir.into(),
                });
            }
            let _lock = PrefixLock::acquire(prefix_dir)?;
            let easy_play_detected = detect_easy_play_data(prefix_dir)?.is_some();
            let mut notes = Vec::new();
            if easy_play_detected {
                notes.push(EASY_PLAY_WARNING.into());
            }
            let mut attempts = 0;
            let last_exit_code = loop {
                // A self-update can replace the executables between attempts.
                let spec = Self::build_session_spec(backend, prefix_dir, mode, opts)?;
                if self.machine.state() == SessionState::Preparing {
                    self.machine.apply(MarkReady)?;
                }
                self.machine.apply(BeginLaunch)?;
                self.machine.apply(MarkRunning)?;
                attempts += 1;
                let status = runner.run(&spec)?.status_code;
                self.machine.apply(BeginStop)?;
                self.machine.apply(FinishStop)?;
                if !matches!(mode, LaunchMode::JapaneseBase | LaunchMode::UpdateOnly)
                    || attempts >= opts.max_relaunch_attempts
                    || !should_relaunch(attempts, status)
                {
                    break status;
                }
                self.machine.apply(BeginInstallOrUpdate)?;
            };
            Ok(SessionSummary {
                mode,
                attempts,
                last_exit_code,
                final_state: self.machine.state(),
                easy_play_detected,
                notes,
            })
        })();
        if result.is_err() {
            self.machine.apply(Fail)?;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{LaunchMode::*, *};
    use crate::{
        game::DQX_WIN_GAME_DIR,
        paths::{default_dqx_dir, isolated_clarity_dir},
        runtime::{DiscoveredProton, FakeProcessRunner, ProtonSource, WineWow64Mode},
    };
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    fn backend() -> UmuProtonBackend {
        UmuProtonBackend {
            umu_run: "/bin/umu-run".into(),
            proton_path: "/opt/proton".into(),
        }
    }

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, []).unwrap();
    }

    fn install(prefix: &Path) {
        let game = default_dqx_dir(prefix);
        touch(&game.join("Boot/DQXBoot.exe"));
        touch(&game.join("Game/DQXGame.exe"));
    }

    fn runner(codes: &[i32]) -> FakeProcessRunner {
        let runner = FakeProcessRunner::default();
        runner
            .outputs
            .borrow_mut()
            .extend(codes.iter().map(|&code| {
                Ok(ProcessOutput {
                    status_code: Some(code),
                    ..Default::default()
                })
            }));
        runner
    }

    #[test]
    fn modes_select_the_right_program_directory_and_environment() {
        let tmp = tempdir().unwrap();
        let prefix = tmp.path();
        install(prefix);
        let game = default_dqx_dir(prefix);
        let config = game.join("Game/DQXConfig.exe");
        let clarity = isolated_clarity_dir(prefix).join("dqxclarity.exe");
        touch(&config);
        touch(&clarity);
        let opts = SessionLaunchOptions {
            dxvk_device_filter: Some("9070".into()),
            dri_prime: Some("1".into()),
            use_gamescope: true,
            gamescope_resolution: Some((1024, 768)),
            enable_proton_log: true,
            proton_log_dir: Some("/logs".into()),
            disable_xalia: true,
            use_wined3d: true,
            locale: Some("ja_JP.UTF-8".into()),
            extra_dll_overrides: vec![("test".into(), "b".into())],
            ..Default::default()
        };
        for (mode, exe) in [
            (JapaneseBase, game.join("Boot/DQXBoot.exe")),
            (UpdateOnly, game.join("Boot/DQXBoot.exe")),
            (ConfigUtility, config),
            (EnglishClarity { autorun: false }, clarity.clone()),
            (EnglishClarity { autorun: true }, clarity),
        ] {
            let spec =
                GameSessionSupervisor::build_session_spec(&backend(), prefix, mode, &opts).unwrap();
            assert_eq!(spec.program, Path::new("gamescope"));
            assert_eq!(
                spec.args[..6],
                ["-W", "1024", "-H", "768", "--", "/bin/umu-run"]
            );
            assert_eq!(spec.args[6], exe.to_str().unwrap());
            if mode == (EnglishClarity { autorun: true }) {
                assert_eq!(spec.args[7..], ["/r"]);
            } else {
                assert_eq!(spec.args.len(), 7);
            }
            assert_eq!(spec.cwd.as_deref(), exe.parent());
            let dlls = if matches!(mode, EnglishClarity { .. }) {
                "test=b;version=n,b"
            } else {
                "test=b"
            };
            for (key, value) in [
                ("WINEPATH", DQX_WIN_GAME_DIR),
                ("WINEPREFIX", prefix.to_str().unwrap()),
                ("WINEDLLOVERRIDES", dlls),
                ("PROTON_VERB", "waitforexitandrun"),
                ("DXVK_FILTER_DEVICE_NAME", "9070"),
                ("DRI_PRIME", "1"),
                ("LANG", "ja_JP.UTF-8"),
                ("LC_ALL", "ja_JP.UTF-8"),
                ("LC_CTYPE", "ja_JP.UTF-8"),
                ("HOST_LC_ALL", "ja_JP.UTF-8"),
                ("PROTON_LOG", "1"),
                ("PROTON_LOG_DIR", "/logs"),
                ("PROTON_USE_XALIA", "0"),
                ("PROTON_USE_WINED3D", "1"),
            ] {
                assert_eq!(spec.env[key], value);
            }
        }
        assert_eq!(
            SessionLaunchOptions::default().locale.as_deref(),
            Some("ja_JP.UTF-8")
        );
    }

    #[test]
    fn missing_files_have_specific_errors() {
        let tmp = tempdir().unwrap();
        let prefix = tmp.path();
        let spec = |mode| {
            GameSessionSupervisor::build_session_spec(&backend(), prefix, mode, &Default::default())
        };
        let english = EnglishClarity { autorun: true };
        for mode in [JapaneseBase, UpdateOnly, ConfigUtility, english] {
            assert!(matches!(
                spec(mode),
                Err(CoreError::BaseGameNotInstalled { .. })
            ));
        }
        install(prefix);
        assert!(matches!(
            spec(ConfigUtility),
            Err(CoreError::ConfigUtilityMissing { .. })
        ));
        assert!(matches!(spec(english), Err(CoreError::ClarityMissing(_))));
    }

    #[test]
    fn self_updates_are_bounded_and_exclusive_through_the_prompt() {
        let tmp = tempdir().unwrap();
        let prefix = tmp.path();
        install(prefix);
        touch(&prefix.join("drive_c/users/test/Documents/My Games/DRAGON QUEST X/save"));
        let mut supervisor = GameSessionSupervisor::new();
        let runner = runner(&[1, 2, 0, 0]);
        let opts = SessionLaunchOptions {
            max_relaunch_attempts: 3,
            ..Default::default()
        };
        let mut prompts = vec![];
        let summary = supervisor
            .run_session(
                &backend(),
                &runner,
                prefix,
                UpdateOnly,
                &opts,
                |attempt, code| {
                    assert!(matches!(
                        PrefixLock::acquire(prefix),
                        Err(CoreError::PrefixLocked { .. })
                    ));
                    prompts.push((attempt, code));
                    true
                },
            )
            .unwrap();
        assert_eq!(prompts, [(1, Some(1)), (2, Some(2))]);
        assert_eq!(summary.attempts, 3);
        assert_eq!(summary.last_exit_code, Some(0));
        assert!(summary.easy_play_detected && !summary.notes.is_empty());
        assert_eq!(summary.final_state, SessionState::Ready);
        assert_eq!(runner.calls.borrow().len(), 3);
        assert_eq!(
            supervisor
                .machine()
                .history()
                .iter()
                .filter(|(_, _, to)| *to == SessionState::InstallingOrUpdating)
                .count(),
            2
        );
        let summary = supervisor
            .run_session(&backend(), &runner, prefix, JapaneseBase, &opts, |_, _| {
                false
            })
            .unwrap();
        assert_eq!(summary.attempts, 1);
        drop(PrefixLock::acquire(prefix).unwrap());
    }

    #[test]
    fn non_boot_modes_never_prompt() {
        let tmp = tempdir().unwrap();
        let prefix = tmp.path();
        install(prefix);
        touch(&default_dqx_dir(prefix).join("Game/DQXConfig.exe"));
        touch(&isolated_clarity_dir(prefix).join("dqxclarity.exe"));
        for mode in [ConfigUtility, EnglishClarity { autorun: false }] {
            let summary = GameSessionSupervisor::new()
                .run_session(
                    &backend(),
                    &runner(&[0]),
                    prefix,
                    mode,
                    &Default::default(),
                    |_, _| panic!("unexpected prompt"),
                )
                .unwrap();
            assert_eq!(summary.attempts, 1);
        }
    }

    #[test]
    fn contention_and_runner_failure_return_to_idle() {
        let tmp = tempdir().unwrap();
        let prefix = tmp.path();
        install(prefix);
        let lock = PrefixLock::acquire(prefix).unwrap();
        let mut supervisor = GameSessionSupervisor::new();
        let runner = runner(&[]);
        let run = |s: &mut GameSessionSupervisor| {
            s.run_session(
                &backend(),
                &runner,
                prefix,
                JapaneseBase,
                &Default::default(),
                |_, _| false,
            )
        };
        assert!(matches!(
            run(&mut supervisor),
            Err(CoreError::PrefixLocked { .. })
        ));
        assert!(runner.calls.borrow().is_empty());
        assert_eq!(supervisor.machine().state(), SessionState::Idle);
        drop(lock);
        runner
            .outputs
            .borrow_mut()
            .push_back(Err(CoreError::InvalidLaunch("test")));
        assert!(matches!(
            run(&mut supervisor),
            Err(CoreError::InvalidLaunch("test"))
        ));
        assert_eq!(supervisor.machine().state(), SessionState::Idle);
        drop(PrefixLock::acquire(prefix).unwrap());
    }

    #[test]
    fn tracks_only_dqx_processes_in_the_selected_prefix() {
        let tmp = tempdir().unwrap();
        let pid = tmp.path().join("42");
        fs::create_dir(&pid).unwrap();
        fs::write(pid.join("comm"), "DQXGame.exe\n").unwrap();
        symlink("/one/Game", pid.join("cwd")).unwrap();
        let present = |dir: &str| dqx_process_present(tmp.path(), Path::new(dir));
        assert!(present("/one"));
        assert!(!present("/on"));
        fs::write(
            pid.join("maps"),
            "abcdef r-xp 0 0:0 1 /two/DRAGON QUEST X/Game/DQXGame.exe\n",
        )
        .unwrap();
        assert!(present("/two"));
        for name in ["DQXInstaller_ft", "DQXInstaller.ex", "DQXVer7Installe"] {
            fs::write(pid.join("comm"), format!("{name}\n")).unwrap();
            assert!(present("/one") && present("/two"));
            assert!(!present("/three"));
        }
        for name in ["XYZInstaller_ft", "DQXInstaller"] {
            fs::write(pid.join("comm"), name).unwrap();
            assert!(!present("/one"));
        }
        fs::write(pid.join("comm"), "dewdrop-cli\n").unwrap();
        assert!(!present("/one"));
    }

    #[test]
    fn preflight_does_not_create_a_missing_prefix_or_take_a_lock() {
        let tmp = tempdir().unwrap();
        let prefix = tmp.path().join("missing");
        let runner = runner(&[0; 5]);
        let check = run_preflight_check(&prefix, BackendKind::UmuProton, None, &runner).unwrap();
        assert!(!prefix.exists());
        assert!(!check.ready_for_japanese_play && !check.ready_for_english_play);
        assert!(
            runner
                .calls
                .borrow()
                .iter()
                .all(|spec| !spec.env.contains_key("WINEPREFIX"))
        );
    }

    #[test]
    fn readiness_depends_on_selected_runtime_game_and_clarity() {
        let tmp = tempdir().unwrap();
        let prefix = tmp.path();
        install(prefix);
        let caps = |kind| BackendCapabilities {
            kind,
            executable: Some("/fake/runtime".into()),
            version: None,
            wow64_mode: WineWow64Mode::Unknown,
            proton_builds: vec![],
            steamrt4_cached: false,
            wine_gecko: false,
            warnings: vec![],
        };
        let mut umu = caps(BackendKind::UmuProton);
        let mut wine = caps(BackendKind::SystemWine);
        let check = |kind, umu, wine| {
            preflight_with_backends(
                prefix,
                kind,
                Some("test".into()),
                &runner(&[0; 3]),
                umu,
                wine,
            )
            .unwrap()
        };
        assert!(!check(BackendKind::UmuProton, umu.clone(), wine.clone()).ready_for_japanese_play);
        let report = check(BackendKind::SystemWine, umu.clone(), wine.clone());
        assert!(report.ready_for_japanese_play && !report.ready_for_english_play);
        touch(&isolated_clarity_dir(prefix).join("dqxclarity.exe"));
        wine.executable = None;
        assert!(!check(BackendKind::SystemWine, umu.clone(), wine.clone()).ready_for_english_play);
        umu.proton_builds.push(DiscoveredProton {
            name: "test".into(),
            path: "/opt/proton".into(),
            version: None,
            required_steamrt_appid: None,
            source: ProtonSource::System,
        });
        let report = check(BackendKind::UmuProton, umu, wine);
        assert!(report.ready_for_japanese_play && report.ready_for_english_play);
        assert!(!prefix.join(crate::lock::PREFIX_LOCK_FILE).exists());
    }
}
