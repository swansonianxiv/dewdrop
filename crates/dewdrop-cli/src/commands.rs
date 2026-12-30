use std::{
    error::Error,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

use super::{
    ClarityAction, Command, ConfigAction, DiagnosticsAction, GameAction, PlayArgs, PrefixAction,
    ReportFormat, RuntimeAction, Target,
};
use dewdrop_core::{
    CoreError,
    archive::{ArchiveFormat, ArchiveLimits, SymlinkPolicy, extract_safely, extract_with_policy},
    clarity::{
        ClarityManager, ClarityUpstreamRelease, ClpkInspection, EnglishPackUpdateStatus,
        all_translation_providers, evaluate_clarity_updates, fetch_latest_clarity_release,
        inspect_clarity_status, inspect_clpk,
    },
    config::{AppConfig, BackendKind, LoadOutcome, ProfileConfig},
    diagnostics::{
        DiagnosticExportFormat, SanitizedErrorEntry, collect_diagnostics, export_report,
        format_json_preview, format_text_preview,
    },
    game::{
        InstallCoordinator, InstallLaunchOptions, PrefixSelection, detect_dqx_at,
        detect_dqx_in_prefix, resolve_prefix_selection,
    },
    hash::{verify_sha256, verify_sha512},
    host_env::SandboxKind,
    lock::PrefixLock,
    paths::AppPaths,
    prefix::{
        PrefixManager,
        deps::{DiskSpaceStatus, collect_dependencies},
        detect_easy_play_data,
        snapshot::{create_snapshot, list_snapshots, restore_snapshot},
    },
    runtime::{
        OsProcessRunner, RuntimeCatalog, RuntimeInstaller, RuntimeState, SystemWineBackend,
        UmuProtonBackend, resolve_backend,
    },
    session::{
        GameSessionSupervisor, LaunchMode, SessionLaunchOptions, SessionProcessRunner,
        run_preflight_check,
    },
};
use tracing::warn;

fn print_pack(pack: &ClpkInspection) {
    println!(
        "Pack {:?}  {:?}  format v{}  {} entries",
        pack.path, pack.language, pack.format_version, pack.entry_count
    );
    println!("  Author {:?}  built {:?}", pack.author, pack.built_at);
    println!("  File SHA-256 {}", pack.observed_file_sha256);
    println!("  ZIP SHA-256 {}", pack.observed_payload_sha256);
    println!(
        "  Header check {:?} (publisher unverified)",
        pack.digest_status
    );
    for entry in &pack.executable_entries {
        println!("  Executable {entry:?}");
    }
    for warning in &pack.warnings {
        println!("  Warning: {warning}");
    }
}

fn resolve_clarity_install_pin(
    explicit_tag: Option<&str>,
    local_zip: bool,
    fetch: impl FnOnce() -> dewdrop_core::Result<ClarityUpstreamRelease>,
) -> (Option<String>, Option<String>, Option<String>) {
    if local_zip {
        return (explicit_tag.map(str::to_owned), None, None);
    }
    if let Some(tag) = explicit_tag {
        return (Some(tag.to_owned()), None, None);
    }
    match fetch() {
        Ok(release) => (
            Some(release.tag_name),
            release.clarity_zip_sha256,
            release.english_pack_sha256,
        ),
        Err(err) => {
            warn!(
                error = %err,
                "could not resolve latest Clarity release metadata; falling back to unpinned latest URLs"
            );
            (None, None, None)
        }
    }
}

fn clarity(action: ClarityAction) -> Result<(), Box<dyn Error>> {
    let resolve_prefix = |prefix: Option<PathBuf>| -> Result<PathBuf, Box<dyn Error>> {
        match prefix {
            Some(path) => Ok(path),
            None => Ok(resolve_target(Target::default())?.1.prefix_dir),
        }
    };
    match action {
        ClarityAction::Providers { json } => {
            let providers = all_translation_providers();
            if json {
                println!("{}", serde_json::to_string_pretty(providers)?);
            } else {
                for p in providers {
                    println!(
                        "{}  {}  {:?}  {}",
                        p.clarity_key, p.display_name, p.tier, p.notes
                    );
                }
            }
        }
        ClarityAction::CheckUpdates { prefix, json } => {
            let status = inspect_clarity_status(&resolve_prefix(prefix)?)?;
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let release = rt.block_on(fetch_latest_clarity_release())?;
            let summary = evaluate_clarity_updates(&status, &release);
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                let yes_no = |b| if b { "yes" } else { "no" };
                let installed_version = if !status.installed {
                    "not installed"
                } else {
                    summary
                        .installed_clarity_version
                        .as_deref()
                        .unwrap_or("unknown")
                };
                println!("Installed DQXClarity version: {installed_version}");
                println!(
                    "Latest DQXClarity version: {}",
                    summary.latest_clarity_version
                );
                println!(
                    "DQXClarity update available: {}",
                    yes_no(summary.clarity_update_available)
                );
                match summary.english_pack_updated_at.as_deref() {
                    Some(updated_at) => println!(
                        "English pack update available: {} (updated at {updated_at})",
                        yes_no(summary.english_pack_update_available)
                    ),
                    None => println!(
                        "English pack update available: {}",
                        yes_no(summary.english_pack_update_available)
                    ),
                }
                println!(
                    "Only English pack present: {}",
                    yes_no(status.only_english_pack_present)
                );
                println!(
                    "English pack newer than Game/mods: {}",
                    yes_no(status.english_pack_newer_than_mods)
                );
            }
        }
        ClarityAction::SyncMods { prefix } => {
            let extracted = ClarityManager::new(AppPaths::resolve()?)
                .sync_english_pack_mods(&resolve_prefix(prefix)?)?;
            println!("Synced Game/mods from en.clpk ({extracted} files extracted).");
        }
        ClarityAction::Status { prefix, json } => {
            let status = inspect_clarity_status(&resolve_prefix(prefix)?)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                println!("Clarity installed: {}", status.installed);
                println!("Directory: {:?}", status.install_dir);
                if let Some(version) = status.version_update {
                    println!("Version: {version:?}");
                }
                if let Some(hook) = status.dragonhook {
                    println!("DragonHook installed: {}", hook.installed);
                    if let Some(hash) = hook.observed_sha256 {
                        println!(
                            "  SHA-256 {hash}  matches v6.9.0: {}",
                            hook.matches_v690_reference
                        );
                    }
                }
                println!("Game/mods populated: {}", status.game_mods_populated);
                println!(
                    "Only English pack present: {}",
                    status.only_english_pack_present
                );
                println!(
                    "English pack newer than Game/mods: {}",
                    status.english_pack_newer_than_mods
                );
                for pack in &status.language_packs {
                    print_pack(pack);
                }
                for warning in status.warnings {
                    println!("Warning: {warning}");
                }
            }
        }
        ClarityAction::InspectPack { file, json } => {
            let pack = inspect_clpk(&file)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&pack)?);
            } else {
                print_pack(&pack);
            }
        }
        ClarityAction::Install {
            prefix,
            local_zip,
            tag,
        } => {
            let prefix = resolve_prefix(prefix)?;
            let paths = AppPaths::resolve()?;
            let provider = load_config(&paths)
                .ok()
                .and_then(|c| {
                    c.profiles
                        .get(&c.active_profile)
                        .map(|p| p.translation_provider)
                })
                .unwrap_or(dewdrop_core::config::TranslationProviderKind::None);
            let manager = ClarityManager::new(paths);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let (resolved_tag, expected_zip_sha, expected_pack_sha) =
                resolve_clarity_install_pin(tag.as_deref(), local_zip.is_some(), || {
                    rt.block_on(fetch_latest_clarity_release())
                });
            let result = rt.block_on(manager.install_or_update_verified(
                &prefix,
                local_zip.as_deref(),
                resolved_tag.as_deref(),
                expected_zip_sha.as_deref(),
            ))?;
            println!("Installed Clarity at {:?}", result.executable);
            println!(
                "Observed ZIP SHA-256 {} (publisher unverified)",
                result.observed_zip_sha256
            );
            if local_zip.is_none() {
                let pack = rt.block_on(manager.update_english_pack_for_tag(
                    &prefix,
                    resolved_tag.as_deref(),
                    expected_pack_sha.as_deref(),
                ))?;
                match pack.status {
                    EnglishPackUpdateStatus::Installed => {
                        println!(
                            "Installed English language pack at {:?} (SHA-256 {})",
                            pack.path,
                            pack.observed_file_sha256.unwrap_or_default()
                        );
                    }
                    EnglishPackUpdateStatus::UpdatedPackOnly => {
                        println!(
                            "Updated English language pack at {:?} (SHA-256 {}); Game/mods was not rebuilt.",
                            pack.path,
                            pack.observed_file_sha256.unwrap_or_default()
                        );
                    }
                    EnglishPackUpdateStatus::UpdatedAndSynced { extracted_files } => {
                        println!(
                            "Updated English language pack at {:?} (SHA-256 {}) and synced Game/mods ({extracted_files} files extracted).",
                            pack.path,
                            pack.observed_file_sha256.unwrap_or_default()
                        );
                    }
                    EnglishPackUpdateStatus::AlreadyUpToDate => {
                        println!(
                            "English language pack at {:?} is already up to date (SHA-256 {}).",
                            pack.path,
                            pack.observed_file_sha256.unwrap_or_default()
                        );
                    }
                    EnglishPackUpdateStatus::DeferredMultiplePacks => {
                        println!(
                            "Deferred English language pack update at {:?}: multiple language packs are present. Open DQXClarity to manage pack updates.",
                            pack.path
                        );
                    }
                }
            }
            if manager.bootstrap_fresh_settings(&prefix, provider)? {
                println!(
                    "Pre-configured fresh DQXClarity settings (SimultaneousLaunch + en.clpk). Open DQXClarity -> Game -> Add DragonHook once."
                );
            } else {
                println!("Existing DQXClarity user_settings.ini preserved.");
            }
        }
    }
    Ok(())
}

