//! Read-only diagnostics. Only this module can populate the export schema.
//! Both previews and disk exports use the same already sanitized report.
pub mod redact;

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

use rustix::fs::{
    AtFlags, FileType, Mode, OFlags, RenameFlags, openat, renameat_with, statat, unlinkat,
};
use serde::Serialize;

use crate::{
    CoreError, Result,
    clarity::ClpkDigestStatus,
    config::{BackendKind, ProfileConfig, TranslationProviderKind},
    host_env::SandboxKind,
    paths::{fd_path, is_protected_path, open_beneath, open_root},
    prefix::deps::DiskSpaceStatus,
    runtime::{ProcessRunner, ProtonSource, RuntimeState, WineWow64Mode},
    session::{PreflightSummary, run_preflight_check},
};
pub use redact::{RedactionContext, sanitize_text};

pub const DIAGNOSTIC_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Serialize)]
pub struct DiagnosticReport {
    schema_version: u32,
    dewdrop_version: String,
    host: HostSummary,
    hardware: HardwareSummary,
    runtime: RuntimeSummary,
    dependencies: DependencySummary,
    game: GameSummary,
    clarity: ClaritySummary,
    readiness: ReadinessSummary,
    recent_errors: Vec<SanitizedErrorEntry>,
    warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
struct HostSummary {
    os_pretty_name: Option<String>,
    kernel_release: Option<String>,
    arch: String,
    sandbox: SandboxSummary,
}

#[derive(Debug, Serialize)]
enum SandboxSummary {
    None,
    Flatpak { app_id: Option<String> },
    AppImage,
}

#[derive(Debug, Serialize)]
struct HardwareSummary {
    gpus: Vec<String>,
    multi_gpu_detected: bool,
}

#[derive(Debug, Serialize)]
struct RuntimeSummary {
    selected_backend: BackendKind,
    umu_available: bool,
    umu_version: Option<String>,
    steamrt4_cached: bool,
    proton_builds: Vec<ProtonBuildSummary>,
    active_proton_id: Option<String>,
    active_umu_id: Option<String>,
    system_wine_available: bool,
    system_wine_version: Option<String>,
    system_wine_wow64_mode: WineWow64Mode,
    wine_gecko_available: bool,
}

#[derive(Debug, Serialize)]
struct ProtonBuildSummary {
    name: String,
    version: Option<String>,
    required_steamrt_appid: Option<u32>,
    source: ProtonSource,
}

#[derive(Debug, Serialize)]
struct DependencySummary {
    ja_jp_locale: bool,
    gstreamer_inspector_found: bool,
    gstreamer_present: Vec<String>,
    gstreamer_missing: Vec<String>,
    winetricks_available: bool,
    gamescope_available: bool,
    disk_space: DiskSpaceStatus,
}

#[derive(Debug, Serialize)]
struct GameSummary {
    installed: bool,
    game_version: Option<String>,
    boot_present: bool,
    launcher_present: bool,
    game_exe_present: bool,
    config_present: bool,
    updater_present: bool,
    title_present: bool,
    easy_play_data_present: bool,
}

#[derive(Debug, Serialize)]
struct ClaritySummary {
    installed: bool,
    version_update: Option<String>,
    dragonhook_installed: bool,
    dragonhook_matches_v690: Option<bool>,
    game_mods_populated: bool,
    language_pack_count: usize,
    language_packs: Vec<LanguagePackSummary>,
    configured_provider: Option<TranslationProviderKind>,
}

#[derive(Debug, Serialize)]
struct LanguagePackSummary {
    language: Option<String>,
    format_version: u8,
    entry_count: usize,
    digest_status: DigestStatus,
    executable_entry_count: usize,
    has_executable_plugins: bool,
}

#[derive(Debug, Serialize)]
enum DigestStatus {
    MatchesSelfDeclaredHeader,
    MismatchWithHeader,
    NoHeaderDigest,
}

#[derive(Debug, Serialize)]
struct ReadinessSummary {
    ready_for_japanese_play: bool,
    ready_for_english_play: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub enum DiagnosticErrorCategory {
    Session,
    Game,
    Prefix,
    Runtime,
    Clarity,
    Download,
    Archive,
    Storage,
    Configuration,
    Process,
}

#[derive(Debug, Serialize)]
pub struct SanitizedErrorEntry {
    pub category: DiagnosticErrorCategory,
    pub exit_code: Option<i32>,
    pub summary: String,
}

impl SanitizedErrorEntry {
    /// Never format the original error, its source chain or any string payload.
    pub fn from_core_error(error: &CoreError) -> Self {
        use CoreError::*;
        use DiagnosticErrorCategory as Kind;
        let exit_code = match error {
            SessionFailed { status } | InstallerFailed { status } | PrefixInitFailed { status } => {
                *status
            }
            _ => None,
        };
        let (category, summary) = match error {
            InvalidSessionTransition { .. } | InvalidLaunch(_) => {
                (Kind::Session, "Invalid launch request")
            }
            SessionFailed { .. } => (Kind::Session, "Game session failed"),
            Spawn { .. } => (Kind::Process, "Could not start process"),
            ConfigUtilityMissing { .. } => (Kind::Game, "Game configuration utility missing"),
            BaseGameNotInstalled { .. } | InstallationNotDetected { .. } => {
                (Kind::Game, "Game installation not detected")
            }
            TrialInstallerMissing(_) | InvalidInstaller(_) => (Kind::Game, "Installer unavailable"),
            InstallerFailed { .. } => (Kind::Game, "Installer failed"),
            ClarityMissing(_) => (Kind::Clarity, "Clarity missing"),
            InvalidClarityTag | InvalidClarityLayout => (Kind::Clarity, "Invalid Clarity release"),
            InvalidClpk(_) => (Kind::Clarity, "Invalid language pack"),
            InvalidDownloadUrl | ClarityDownload(_) | Download(_) | TrialDownload(_) => {
                (Kind::Download, "Download failed")
            }
            DownloadSize(_) | TrialTooLarge { .. } => (Kind::Download, "Unexpected download size"),
            InvalidRuntime(_) | InvalidRuntimeLayout(_) | NoPreviousProton => {
                (Kind::Runtime, "Runtime unavailable")
            }
            PrefixLocked { .. } => (Kind::Prefix, "Prefix in use"),
            PrefixInitFailed { .. } => (Kind::Prefix, "Prefix initialization failed"),
            EmptyPrefix { .. } | InvalidSnapshot(_) | PrefixFileTooLarge { .. } => {
                (Kind::Prefix, "Invalid prefix metadata")
            }
            EasyPlayDataPresent { .. } => (Kind::Prefix, "Local saves detected"),
            InsufficientDiskSpace { .. } => (Kind::Storage, "Insufficient disk space"),
            Io(_) | InvalidPath(_) | Walk(_) => (Kind::Storage, "File system operation failed"),
            InvalidDigest(_) | DigestMismatch { .. } => {
                (Kind::Archive, "Digest verification failed")
            }
            UnsupportedArchive | UnsafeArchiveEntry(_) | ArchiveLimitExceeded(_) | Zip(_) => {
                (Kind::Archive, "Invalid or unsafe archive")
            }
            InvalidConfig(_) | CorruptConfig { .. } | Json(_) | Toml(_) => {
                (Kind::Configuration, "Invalid configuration or state")
            }
        };
        Self {
            category,
            exit_code,
            summary: summary.into(),
        }
    }
}

fn os_name(contents: &str) -> Option<String> {
    let field = |name: &str| {
        contents
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.trim().trim_matches(['"', '\'']))
            .filter(|s| !s.is_empty())
    };
    if let Some(pretty) = field("PRETTY_NAME") {
        return Some(pretty.into());
    }
    let name = field("NAME")?;
    Some(match field("VERSION_ID") {
        Some(version) => format!("{name} {version}"),
        None => name.into(),
    })
}

/// The caller supplies the sandbox classification and launcher state. No log
/// files, session history, or Clarity preferences are used as input.
pub fn collect_diagnostics(
    profile: &ProfileConfig,
    state: &RuntimeState,
    sandbox: SandboxKind,
    runner: &dyn ProcessRunner,
) -> Result<DiagnosticReport> {
    check_path(&profile.prefix_dir)?;
    let mut check = run_preflight_check(&profile.prefix_dir, profile.backend, None, runner)?;
    // Discovery alone can miss managed runtimes or report a working system
    // fallback even when the selected profile points at a missing executable.
    let available = |path: &Path| path.is_absolute() && check_path(path).is_ok() && path.is_file();
    if let Some(id) = &state.active_umu_id {
        check.umu_caps.executable = state
            .installed
            .get(id)
            .map(|runtime| runtime.root.join("umu-run"))
            .filter(|path| available(path));
        check.umu_caps.version = state
            .installed
            .get(id)
            .and_then(|runtime| runtime.version.clone());
    }
    let runtime_available = match profile.backend {
        BackendKind::SystemWine => profile
            .wine_path
            .as_deref()
            .map_or(check.wine_caps.executable.is_some(), available),
        BackendKind::UmuProton => {
            let proton = if let Some(path) = &profile.proton_path {
                available(&path.join("proton"))
            } else if let Some(id) = &state.active_proton_id {
                state
                    .installed
                    .get(id)
                    .is_some_and(|r| available(&r.root.join("proton")))
            } else {
                !check.umu_caps.proton_builds.is_empty()
            };
            check.umu_caps.executable.is_some() && proton
        }
    };
    check.ready_for_japanese_play = check.game.is_some() && runtime_available;
    check.ready_for_english_play = check.ready_for_japanese_play && check.clarity.installed;
    let mut ctx = RedactionContext::for_host(&profile.prefix_dir, profile.game_dir.as_deref());
    if let Some(game) = &check.game {
        ctx.add_term(&game.root_dir.to_string_lossy());
    }
    let provider = (profile.translation_provider != TranslationProviderKind::None)
        .then_some(profile.translation_provider);
    Ok(DiagnosticReport::from_preflight(
        check, state, sandbox, provider, &ctx,
    ))
}

impl DiagnosticReport {
    pub fn record_error(&mut self, error: &CoreError) {
        self.recent_errors
            .push(SanitizedErrorEntry::from_core_error(error));
    }