fn load_config(paths: &AppPaths) -> Result<AppConfig, Box<dyn Error>> {
    Ok(match AppConfig::load_or_recover(&paths.config_file())? {
        None => AppConfig::new(paths)?,
        Some(LoadOutcome::Loaded(config)) => config,
        Some(LoadOutcome::RecoveredFromBackup {
            config,
            primary_error,
        }) => {
            warn!(error = %primary_error, "using backup configuration");
            config
        }
    })
}

fn resolve_target(target: Target) -> Result<(String, ProfileConfig), Box<dyn Error>> {
    resolve_target_in(&AppPaths::resolve()?, target)
}

fn resolve_target_in(
    paths: &AppPaths,
    target: Target,
) -> Result<(String, ProfileConfig), Box<dyn Error>> {
    let mut config = load_config(paths)?;
    let name = target.profile.unwrap_or(config.active_profile);
    let mut profile = config
        .profiles
        .remove(&name)
        .ok_or("unknown game profile")?;
    if let Some(prefix) = target.prefix {
        profile.prefix_dir = std::path::absolute(prefix)?;
    }
    Ok((name, profile))
}

fn runtime_state(backend: BackendKind) -> dewdrop_core::Result<Option<RuntimeState>> {
    match backend {
        BackendKind::UmuProton => RuntimeInstaller::new(AppPaths::resolve()?)
            .state()
            .map(Some),
        BackendKind::SystemWine => Ok(None),
    }
}

fn game(action: GameAction) -> Result<(), Box<dyn Error>> {
    let name = match &action {
        GameAction::Detect { prefix, dir, json } => {
            let found = if let Some(root) = dir {
                detect_dqx_at(root)?
            } else if let Some(prefix) = prefix {
                match resolve_prefix_selection(prefix)? {
                    PrefixSelection::Prefix { prefix_dir, .. } => {
                        detect_dqx_in_prefix(&prefix_dir)?
                    }
                    _ => detect_dqx_in_prefix(prefix)?,
                }
            } else {
                let profile = resolve_target(Target::default())?.1;
                detect_dqx_in_prefix(&profile.prefix_dir)?
            };
            if *json {
                println!("{}", serde_json::to_string_pretty(&found)?);
            } else if let Some(game) = found {
                println!("DQX: {}", game.root_dir.display());
                if let Some(ver) = game.game_version {
                    println!("Version: {ver}");
                }
                for exe in [
                    Some(game.boot_exe),
                    game.launcher_exe,
                    Some(game.game_exe),
                    game.config_exe,
                    game.updater_exe,
                    game.title_exe,
                ]
                .into_iter()
                .flatten()
                {
                    println!("  {}", exe.display());
                }
            } else {
                println!("No DQX installation detected.");
            }
            return Ok(());
        }
        GameAction::Install { profile, .. } | GameAction::Expand { profile, .. } => {
            profile.as_deref()
        }
    };
    let paths = AppPaths::resolve()?;
    let (_, profile) = resolve_target_in(
        &paths,
        Target {
            profile: name.map(str::to_owned),
            prefix: None,
        },
    )?;
    let prefix = &profile.prefix_dir;
    let state = runtime_state(profile.backend)?;
    let backend = resolve_backend(&profile, state.as_ref(), &OsProcessRunner)?;
    let coordinator = InstallCoordinator::new(paths);
    let mut opts = InstallLaunchOptions {
        dxvk_device_filter: profile.dxvk_device_filter,
        dri_prime: profile.dri_prime,
        use_gamescope: profile.use_gamescope,
        ..Default::default()
    };
    match action {
        GameAction::Install {
            installer_zip,
            skip_download,
            force_low_disk,
            ..
        } => {
            opts.allow_low_disk = force_low_disk;
            match InstallCoordinator::check_disk_for_install(prefix, force_low_disk)? {
                DiskSpaceStatus::Sufficient => (),
                DiskSpaceStatus::MinimumOnly => {
                    warn!("Less than the recommended 60 GiB available.")
                }
                DiskSpaceStatus::Insufficient => {
                    warn!("Continuing with less than the required 48 GiB available.")
                }
                DiskSpaceStatus::Unknown => warn!("Could not determine free disk space."),
            }
            let trial = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(
                    coordinator.prepare_trial_installer(installer_zip.as_deref(), skip_download),
                )?;
            if !trial.observed_sha256.is_empty() {
                println!(
                    "Trial ZIP: {} bytes, observed SHA-256 {} (no vendor checksum)",
                    trial.bytes, trial.observed_sha256
                );
            }
            println!(
                "Running {}. Keep the default installation directory.",
                trial.installer_exe.display()
            );
            let installed = coordinator.run_trial_install(
                backend.as_ref(),
                &SessionProcessRunner,
                prefix,
                &trial.installer_exe,
                &opts,
            )?;
            println!("Detected DQX at {}", installed.root_dir.display());
        }
        GameAction::Expand { installer_exe, .. } => {
            coordinator.run_expansion_install(
                backend.as_ref(),
                &SessionProcessRunner,
                prefix,
                &installer_exe,
                &opts,
            )?;
            println!("Expansion installer exited successfully.");
        }
        GameAction::Detect { .. } => unreachable!(),
    }
    Ok(())
}