    fn from_preflight(
        check: PreflightSummary,
        state: &RuntimeState,
        sandbox: SandboxKind,
        provider: Option<TranslationProviderKind>,
        ctx: &RedactionContext,
    ) -> Self {
        let clean = |value: &str| sanitize_text(value, ctx);
        let optional = |s: &Option<String>| s.as_deref().map(clean);
        let list = |items: &[String]| items.iter().map(|s| clean(s)).collect();
        let host = HostSummary {
            os_pretty_name: fs::read_to_string("/etc/os-release")
                .ok()
                .and_then(|s| os_name(&s))
                .map(|s| clean(&s)),
            kernel_release: fs::read_to_string("/proc/sys/kernel/osrelease")
                .ok()
                .map(|s| clean(s.trim())),
            arch: std::env::consts::ARCH.into(),
            sandbox: match sandbox {
                SandboxKind::None => SandboxSummary::None,
                SandboxKind::Flatpak { app_id } => SandboxSummary::Flatpak {
                    app_id: optional(&app_id),
                },
                SandboxKind::AppImage { .. } => SandboxSummary::AppImage,
            },
        };
        let deps = check.dependencies;
        let mut gpus: Vec<String> = list(&deps.gpus);
        gpus.sort();
        let hardware = HardwareSummary {
            gpus,
            multi_gpu_detected: deps.multi_gpu_detected,
        };
        let dependencies = DependencySummary {
            ja_jp_locale: deps.ja_jp_locale,
            gstreamer_inspector_found: deps.gstreamer.inspector_found,
            gstreamer_present: list(&deps.gstreamer.present),
            gstreamer_missing: list(&deps.gstreamer.missing),
            winetricks_available: deps.winetricks.is_some(),
            gamescope_available: deps.gamescope.is_some(),
            disk_space: deps.disk_status,
        };
        let umu = check.umu_caps;
        let wine = check.wine_caps;
        let runtime = RuntimeSummary {
            selected_backend: check.backend_kind,
            umu_available: umu.executable.is_some(),
            umu_version: optional(&umu.version),
            steamrt4_cached: umu.steamrt4_cached,
            proton_builds: umu
                .proton_builds
                .iter()
                .map(|p| ProtonBuildSummary {
                    name: clean(&p.name),
                    version: optional(&p.version),
                    required_steamrt_appid: p.required_steamrt_appid,
                    source: p.source,
                })
                .collect(),
            active_proton_id: optional(&state.active_proton_id),
            active_umu_id: optional(&state.active_umu_id),
            system_wine_available: wine.executable.is_some(),
            system_wine_version: optional(&wine.version),
            system_wine_wow64_mode: wine.wow64_mode,
            wine_gecko_available: wine.wine_gecko,
        };
        // The installation detector requires both boot and game. For a partial
        // install, inspect individual files without opening them for reading.
        let root = check.game.as_ref().map_or_else(
            || crate::paths::default_dqx_dir(&check.prefix_dir),
            |g| g.root_dir.clone(),
        );
        let prefix = open_root(&check.prefix_dir, OFlags::PATH).ok();
        let relative_root = root.strip_prefix(&check.prefix_dir).ok();
        let present = |relative: &str| {
            let (Some(prefix), Some(root)) = (&prefix, relative_root) else {
                return false;
            };
            open_beneath(prefix, &root.join(relative), OFlags::PATH, Mode::empty())
                .is_ok_and(|file| file.metadata().is_ok_and(|meta| meta.is_file()))
        };
        let game = GameSummary {
            installed: check.game.is_some(),
            game_version: check.game.as_ref().and_then(|g| optional(&g.game_version)),
            boot_present: present("Boot/DQXBoot.exe"),
            launcher_present: present("Boot/DQXLauncher.exe"),
            game_exe_present: present("Game/DQXGame.exe"),
            config_present: present("Game/DQXConfig.exe"),
            updater_present: present("Boot/DQXUpdater.exe"),
            title_present: present("Boot/DQXTitle.exe"),
            easy_play_data_present: check.easy_play.is_some(),
        };
        let status = check.clarity;
        let hook = status.dragonhook.filter(|h| h.installed);
        let clarity = ClaritySummary {
            installed: status.installed,
            version_update: optional(&status.version_update),
            dragonhook_installed: hook.is_some(),
            dragonhook_matches_v690: hook.map(|h| h.matches_v690_reference),
            game_mods_populated: status.game_mods_populated,
            language_pack_count: status.language_packs.len(),
            language_packs: status
                .language_packs
                .iter()
                .map(|p| LanguagePackSummary {
                    language: optional(&p.language),
                    format_version: p.format_version,
                    entry_count: p.entry_count,
                    digest_status: match p.digest_status {
                        ClpkDigestStatus::MatchesSelfDeclaredHeader => {
                            DigestStatus::MatchesSelfDeclaredHeader
                        }
                        ClpkDigestStatus::MismatchWithHeader { .. } => {
                            DigestStatus::MismatchWithHeader
                        }
                        ClpkDigestStatus::NoHeaderDigest => DigestStatus::NoHeaderDigest,
                    },
                    executable_entry_count: p.executable_entries.len(),
                    has_executable_plugins: p.has_executable_plugins,
                })
                .collect(),
            configured_provider: provider,
        };
        let readiness = ReadinessSummary {
            ready_for_japanese_play: check.ready_for_japanese_play,
            ready_for_english_play: check.ready_for_english_play,
        };
        let warnings = check
            .warnings
            .iter()
            .map(|text| {
                // Inspection failures contain a debug-formatted filename and arbitrary error.
                if text.starts_with("Could not inspect ") {
                    clean("Could not inspect a language pack.")
                } else {
                    clean(text)
                }
            })
            .collect();
        Self {
            schema_version: DIAGNOSTIC_SCHEMA_VERSION,
            dewdrop_version: env!("CARGO_PKG_VERSION").into(),
            host,
            hardware,
            runtime,
            dependencies,
            game,
            clarity,
            readiness,
            recent_errors: vec![],
            warnings,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticExportFormat {
    Text,
    Json,
}

pub fn format_json_preview(report: &DiagnosticReport) -> Result<String> {
    Ok(serde_json::to_string_pretty(report)?)
}

pub fn format_text_preview(report: &DiagnosticReport) -> String {
    use std::fmt::Write;
    fn value(text: &Option<String>) -> &str {
        text.as_deref().unwrap_or("unknown")
    }
    let host = &report.host;
    let hw = &report.hardware;
    let rt = &report.runtime;
    let deps = &report.dependencies;
    let game = &report.game;
    let clarity = &report.clarity;
    let sandbox = match &host.sandbox {
        SandboxSummary::None => "None".to_owned(),
        SandboxSummary::AppImage => "AppImage".to_owned(),
        SandboxSummary::Flatpak { app_id } => format!("Flatpak ({})", value(app_id)),
    };
    let mut text = format!(
        "Dewdrop {} diagnostics (schema {})\n\
         Privacy notice — Review this report before sharing. It includes hardware, software versions and local save presence.\n\n\
         Host — {} ({})\nKernel — {}\nSandbox — {}\nMultiple GPUs — {}\n",
        report.dewdrop_version,
        report.schema_version,
        value(&host.os_pretty_name),
        host.arch,
        value(&host.kernel_release),
        sandbox,
        hw.multi_gpu_detected,
    );
    for gpu in &hw.gpus {
        writeln!(text, "  GPU — {gpu}").unwrap();
    }
    writeln!(text, "\nSelected backend — {:?}\nUMU available — {} (version {}, active ID {})\nSteam Runtime 4 cached — {}\nActive Proton ID — {}",
        rt.selected_backend, rt.umu_available, value(&rt.umu_version), value(&rt.active_umu_id),
        rt.steamrt4_cached, value(&rt.active_proton_id)).unwrap();
    for build in &rt.proton_builds {
        let appid = build
            .required_steamrt_appid
            .map_or_else(|| "unknown".into(), |id| id.to_string());
        writeln!(
            text,
            "  Proton — {} ({:?}, version {}, Steam Runtime app ID {})",
            build.name,
            build.source,
            value(&build.version),
            appid
        )
        .unwrap();
    }
    writeln!(
        text,
        "System Wine available — {} (version {}, {:?})\nWine Gecko — {}\n\n\
        Japanese locale — {}\nGStreamer inspector — {}\n  Present — {}\n  Missing — {}\n\
        Winetricks — {}\nGamescope — {}\nDisk space — {:?}",
        rt.system_wine_available,
        value(&rt.system_wine_version),
        rt.system_wine_wow64_mode,
        rt.wine_gecko_available,
        deps.ja_jp_locale,
        deps.gstreamer_inspector_found,
        deps.gstreamer_present.join(", "),
        deps.gstreamer_missing.join(", "),
        deps.winetricks_available,
        deps.gamescope_available,
        deps.disk_space
    )
    .unwrap();
    writeln!(text, "\nDQX installed — {} (version {})\n  Boot {} | Launcher {} | Game {} | Config {} | Updater {} | Title {}\nEasy Play data present — {}",
        game.installed, value(&game.game_version), game.boot_present, game.launcher_present, game.game_exe_present, game.config_present,
        game.updater_present, game.title_present, game.easy_play_data_present).unwrap();
    let matches = clarity
        .dragonhook_matches_v690
        .map_or_else(|| "unknown".into(), |b| b.to_string());
    let provider = clarity
        .configured_provider
        .map_or_else(|| "none".into(), |p| format!("{p:?}"));
    writeln!(text, "\nClarity installed — {} (version {})\nDragonHook installed — {} (matches v6.9.0 reference — {})\n\
        Game/mods populated — {}\nConfigured provider — {}\nLanguage packs — {}", clarity.installed, value(&clarity.version_update),
        clarity.dragonhook_installed, matches, clarity.game_mods_populated, provider, clarity.language_pack_count).unwrap();
    for pack in &clarity.language_packs {
        writeln!(
            text,
            "  {} (format {}, {} entries, {:?}, {} executables, plugins {})",
            value(&pack.language),
            pack.format_version,
            pack.entry_count,
            pack.digest_status,
            pack.executable_entry_count,
            pack.has_executable_plugins
        )
        .unwrap();
    }
    writeln!(
        text,
        "\nReady for Japanese play — {}\nReady for English play — {}",
        report.readiness.ready_for_japanese_play, report.readiness.ready_for_english_play
    )
    .unwrap();
    for error in &report.recent_errors {
        write!(text, "Error ({:?}) — {}", error.category, error.summary).unwrap();
        if let Some(code) = error.exit_code {
            write!(text, " (exit code {code})").unwrap();
        }
        text.push('\n');
    }
    for warning in &report.warnings {
        writeln!(text, "Warning — {warning}").unwrap();
    }
    text
}

fn check_path(path: &Path) -> Result<()> {
    if is_protected_path(path, true) {
        return Err(CoreError::InvalidConfig("unsafe diagnostics path"));
    }
    Ok(())
}

fn export_directory(output: &Path) -> Result<File> {
    check_path(output)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = open_root(parent, OFlags::RDONLY)?;
    check_path(&fs::read_link(fd_path(&dir))?)?;
    Ok(dir)
}

pub fn export_report(
    report: &DiagnosticReport,
    output_path: &Path,
    format: DiagnosticExportFormat,
    overwrite: bool,
) -> Result<PathBuf> {
    let contents = match format {
        DiagnosticExportFormat::Json => format_json_preview(report)?,
        DiagnosticExportFormat::Text => format_text_preview(report),
    };
    let name = output_path
        .file_name()
        .filter(|name| {
            output_path
                .as_os_str()
                .as_encoded_bytes()
                .ends_with(name.as_encoded_bytes())
        })
        .ok_or(CoreError::InvalidConfig("expected an output file"))?;
    let dir = export_directory(output_path)?;
    match statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile => {
            return Err(CoreError::InvalidConfig(
                "expected a regular diagnostics file",
            ));
        }
        Err(e) if e != rustix::io::Errno::NOENT => return Err(io::Error::from(e).into()),
        _ => {}
    }
    // Keep all operations relative to the same directory descriptor, even if
    // an ancestor is renamed. CREATE | EXCL is create_new(true) for openat.
    let tmp = format!(".dewdrop-{}.tmp", uuid::Uuid::new_v4());
    let mut file = File::from(
        openat(
            &dir,
            tmp.as_str(),
            OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(io::Error::from)?,
    );
    let mut persist = || -> io::Result<()> {
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        let flags = if overwrite {
            RenameFlags::empty()
        } else {
            RenameFlags::NOREPLACE
        };
        renameat_with(&dir, tmp.as_str(), &dir, name, flags)?;
        Ok(())
    };
    if let Err(e) = persist() {
        let _ = unlinkat(&dir, tmp.as_str(), AtFlags::empty());
        return Err(e.into());
    }
    dir.sync_all()?;
    Ok(output_path.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clarity::ClpkInspection,
        config::AppConfig,
        paths::{AppPaths, isolated_clarity_dir},
        runtime::{DiscoveredProton, FakeProcessRunner, ProcessOutput},
    };
    use std::os::unix::fs::{MetadataExt, symlink};

    fn profile(prefix: &Path) -> ProfileConfig {
        let paths = AppPaths::from_roots(prefix, prefix, prefix, prefix).unwrap();
        let mut profile = AppConfig::new(&paths)
            .unwrap()
            .profiles
            .remove("default")
            .unwrap();
        profile.prefix_dir = prefix.to_owned();
        profile
    }

    fn runner() -> FakeProcessRunner {
        let runner = FakeProcessRunner::default();
        runner
            .outputs
            .borrow_mut()
            .extend((0..5).map(|_| Ok(ProcessOutput::default())));
        runner
    }

    fn report(prefix: &Path) -> DiagnosticReport {
        collect_diagnostics(
            &profile(prefix),
            &RuntimeState::default(),
            SandboxKind::None,
            &runner(),
        )
        .unwrap()
    }

    #[test]
    fn os_allowlist_and_fallback() {
        assert_eq!(
            os_name("ID=hidden\nNAME=Other\nPRETTY_NAME=\"Test Linux\"").unwrap(),
            "Test Linux"
        );
        assert_eq!(
            os_name("NAME='Example OS'\nVERSION_ID=5").unwrap(),
            "Example OS 5"
        );
        assert_eq!(os_name("ID=hidden\nVERSION=hidden"), None);
    }

    #[test]
    fn secrets_are_absent_from_both_previews() {
        let tmp = tempfile::tempdir().unwrap();
        let mut check =
            run_preflight_check(tmp.path(), BackendKind::UmuProton, None, &runner()).unwrap();
        let mut ctx = RedactionContext::for_host(
            Path::new("/opt/Private Prefix"),
            Some(Path::new("/mnt/Secret Game")),
        );
        ctx.add_term("extraSensitive");
        let mut samples = vec![
            "/opt/Private Prefix",
            "/mnt/Secret Game",
            "extraSensitive",
            "/home/HiddenUser/project",
            "/Users/HiddenUser",
            "/var/home/HiddenUser",
            "/run/media/HiddenUser/disk",
            "/media/HiddenUser",
            r"C:\UsErs\HiddenUser\folder name",
            "d:/USERS/HiddenUser/Documents",
            "Bearer SyntheticBearer",
            "sk-Synthetic",
            "sk-proj-Synthetic",
            "AIzaSynthetic",
            "ghp_Synthetic",
            "gho_Synthetic",
            "github_pat_Synthetic",
            "xoxb-Synthetic",
            "xoxp-Synthetic",
            "01234567-89ab-cdef-0123-456789abcdef:fx",
            "eyJheader.eyJbody.signature",
            "192.0.2.120",
            "2001:db8:abcd::1",
            "[fe80::2%eth0]:1281",
            "::1",
            "a+b@test.invalid",
            "user_settings.ini",
            "dqxclarity/cache",
            r"dqxclarity\cache",
            "machine-id",
            "mullvad",
            "wireguard",
            "OpenVPN",
            "tailscale",
            "protonvpn",
            "wg0",
            "tun0",
            "Authorization: Bearer hidden header",
            "Cookie: sid=hidden; more=secret",
            "SQEX_ID=HiddenUser",
            r#""PaSsWoRd": "hidden secret""#,
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        for key in [
            "password",
            "passwd",
            "pwd",
            "secret",
            "token",
            "api_key",
            "apikey",
            "auth",
            "authorization",
            "cookie",
            "session",
            "otp",
            "totp",
            "sqex",
            "square_enix",
            "player1_username",
            "player1_password",
            "player12_password",
            "deepl_key",
            "openai_key",
            "x-api-key",
        ] {
            samples.push(format!("{key} = 'UnhandledSecret with spaces'"));
        }
        for key in ["HOME", "USER", "LOGNAME"] {
            if let Ok(value) = std::env::var(key)
                && !value.is_empty()
            {
                assert!(sanitize_text(&value, &ctx).starts_with("<REDACTED"));
                samples.push(value);
            }
        }
        check.warnings = samples
            .iter()
            .map(|s| format!("privateWarning {s}"))
            .collect();
        check.dependencies.gpus = samples.iter().map(|s| format!("privateGpu {s}")).collect();
        check.umu_caps.version = Some("github_pat_InternalSecret".into());
        check.wine_caps.version = Some("cookie=InternalSecret".into());
        check.umu_caps.proton_builds = vec![DiscoveredProton {
            path: "/opt/InternalSecret".into(),
            name: "sk-InternalSecret".into(),
            version: Some("password=InternalSecret".into()),
            required_steamrt_appid: Some(42),
            source: ProtonSource::Managed,
        }];
        check.clarity.version_update = Some("SQEX=InternalSecret".into());
        check.clarity.language_packs.push(ClpkInspection {
            path: "InternalSecret".into(),
            format_version: 1,
            language: Some("InternalSecret@test.invalid".into()),
            author: Some("InternalSecret".into()),
            built_at: None,
            download_url: Some("InternalSecret".into()),
            file_size: 987654321,
            observed_file_sha256: "InternalSecret".into(),
            observed_payload_sha256: "InternalSecret".into(),
            digest_status: ClpkDigestStatus::MismatchWithHeader {
                declared: "InternalSecret".into(),
                actual: "InternalSecret".into(),
            },
            entry_count: 1,
            executable_entries: vec!["InternalSecret.dll".into()],
            has_executable_plugins: true,
            warnings: vec![],
        });
        let state = RuntimeState {
            active_umu_id: Some("token=InternalSecret".into()),
            active_proton_id: Some("session=InternalSecret".into()),
            ..Default::default()
        };
        let report = DiagnosticReport::from_preflight(
            check,
            &state,
            SandboxKind::Flatpak {
                app_id: Some("auth=InternalSecret".into()),
            },
            Some(TranslationProviderKind::Ollama),
            &ctx,
        );
        for (i, value) in report.warnings.iter().enumerate() {
            assert!(value.starts_with("<REDACTED"), "warning sample {i}");
        }
        for preview in [
            format_text_preview(&report),
            format_json_preview(&report).unwrap(),
        ] {
            for marker in [
                "privateWarning",
                "privateGpu",
                "InternalSecret",
                "HiddenUser",
                "UnhandledSecret",
                "Synthetic",
                "987654321",
                "user_settings.ini",
                "dqxclarity/cache",
                "machine-id",
                "2001:db8",
                "192.0.2",
                "test.invalid",
            ] {
                assert!(!preview.contains(marker), "leaked {marker}");
            }
            assert!(preview.contains("Ollama") && preview.contains("MismatchWithHeader"));
        }
    }

    #[test]
    fn error_entries_use_only_static_text_and_exit_codes() {
        const SECRET: &str = "https://InternalSecret.invalid/path?password=InternalSecret";
        let tmp = tempfile::tempdir().unwrap();
        let mut report = report(tmp.path());
        for error in [
            CoreError::InvalidRuntime(SECRET.into()),
            CoreError::InvalidLaunch(SECRET),
            CoreError::PrefixLocked {
                path: "/opt/InternalSecret".into(),
            },
            CoreError::ClarityMissing(SECRET.into()),
            CoreError::UnsafeArchiveEntry(SECRET.into()),
            CoreError::InvalidClpk(SECRET),
            CoreError::Spawn {
                program: SECRET.into(),
                source: io::Error::other(SECRET),
            },
            CoreError::DigestMismatch {
                expected: SECRET.into(),
                actual: SECRET.into(),
            },
            CoreError::CorruptConfig {
                primary_error: Box::new(CoreError::InvalidConfig(SECRET)),
                backup_error: Box::new(CoreError::InvalidPath(SECRET.into())),
            },
            CoreError::SessionFailed { status: Some(37) },
        ] {
            report.record_error(&error);
        }
        let last = report.recent_errors.last().unwrap();
        assert_eq!(last.exit_code, Some(37));
        assert_eq!(last.category, DiagnosticErrorCategory::Session);
        for text in [
            format_text_preview(&report),
            format_json_preview(&report).unwrap(),
        ] {
            assert!(text.contains("37"));
            assert!(
                !text.contains("InternalSecret")
                    && !text.contains("https://")
                    && !text.contains("/opt/")
            );
        }
    }

    #[test]
    fn distinguishes_partial_game_install_and_configured_runtime() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let game = crate::paths::default_dqx_dir(prefix);
        fs::create_dir_all(game.join("Boot")).unwrap();
        fs::write(game.join("Boot/DQXBoot.exe"), []).unwrap();
        let partial = report(prefix);
        assert!(partial.game.boot_present);
        assert!(!partial.game.installed && !partial.game.game_exe_present);
        fs::create_dir_all(game.join("Game")).unwrap();
        fs::write(game.join("Game/DQXGame.exe"), []).unwrap();
        fs::write(game.join("Game/Game.ver"), "8.1.0").unwrap();
        fs::create_dir(game.join("Game/mods")).unwrap();
        fs::write(game.join("Game/mods/test"), []).unwrap();
        let full = report(prefix);
        let json = serde_json::to_value(&full).unwrap();
        assert_eq!(json["game"]["game_version"], "8.1.0");
        assert_eq!(json["clarity"]["game_mods_populated"], true);
        let text = format_text_preview(&full);
        assert!(text.contains("version 8.1.0") && text.contains("Game/mods populated — true"));
        fs::write(game.join("Game/Game.ver"), "token=SYNTHETIC").unwrap();
        let redacted = report(prefix);
        assert!(
            !format_json_preview(&redacted)
                .unwrap()
                .contains("SYNTHETIC")
        );
        assert!(!format_text_preview(&redacted).contains("SYNTHETIC"));
        let mut profile = profile(prefix);
        profile.backend = BackendKind::SystemWine;
        profile.wine_path = Some(prefix.join("custom-wine"));
        let collect = || {
            collect_diagnostics(
                &profile,
                &RuntimeState::default(),
                SandboxKind::None,
                &runner(),
            )
            .unwrap()
        };
        assert!(!collect().readiness.ready_for_japanese_play);
        fs::write(prefix.join("custom-wine"), []).unwrap();
        assert!(collect().readiness.ready_for_japanese_play);
    }

    #[test]
    fn collection_is_read_only_and_rendering_is_deterministic() {
        use rustix::fs::inotify;
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path().join("prefix");
        assert!(!report(&prefix).game.installed);
        assert!(!prefix.exists());
        let clarity = isolated_clarity_dir(&prefix);
        let cache = prefix.join("drive_c/users/steamuser/AppData/Roaming/dqxclarity/cache");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(clarity.join("language-packs")).unwrap();
        let settings = clarity.join("user_settings.ini");
        let cookie = cache.join("session.cookie");
        fs::write(&settings, "SYNTHETIC").unwrap();
        fs::write(&cookie, "SYNTHETIC").unwrap();
        fs::write(clarity.join("version.update"), "player1_password=SYNTHETIC").unwrap();
        symlink(&settings, clarity.join("language-packs/SYNTHETIC.clpk")).unwrap();
        let watch = inotify::init(inotify::CreateFlags::NONBLOCK).unwrap();
        for path in [&settings, &cookie, &cache] {
            inotify::add_watch(&watch, path, inotify::WatchFlags::ALL_EVENTS).unwrap();
        }
        inotify::add_watch(&watch, &prefix, inotify::WatchFlags::CREATE).unwrap();
        let collect = || {
            collect_diagnostics(
                &profile(&prefix),
                &RuntimeState::default(),
                SandboxKind::AppImage {
                    path: "/opt/SYNTHETIC".into(),
                },
                &runner(),
            )
            .unwrap()
        };
        let first = collect();
        let second = collect();
        let text = format_text_preview(&first);
        let json = format_json_preview(&first).unwrap();
        assert_eq!(text, format_text_preview(&second));
        assert_eq!(json, format_json_preview(&second).unwrap());
        assert!(text.contains("Privacy notice"));
        assert!(json.contains("AppImage"));
        for output in [text, json] {
            assert!(!output.contains("SYNTHETIC") && !output.contains(prefix.to_str().unwrap()));
        }
        assert_eq!(
            rustix::io::read(&watch, &mut [0u8; 1024]),
            Err(rustix::io::Errno::WOULDBLOCK)
        );
        assert!(!prefix.join(crate::lock::PREFIX_LOCK_FILE).exists());
    }

    #[test]
    fn managed_umu_and_game_are_detected_below_a_home_alias() {
        use crate::runtime::{InstalledRuntime, RuntimeProvider};
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        symlink(tmp.path(), &home).unwrap();
        let prefix = home.join("prefix");
        let game = crate::paths::default_dqx_dir(&prefix);
        for file in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let path = game.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        let mut profile = profile(&prefix);
        profile.backend = BackendKind::UmuProton;
        profile.proton_path = Some(home.clone());
        fs::write(home.join("proton"), []).unwrap();
        let runtime = InstalledRuntime {
            id: "managed".into(),
            root: home.clone(),
            provider: RuntimeProvider::UmuZipapp,
            version: None,
            required_steamrt_appid: None,
            installed_at: chrono::Utc::now(),
        };
        let mut state = RuntimeState {
            active_umu_id: Some(runtime.id.clone()),
            ..Default::default()
        };
        state.installed.insert(runtime.id.clone(), runtime);
        let collect =
            || collect_diagnostics(&profile, &state, SandboxKind::None, &runner()).unwrap();
        assert!(!collect().readiness.ready_for_japanese_play);
        fs::write(home.join("umu-run"), []).unwrap();
        let report = collect();
        assert!(report.game.boot_present && report.game.game_exe_present);
        assert!(report.runtime.umu_available && report.readiness.ready_for_japanese_play);
        let output = prefix.join("report");
        export_report(&report, &output, DiagnosticExportFormat::Json, false).unwrap();
        assert_eq!(
            fs::read_to_string(output).unwrap(),
            format_json_preview(&report).unwrap()
        );
    }

    #[test]
    fn export_rejects_an_alias_hiding_a_protected_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let private = dir.join("dqxclarity/cache/child");
        fs::create_dir_all(&private).unwrap();
        symlink(dir.join("dqxclarity/cache"), dir.join("alias")).unwrap();
        let dest = dir.join("alias/child/report");
        assert!(export_report(&report(dir), &dest, DiagnosticExportFormat::Json, false).is_err());
        assert!(!private.join("report").exists());
    }

    #[test]
    fn export_is_private_atomic_and_refuses_links() {
        use DiagnosticExportFormat::*;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let report = report(dir);
        let path = dir.join("report");
        export_report(&report, &path, Json, false).unwrap();
        let original = fs::read_to_string(&path).unwrap();
        assert_eq!(original, format_json_preview(&report).unwrap());
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        let old = File::open(&path).unwrap();
        assert!(
            matches!(export_report(&report, &path, Text, false), Err(CoreError::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        export_report(&report, &path, Text, true).unwrap();
        let new = fs::metadata(&path).unwrap();
        assert_ne!(old.metadata().unwrap().ino(), new.ino());
        assert_eq!(new.mode() & 0o777, 0o600);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
        let link = dir.join("link");
        let parent = dir.join("parent");
        symlink(&path, &link).unwrap();
        symlink(dir, &parent).unwrap();
        for dest in [
            link,
            parent.join("report"),
            dir.join("user_settings.ini"),
            dir.join("machine-id"),
        ] {
            for force in [true, false] {
                assert!(export_report(&report, &dest, Json, force).is_err());
            }
        }
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            format_text_preview(&report)
        );
        assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
    }
}