fn prefix(action: PrefixAction) -> Result<(), Box<dyn Error>> {
    let paths = AppPaths::resolve()?;
    let lock_prefix = |profile: &str, dir: Option<PathBuf>| -> dewdrop_core::Result<_> {
        let dir = dir.unwrap_or(paths.prefix_dir(profile)?);
        // PrefixLock::acquire creates missing directories. A typo must not create a prefix.
        if !dir.symlink_metadata()?.is_dir() {
            return Err(dewdrop_core::CoreError::InvalidPath(dir));
        }
        let lock = PrefixLock::acquire(&dir)?;
        Ok((dir, lock))
    };
    match action {
        PrefixAction::Check { prefix, json } => {
            let target = prefix.as_deref().unwrap_or(&paths.data_dir);
            let report = collect_dependencies(target, &OsProcessRunner);
            let saves = prefix
                .as_deref()
                .map(detect_easy_play_data)
                .transpose()?
                .flatten();
            if json {
                let mut value = serde_json::to_value(report)?;
                if prefix.is_some() {
                    value["easy_play_data"] = serde_json::to_value(saves)?;
                }
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                println!("Host ja_JP.UTF-8: {}", report.ja_jp_locale);
                println!(
                    "GStreamer: {} elements detected ({})",
                    report.gstreamer.present.len(),
                    report.gstreamer.present.join(", ")
                );
                println!("System Wine Gecko: {}", report.wine_gecko_system);
                for (name, path) in [
                    ("Winetricks", report.winetricks),
                    ("Gamescope", report.gamescope),
                ] {
                    println!(
                        "{name}: {}",
                        path.as_deref()
                            .and_then(|p| p.to_str())
                            .unwrap_or("not found")
                    );
                }
                match report.available_disk_bytes {
                    Some(bytes) => println!(
                        "Free disk space: {:.1} GiB ({:?})",
                        bytes as f64 / (1u64 << 30) as f64,
                        report.disk_status
                    ),
                    None => println!("Free disk space: unknown"),
                }
                for gpu in report.gpus {
                    println!("GPU: {gpu}");
                }
                for warning in report.warnings {
                    println!("Warning: {warning}");
                }
                if let Some(info) = saves {
                    println!(
                        "Warning: {} local DQX files found at {}. Deleting this prefix can permanently erase unregistered Easy Play characters.",
                        info.file_count,
                        info.path.display()
                    );
                } else if prefix.is_some() {
                    println!("No local DQX files detected in real save directories.");
                }
            }
        }
        PrefixAction::Snapshot {
            profile,
            prefix,
            runtime_id,
        } => {
            let (dir, lock) = lock_prefix(&profile, prefix)?;
            let meta = create_snapshot(&paths, &profile, &dir, &lock, runtime_id)?;
            println!("Created {} ({} metadata files)", meta.id, meta.files.len());
        }
        PrefixAction::Snapshots { profile, json } => {
            let snapshots = list_snapshots(&paths, &profile)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&snapshots)?);
            } else {
                for meta in snapshots {
                    println!(
                        "{}  {}  {} files  {}",
                        meta.id,
                        meta.created_at,
                        meta.files.len(),
                        meta.runtime_id.as_deref().unwrap_or("unknown runtime")
                    );
                }
            }
        }
        PrefixAction::Restore {
            profile,
            snapshot_id,
            prefix,
        } => {
            let (dir, lock) = lock_prefix(&profile, prefix)?;
            let meta = restore_snapshot(&paths, &profile, &dir, &lock, &snapshot_id)?;
            println!("Restored {} ({} metadata files)", meta.id, meta.files.len());
        }
    }
    Ok(())
}

fn runtime(action: RuntimeAction) -> Result<(), Box<dyn Error>> {
    match action {
        RuntimeAction::Catalog { json } => {
            let catalog = RuntimeCatalog::builtin();
            if json {
                println!("{}", serde_json::to_string_pretty(&catalog)?);
            } else {
                for r in catalog.releases {
                    println!("{}  {:?}  {} bytes", r.id, r.status, r.archive_size);
                }
            }
        }
        RuntimeAction::Detect { json } => {
            let umu = UmuProtonBackend::detect(&OsProcessRunner);
            let wine = SystemWineBackend::detect(&OsProcessRunner);
            if json {
                println!("{}", serde_json::to_string_pretty(&[umu, wine])?);
            } else {
                for caps in [&umu, &wine] {
                    println!(
                        "{:?}  {}  {}",
                        caps.kind,
                        caps.executable
                            .as_deref()
                            .and_then(|p| p.to_str())
                            .unwrap_or("not found"),
                        caps.version.as_deref().unwrap_or("unknown version")
                    );
                    for warning in &caps.warnings {
                        println!("  Warning: {warning}");
                    }
                }
                println!(
                    "Wine WoW64: {:?}  Gecko: {}",
                    wine.wow64_mode, wine.wine_gecko
                );
                println!("steamrt4 cached: {}", umu.steamrt4_cached);
                for p in umu.proton_builds {
                    println!(
                        "  {:?}  {}  {}  appid={}",
                        p.source,
                        p.name,
                        p.version.as_deref().unwrap_or("unknown version"),
                        p.required_steamrt_appid
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| "unknown".into())
                    );
                }
            }
        }
        RuntimeAction::Install { id } => {
            let catalog = RuntimeCatalog::builtin();
            let release = catalog
                .get(&id)
                .ok_or("unknown runtime, see runtime catalog")?;
            let installer = RuntimeInstaller::new(AppPaths::resolve()?);
            let installed = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(installer.install(release))?;
            println!("Activated {} at {}", installed.id, installed.root.display());
        }
        RuntimeAction::Rollback => {
            let restored = RuntimeInstaller::new(AppPaths::resolve()?).rollback()?;
            println!("Restored {} at {}", restored.id, restored.root.display());
        }
    }
    Ok(())
}

pub(super) fn run(command: Command) -> Result<(), Box<dyn Error>> {
    match command {
        Command::Check { target, json } => check(target, json)?,
        Command::Diagnostics { action } => diagnostics(action)?,
        Command::Update {
            target,
            no_relaunch_prompt,
        } => {
            launch(
                resolve_target(target)?.1,
                LaunchMode::UpdateOnly,
                false,
                no_relaunch_prompt,
            )?;
        }
        Command::ConfigTool(target) => {
            launch(
                resolve_target(target)?.1,
                LaunchMode::ConfigUtility,
                false,
                true,
            )?;
        }
        Command::Play(args) => play(args)?,
        Command::Uninstall {
            profile,
            confirm_easy_play_loss,
        } => {
            uninstall(AppPaths::resolve()?, &profile, confirm_easy_play_loss)?;
        }
        Command::Clarity { action } => clarity(action)?,
        Command::Game { action } => game(action)?,
        Command::Prefix { action } => prefix(action)?,
        Command::Runtime { action } => runtime(action)?,
        Command::Paths { json } => {
            let paths = AppPaths::resolve()?;
            let sandbox = SandboxKind::detect();
            if json {
                let mut value = serde_json::to_value(paths)?;
                value["sandbox"] = serde_json::to_value(sandbox)?;
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                println!("Config: {}", paths.config_dir.display());
                println!("Data: {}", paths.data_dir.display());
                println!("Cache: {}", paths.cache_dir.display());
                println!("State: {}", paths.state_dir.display());
                println!("Sandbox: {sandbox:?}");
            }
        }
        Command::Config { action } => {
            let paths = AppPaths::resolve()?;
            let path = paths.config_file();
            match action {
                ConfigAction::Init { force } => {
                    let config = AppConfig::new(&paths)?;
                    if force {
                        config.save_atomic(&path)?;
                    } else {
                        config.create_atomic(&path)?;
                    }
                    println!("Created {}", path.display());
                }
                ConfigAction::Show => {
                    let loaded = AppConfig::load_or_recover(&path)?
                        .ok_or("missing config, run config init")?;
                    let config = match loaded {
                        LoadOutcome::Loaded(c) => c,
                        LoadOutcome::RecoveredFromBackup {
                            config,
                            primary_error,
                        } => {
                            warn!(error = %primary_error, "showing backup configuration");
                            config
                        }
                    };
                    println!("{}", toml::to_string_pretty(&config)?);
                }
            }
        }
        Command::VerifyHash { file, digest } => {
            let result = match (digest.sha256, digest.sha512) {
                (Some(expected), None) => verify_sha256(&file, &expected),
                (None, Some(expected)) => verify_sha512(&file, &expected),
                _ => return Err("specify exactly one digest".into()),
            };
            println!("{}", if result.is_ok() { "PASS" } else { "FAIL" });
            result?;
        }
        Command::Extract {
            archive,
            dest,
            allow_relative_symlinks,
        } => {
            let format = ArchiveFormat::detect(&archive)?;
            let limits = ArchiveLimits::default();
            if allow_relative_symlinks {
                extract_with_policy(
                    &archive,
                    &dest,
                    format,
                    limits,
                    SymlinkPolicy::AllowRelativeWithinRoot,
                )?;
            } else {
                extract_safely(&archive, &dest, format, limits)?;
            }
            println!("Extracted to {}", dest.display());
        }
    }
    Ok(())
}

fn resolve_export_format(output: &Path, explicit: Option<ReportFormat>) -> DiagnosticExportFormat {
    use DiagnosticExportFormat::{Json, Text};
    match explicit {
        Some(ReportFormat::Json) => Json,
        Some(ReportFormat::Text) => Text,
        None if output
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json")) =>
        {
            Json
        }
        None => Text,
    }
}

fn diagnostics(action: DiagnosticsAction) -> Result<(), Box<dyn Error>> {
    use DiagnosticExportFormat::{Json, Text};
    let (target, format, destination) = match action {
        DiagnosticsAction::Preview { target, json } => {
            (target, if json { Json } else { Text }, None)
        }
        DiagnosticsAction::Export {
            output,
            target,
            format,
            force,
        } => {
            let format = resolve_export_format(&output, format);
            (target, format, Some((output, force)))
        }
    };
    let (_, profile) =
        resolve_target(target).map_err(|_| "Could not resolve the diagnostics profile.")?;
    let safe_error = |e: CoreError| SanitizedErrorEntry::from_core_error(&e).summary;
    let paths = AppPaths::resolve().map_err(safe_error)?;
    let state = RuntimeInstaller::new(paths).state().map_err(safe_error)?;
    let report = collect_diagnostics(&profile, &state, SandboxKind::detect(), &OsProcessRunner)
        .map_err(safe_error)?;
    let preview = match format {
        Json => format_json_preview(&report).map_err(safe_error)?,
        Text => format_text_preview(&report),
    };
    let mut stdout = io::stdout().lock();
    stdout.write_all(preview.as_bytes())?;
    stdout.flush()?;
    if let Some((output, force)) = destination {
        export_report(&report, &output, format, force).map_err(|error| match error {
            CoreError::Io(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                "Report already exists. Use --force to replace it."
            }
            _ => "Could not save diagnostics. Check the destination and its permissions.",
        })?;
    }
    Ok(())
}

fn check(target: Target, json: bool) -> Result<(), Box<dyn Error>> {
    let (name, profile) = resolve_target(target)?;
    let mut report = run_preflight_check(
        &profile.prefix_dir,
        profile.backend,
        Some(name),
        &OsProcessRunner,
    )?;
    // Host discovery cannot see every managed UMU or explicit profile path.
    // Use the same runtime selection and version probes as launch.
    if profile.backend == BackendKind::UmuProton || profile.wine_path.is_some() {
        match runtime_state(profile.backend)
            .and_then(|state| resolve_backend(&profile, state.as_ref(), &OsProcessRunner))
        {
            Ok(_) if report.game.is_some() && !report.ready_for_japanese_play => {
                report
                    .warnings
                    .push("Using the configured runtime outside host discovery.".into());
                report.ready_for_japanese_play = true;
                report.ready_for_english_play = report.clarity.installed;
            }
            Err(error) => {
                report
                    .warnings
                    .push(format!("Selected runtime unavailable: {error}"));
                report.ready_for_japanese_play = false;
                report.ready_for_english_play = false;
            }
            Ok(_) => {}
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if let Some(name) = report.profile {
        println!("Profile: {name}");
    }
    println!("Prefix: {}", report.prefix_dir.display());
    println!("Selected backend: {:?}", report.backend_kind);
    for caps in [&report.umu_caps, &report.wine_caps] {
        let version = match &caps.executable {
            Some(_) => caps.version.as_deref().unwrap_or("unknown version"),
            None => "not found",
        };
        println!("  {:?}: {version}", caps.kind);
    }
    println!("Proton builds: {}", report.umu_caps.proton_builds.len());
    println!("DQX installed: {}", report.game.is_some());
    println!("Clarity installed: {}", report.clarity.installed);
    println!("Local DQX saves detected: {}", report.easy_play.is_some());
    println!(
        "Ready for Japanese play: {}",
        report.ready_for_japanese_play
    );
    println!("Ready for English play: {}", report.ready_for_english_play);
    for warning in report.warnings {
        println!("Warning: {warning}");
    }
    Ok(())
}

fn play_mode(
    jp: bool,
    english: bool,
    autorun: bool,
    clarity_enabled: bool,
) -> Result<LaunchMode, &'static str> {
    if english || (!jp && clarity_enabled) {
        Ok(LaunchMode::EnglishClarity { autorun })
    } else if autorun {
        Err("--autorun requires English mode. Use --english or enable Clarity in the profile.")
    } else {
        Ok(LaunchMode::JapaneseBase)
    }
}

fn play(args: PlayArgs) -> Result<(), Box<dyn Error>> {
    let (_, mut profile) = resolve_target(args.target)?;
    let autorun = args.autorun
        || (!args.jp && (args.english || profile.clarity_enabled) && profile.clarity_autorun);
    let mode = play_mode(args.jp, args.english, autorun, profile.clarity_enabled)?;
    profile.dxvk_device_filter = args.dxvk_device.or(profile.dxvk_device_filter);
    profile.dri_prime = args.dri_prime.or(profile.dri_prime);
    profile.use_gamescope |= args.gamescope;
    profile.enable_proton_log |= args.proton_log;
    launch(profile, mode, args.wined3d, args.no_relaunch_prompt)
}

fn relaunch_prompt(attempt: u32, status: Option<i32>) -> bool {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return false;
    }
    let status = status.map_or_else(|| "no exit code".into(), |n| format!("exit code {n}"));
    eprintln!(
        "DQXBoot closed after attempt {attempt} ({status}). This can happen after a self-update."
    );
    eprint!("Relaunch DQXBoot in the same prefix? [y/N] ");
    let mut answer = String::new();
    io::stderr().flush().is_ok()
        && io::stdin().read_line(&mut answer).is_ok()
        && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn launch(
    profile: ProfileConfig,
    mode: LaunchMode,
    use_wined3d: bool,
    no_relaunch_prompt: bool,
) -> Result<(), Box<dyn Error>> {
    let state = runtime_state(profile.backend)?;
    let backend = resolve_backend(&profile, state.as_ref(), &OsProcessRunner)?;
    let mut opts = SessionLaunchOptions {
        dxvk_device_filter: profile.dxvk_device_filter,
        dri_prime: profile.dri_prime,
        use_gamescope: profile.use_gamescope,
        enable_proton_log: profile.enable_proton_log,
        disable_xalia: profile.disable_xalia,
        use_wined3d,
        ..Default::default()
    };
    if opts.enable_proton_log && backend.kind() == BackendKind::UmuProton {
        let dir = AppPaths::resolve()?.logs_dir();
        dewdrop_core::paths::ensure_private_dir(&dir)?;
        opts.proton_log_dir = Some(dir);
    }
    if matches!(mode, LaunchMode::EnglishClarity { .. }) {
        eprintln!(
            "Enable SimultaneousLaunch in Clarity to launch DQX. Clarity stores DirectLogin credentials and API keys in plaintext."
        );
    }
    let summary = GameSessionSupervisor::new().run_session(
        backend.as_ref(),
        &SessionProcessRunner,
        &profile.prefix_dir,
        mode,
        &opts,
        |attempt, status| !no_relaunch_prompt && relaunch_prompt(attempt, status),
    )?;
    for note in summary.notes {
        eprintln!("{note}");
    }
    if summary.last_exit_code != Some(0) {
        return Err(CoreError::SessionFailed {
            status: summary.last_exit_code,
        }
        .into());
    }
    println!(
        "Session finished after {} launch attempt(s).",
        summary.attempts
    );
    Ok(())
}

fn uninstall(paths: AppPaths, profile: &str, confirm: bool) -> Result<(), Box<dyn Error>> {
    let prefix = paths.prefix_dir(profile)?;
    if load_config(&paths)?
        .profiles
        .get(profile)
        .is_some_and(|p| p.prefix_dir != prefix)
    {
        return Err(
            "This profile uses a custom prefix. Only managed prefixes can be uninstalled.".into(),
        );
    }
    eprintln!(
        "WARNING: Removing {} permanently deletes its game files and any unregistered Easy Play characters.",
        prefix.display()
    );
    match PrefixManager::new(paths).safe_delete_prefix(profile, confirm) {
        Err(err @ CoreError::EasyPlayDataPresent { .. }) => {
            eprintln!(
                "UNINSTALL BLOCKED: Local saves found. Unregistered Easy Play characters will be permanently lost. Register them before uninstalling, or pass --confirm-easy-play-loss to accept this loss."
            );
            Err(err.into())
        }
        Err(err) => Err(err.into()),
        Ok(()) => {
            println!("Removed {}", prefix.display());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn language_flags_override_profile_and_autorun_needs_english() {
        assert_eq!(
            play_mode(true, false, false, true),
            Ok(LaunchMode::JapaneseBase)
        );
        assert_eq!(
            play_mode(false, true, false, false),
            Ok(LaunchMode::EnglishClarity { autorun: false })
        );
        assert_eq!(
            play_mode(false, false, true, true),
            Ok(LaunchMode::EnglishClarity { autorun: true })
        );
        assert!(play_mode(false, false, true, false).is_err());
    }

    #[test]
    fn export_format_honors_explicit_choice_over_extension() {
        use DiagnosticExportFormat::{Json, Text};
        for (name, explicit, expected) in [
            ("report.json", None, Json),
            ("report.JSON", None, Json),
            ("report.txt", None, Text),
            ("report", None, Text),
            ("report.json", Some(ReportFormat::Text), Text),
            ("report.txt", Some(ReportFormat::Json), Json),
        ] {
            assert_eq!(resolve_export_format(Path::new(name), explicit), expected);
        }
    }

    fn test_paths(name: &str) -> (PathBuf, AppPaths) {
        let root = std::env::temp_dir().join(format!("dewdrop-cli-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let paths = AppPaths::from_roots(&root, &root, &root, &root).unwrap();
        (root, paths)
    }

    #[test]
    fn target_defaults_to_active_profile_and_recovers_backup() {
        let (root, paths) = test_paths("target");
        let (name, mut trial) = resolve_target_in(&paths, Target::default()).unwrap();
        assert_eq!(name, "default");
        assert_eq!(trial.prefix_dir, paths.prefix_dir("default").unwrap());
        assert!(!paths.config_file().exists());

        let mut config = load_config(&paths).unwrap();
        trial.prefix_dir = paths.prefix_dir("trial").unwrap();
        config.profiles.insert("trial".into(), trial.clone());
        config.active_profile = "trial".into();
        config.save_atomic(&paths.config_file()).unwrap();
        config.active_profile = "default".into();
        config.save_atomic(&paths.config_file()).unwrap();
        fs::write(paths.config_file(), "invalid TOML").unwrap();
        assert_eq!(
            resolve_target_in(&paths, Target::default()).unwrap(),
            ("trial".into(), trial)
        );

        let target = Target {
            profile: Some("default".into()),
            prefix: Some("local-prefix".into()),
        };
        let (name, profile) = resolve_target_in(&paths, target).unwrap();
        assert_eq!(name, "default");
        assert_eq!(
            profile.prefix_dir,
            std::env::current_dir().unwrap().join("local-prefix")
        );
        let missing = Target {
            profile: Some("unknown".into()),
            prefix: None,
        };
        assert_eq!(
            resolve_target_in(&paths, missing).unwrap_err().to_string(),
            "unknown game profile"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn uninstall_refuses_custom_prefix_even_with_confirmation() {
        let (root, paths) = test_paths("custom");
        let managed = paths.prefix_dir("default").unwrap();
        let external = root.join("external");
        fs::create_dir_all(&managed).unwrap();
        fs::create_dir(&external).unwrap();
        let mut config = AppConfig::new(&paths).unwrap();
        config.profiles.get_mut("default").unwrap().prefix_dir = external.clone();
        config.save_atomic(&paths.config_file()).unwrap();
        let err = uninstall(paths, "default", true).unwrap_err();
        assert!(err.to_string().contains("custom prefix"));
        assert!(external.is_dir() && managed.is_dir());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn uninstall_refuses_local_saves_without_confirmation() {
        let (root, paths) = test_paths("uninstall");
        let prefix = paths.prefix_dir("trial").unwrap();
        let save = prefix.join("drive_c/users/test/Documents/My Games/DRAGON QUEST X/save");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::write(&save, []).unwrap();
        let error = uninstall(paths, "trial", false).unwrap_err();
        assert!(matches!(
            error.downcast_ref::<CoreError>(),
            Some(CoreError::EasyPlayDataPresent { .. })
        ));
        assert!(save.is_file());
        let paths = AppPaths::from_roots(&root, &root, &root, &root).unwrap();
        uninstall(paths, "trial", true).unwrap();
        assert!(!prefix.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn clarity_install_pin_respects_explicit_tag_local_zip_and_fresh_release() {
        let release = || ClarityUpstreamRelease {
            tag_name: "v6.10.0".into(),
            normalized_version: "6.10.0".into(),
            published_at: None,
            clarity_zip_sha256: Some("a".repeat(64)),
            english_pack_sha256: Some("b".repeat(64)),
            english_pack_updated_at: None,
        };
        assert_eq!(
            resolve_clarity_install_pin(None, true, || panic!("must not fetch for local zip")),
            (None, None, None)
        );
        assert_eq!(
            resolve_clarity_install_pin(Some("v6.9.0"), true, || panic!(
                "must not fetch for local zip"
            )),
            (Some("v6.9.0".into()), None, None)
        );
        assert_eq!(
            resolve_clarity_install_pin(Some("v6.9.0"), false, || panic!(
                "must not override explicit tag"
            )),
            (Some("v6.9.0".into()), None, None)
        );
        assert_eq!(
            resolve_clarity_install_pin(None, false, || Ok(release())),
            (
                Some("v6.10.0".into()),
                Some("a".repeat(64)),
                Some("b".repeat(64)),
            )
        );
        assert_eq!(
            resolve_clarity_install_pin(None, false, || Err(CoreError::InvalidClarityTag)),
            (None, None, None)
        );
    }
}
