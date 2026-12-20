use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::views::{
    self,
    wizard::{Guide, Step},
};
use dqxpenguin_core::{
    CoreError, Result,
    clarity::ClarityManager,
    config::{AppConfig, BackendKind, LoadOutcome, ProfileConfig, TranslationProviderKind},
    diagnostics::{DiagnosticErrorCategory, SanitizedErrorEntry},
    game::{InstallCoordinator, InstallLaunchOptions, detect_dqx_in_prefix},
    host_env::find_in_path,
    paths::AppPaths,
    prefix::deps::DiskSpaceStatus,
    runtime::{
        CompatibilityBackend, OsProcessRunner, RuntimeInstaller, SystemWineBackend,
        UmuProtonBackend, WineWow64Mode, umu::discover_proton_installations,
    },
    session::{PreflightSummary, SessionProcessRunner, run_preflight_check},
};
use iced::{
    Element, Task,
    widget::{operation, scrollable},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Wizard,
    Home,
    Settings,
    Diagnostics,
    Uninstall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Trial,
    Existing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Folder,
    Trial,
    Expansion,
}

impl Picker {
    // Portal filters are only hints. Reject unexpected selections before
    // storing a path, inspecting a folder or passing a file to the core.
    fn accepts(self, path: &Path) -> bool {
        if !path.is_absolute() || path.parent().is_none() {
            return false;
        }
        let mut clarity = false;
        for part in path.iter() {
            if part == ".."
                || part.eq_ignore_ascii_case("user_settings.ini")
                || (clarity && part.eq_ignore_ascii_case("cache"))
            {
                return false;
            }
            clarity = part.eq_ignore_ascii_case("dqxclarity");
        }
        match self {
            Self::Folder => true,
            Self::Trial => path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip")),
            Self::Expansion => {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    return false;
                };
                let name = name.to_ascii_lowercase();
                name == "setup.exe"
                    || name
                        .strip_prefix("dqxver")
                        .and_then(|s| s.strip_suffix("installer.exe"))
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            }
        }
    }

    async fn pick(self) -> Option<PathBuf> {
        let dialog = rfd::AsyncFileDialog::new();
        let file = match self {
            Self::Folder => dialog.pick_folder().await,
            Self::Trial => {
                dialog
                    .add_filter("Square Enix trial", &["zip"])
                    .pick_file()
                    .await
            }
            Self::Expansion => {
                dialog
                    .add_filter("Square Enix installer", &["exe"])
                    .pick_file()
                    .await
            }
        }?;
        Some(file.path().to_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Save,
    Trial,
    Expansion,
    Clarity,
}

impl Job {
    pub fn activity(self) -> &'static str {
        match self {
            Self::Save => "Saving preferences…",
            Self::Trial => "Preparing or running the trial installer…",
            Self::Expansion => "Running the expansion installer…",
            Self::Clarity => "Installing DQXClarity in its own folder…",
        }
    }
}

type Outcome<T> = std::result::Result<T, String>;

#[derive(Debug, Clone)]
pub enum Message {
    Loaded(Outcome<Box<Setup>>),
    Retry,
    Screen(Screen),
    Step(Step),
    Guide(Guide),
    Details,
    Browse(Picker),
    Picked(Picker, Option<PathBuf>),
    DefaultFolder,
    Edition(Edition),
    AutomaticDownload,
    Clarity(bool),
    Provider(TranslationProviderKind),
    Scan,
    Scanned(Outcome<Arc<Check>>),
    Start(Job),
    Done(Job, Outcome<&'static str>),
    Finish,
}

#[derive(Debug)]
pub struct Check {
    pub report: PreflightSummary,
    pub engine: bool,
}

#[derive(Debug, Clone)]
pub struct Setup {
    config: AppConfig,
    config_file: PathBuf,
    default_folder: PathBuf,
    pub saved: bool,
    pub screen: Screen,
    pub step: Step,
    pub edition: Edition,
    pub trial: Option<PathBuf>,
    pub expansion: Option<PathBuf>,
    pub details: bool,
    pub guide: Guide,
    pub check: Option<Arc<Check>>,
    pub scanning: bool,
    pub picking: bool,
    pub job: Option<Job>,
    pub notice: Option<&'static str>,
    pub error: Option<String>,
}

fn safe_error(error: CoreError) -> String {
    let entry = SanitizedErrorEntry::from_core_error(&error);
    match entry.category {
        DiagnosticErrorCategory::Runtime => {
            "Compatibility engine unavailable. Check your installation and try again.".into()
        }
        DiagnosticErrorCategory::Prefix => {
            "Check the game folder and close any running game windows.".into()
        }
        DiagnosticErrorCategory::Configuration => {
            "Settings could not be read or saved. Check your configuration and backup.".into()
        }
        _ => entry.summary,
    }
}

async fn worker<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Outcome<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| "The background task stopped. Please retry.".to_owned())?
        .map_err(safe_error)
}

pub enum App {
    Loading,
    Failed(String),
    Ready(Box<Setup>),
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        (
            Self::Loading,
            Task::perform(
                worker(|| Setup::load(&AppPaths::resolve()?).map(Box::new)),
                Message::Loaded,
            ),
        )
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Retry if matches!(self, Self::Failed(_)) => {
                let (state, task) = Self::boot();
                *self = state;
                task
            }
            Message::Loaded(result) => match result {
                Ok(mut setup) => {
                    let task = setup.scan();
                    *self = Self::Ready(setup);
                    task
                }
                Err(e) => {
                    *self = Self::Failed(e);
                    Task::none()
                }
            },
            msg => match self {
                Self::Ready(setup) => setup.update(msg),
                _ => Task::none(),
            },
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        views::view(self)
    }
}

impl Setup {
    fn load(paths: &AppPaths) -> Result<Self> {
        let config_file = paths.config_file();
        let (config, saved, notice) = match AppConfig::load_or_recover(&config_file)? {
            None => (AppConfig::new(paths)?, false, None),
            Some(LoadOutcome::Loaded(config)) => (config, true, None),
            Some(LoadOutcome::RecoveredFromBackup { config, .. }) => (
                config,
                false,
                Some("Loaded backup settings. Review and save them to restore your configuration."),
            ),
        };
        let profile = &config.profiles[&config.active_profile];
        let default_folder = paths.prefix_dir(&config.active_profile)?;
        // Keep the folder picker accessible if the saved drive is unavailable.
        // Preflight reports inspection failures and disables install actions.
        let game = detect_dqx_in_prefix(&profile.prefix_dir).is_ok_and(|game| game.is_some());
        Ok(Self {
            config,
            config_file,
            default_folder,
            saved,
            screen: if saved && game {
                Screen::Home
            } else {
                Screen::Wizard
            },
            step: Step::Folder,
            edition: if game {
                Edition::Existing
            } else {
                Edition::Trial
            },
            trial: None,
            expansion: None,
            details: false,
            guide: Guide::Installer,
            check: None,
            scanning: false,
            picking: false,
            job: None,
            notice,
            error: None,
        })
    }

    pub fn profile(&self) -> &ProfileConfig {
        &self.config.profiles[&self.config.active_profile]
    }

    fn edit(&mut self) -> &mut ProfileConfig {
        self.saved = false;
        self.notice = None;
        self.config
            .profiles
            .get_mut(&self.config.active_profile)
            .expect("validated active profile")
    }

    pub fn game(&self) -> bool {
        self.check.as_ref().is_some_and(|c| c.report.game.is_some())
    }

    pub fn busy(&self) -> bool {
        self.scanning || self.picking || self.job.is_some()
    }

    pub fn allowed(&self, job: Job) -> bool {
        if self.busy() || self.step != Step::Install {
            return false;
        }
        let check = self.check.as_deref();
        match job {
            Job::Save => !self.saved,
            Job::Trial => {
                self.edition == Edition::Trial
                    && !self.game()
                    && check.is_some_and(|c| {
                        c.engine
                            && c.report.dependencies.disk_status != DiskSpaceStatus::Insufficient
                    })
            }
            Job::Expansion => {
                self.edition == Edition::Existing
                    && self.game()
                    && self.expansion.is_some()
                    && check.is_some_and(|c| c.engine)
            }
            Job::Clarity => self.profile().clarity_enabled && self.game(),
        }
    }

    pub fn can_finish(&self) -> bool {
        self.step == Step::Install && self.saved && self.game() && !self.busy()
    }

    fn scan(&mut self) -> Task<Message> {
        self.scanning = true;
        self.check = None;
        let profile = self.profile().clone();
        let name = self.config.active_profile.clone();
        Task::perform(
            worker(move || {
                let report = run_preflight_check(
                    &profile.prefix_dir,
                    profile.backend,
                    Some(name),
                    &OsProcessRunner,
                )?;
                Ok(Arc::new(Check {
                    report,
                    engine: backend(&profile).is_ok(),
                }))
            }),
            Message::Scanned,
        )
    }

    fn folder(&mut self, path: PathBuf) -> Task<Message> {
        if path != self.profile().prefix_dir {
            let profile = self.edit();
            profile.prefix_dir = path;
            profile.game_dir = None;
            self.expansion = None;
        }
        self.error = None;
        self.scan()
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        use Message as M;
        match msg {
            M::Guide(tab) => self.guide = tab,
            M::Scanned(result) => {
                self.scanning = false;
                match result {
                    Ok(check) => {
                        if self.step == Step::Folder {
                            self.edition = if check.report.game.is_some() {
                                Edition::Existing
                            } else {
                                Edition::Trial
                            };
                        }
                        self.check = Some(check);
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            M::Done(job, result) => {
                self.job = None;
                match result {
                    Ok(note) => {
                        self.notice = Some(note);
                        if job == Job::Save {
                            self.saved = true;
                        }
                    }
                    Err(e) => self.error = Some(e),
                }
                if job != Job::Save {
                    return self.scan();
                }
            }
            M::Picked(kind, path) => {
                self.picking = false;
                if let Some(path) = path {
                    if !kind.accepts(&path) {
                        self.error = Some(
                            match kind {
                                Picker::Folder => "Choose a dedicated local game folder.",
                                Picker::Trial => "Choose the Square Enix trial ZIP.",
                                Picker::Expansion => {
                                    "Choose Setup.exe or a numbered DQXVer installer."
                                }
                            }
                            .into(),
                        );
                        return Task::none();
                    }
                    self.error = None;
                    match kind {
                        Picker::Folder => return self.folder(path),
                        Picker::Trial => self.trial = Some(path),
                        Picker::Expansion => self.expansion = Some(path),
                    }
                }
            }
            _ if self.job.is_some() || self.picking => {}
            M::Screen(next) => {
                self.screen = next;
                if next == Screen::Wizard {
                    self.step = Step::Folder;
                }
            }
            M::Step(step) => {
                self.step = step;
                return operation::snap_to("wizard", scrollable::RelativeOffset::START);
            }
            M::Details => self.details = !self.details,
            M::Edition(value) => self.edition = value,
            M::AutomaticDownload => {
                self.trial = None;
                self.error = None;
            }
            M::Clarity(enabled) if enabled != self.profile().clarity_enabled => {
                self.edit().clarity_enabled = enabled
            }
            M::Provider(kind)
                if self.profile().clarity_enabled
                    && kind != self.profile().translation_provider =>
            {
                self.edit().translation_provider = kind
            }
            _ if self.scanning => {}
            M::Scan => {
                self.error = None;
                return self.scan();
            }
            M::Browse(kind) => {
                self.picking = true;
                return Task::perform(kind.pick(), move |path| M::Picked(kind, path));
            }
            M::DefaultFolder => return self.folder(self.default_folder.clone()),
            M::Start(job) if self.allowed(job) => {
                self.job = Some(job);
                self.notice = None;
                self.error = None;
                let setup = self.clone();
                return Task::perform(worker(move || setup.run(job)), move |result| {
                    M::Done(job, result)
                });
            }
            M::Finish if self.can_finish() => self.screen = Screen::Home,
            _ => {}
        }
        Task::none()
    }

    // Always called in a blocking worker. The core mixes async downloads with
    // synchronous archive processing and waits for interactive installers.
    fn run(&self, job: Job) -> Result<&'static str> {
        let profile = self.profile();
        let prefix = &profile.prefix_dir;
        match job {
            Job::Save => {
                self.config.save_atomic(&self.config_file)?;
                Ok("Configuration saved.")
            }
            Job::Clarity => {
                let manager = ClarityManager::new(AppPaths::resolve()?);
                tokio::runtime::Handle::current()
                    .block_on(manager.install_or_update(prefix, None, None))?;
                Ok("DQXClarity installed. Choose your provider in DQXClarity.")
            }
            Job::Trial | Job::Expansion => {
                let backend = backend(profile)?;
                let coordinator = InstallCoordinator::new(AppPaths::resolve()?);
                let options = InstallLaunchOptions {
                    dxvk_device_filter: profile.dxvk_device_filter.clone(),
                    dri_prime: profile.dri_prime.clone(),
                    use_gamescope: profile.use_gamescope,
                    ..Default::default()
                };
                if job == Job::Trial {
                    InstallCoordinator::check_disk_for_install(prefix, false)?;
                    let download = tokio::runtime::Handle::current().block_on(
                        coordinator.prepare_trial_installer(self.trial.as_deref(), false),
                    )?;
                    coordinator.run_trial_install(
                        backend.as_ref(),
                        &SessionProcessRunner,
                        prefix,
                        &download.installer_exe,
                        &options,
                    )?;
                    Ok("Free trial installed.")
                } else {
                    let exe = self
                        .expansion
                        .as_deref()
                        .ok_or_else(|| CoreError::InvalidInstaller(PathBuf::new()))?;
                    coordinator.run_expansion_install(
                        backend.as_ref(),
                        &SessionProcessRunner,
                        prefix,
                        exe,
                        &options,
                    )?;
                    Ok("Expansion installer finished.")
                }
            }
        }
    }
}

fn backend(profile: &ProfileConfig) -> Result<Box<dyn CompatibilityBackend>> {
    let unavailable = || CoreError::InvalidRuntime("compatibility engine unavailable".into());
    let valid = |file: &Path| file.is_absolute() && file.is_file();
    match profile.backend {
        BackendKind::SystemWine => {
            let wine = match &profile.wine_path {
                Some(path) if valid(path) => SystemWineBackend {
                    wine: path.clone(),
                    mode: WineWow64Mode::Unknown,
                    wine_major: 0,
                },
                Some(_) => return Err(unavailable()),
                None => SystemWineBackend::discover(&OsProcessRunner).ok_or_else(unavailable)?,
            };
            Ok(Box::new(wine))
        }
        BackendKind::UmuProton => {
            let state = RuntimeInstaller::new(AppPaths::resolve()?).state()?;
            let root = |id: &str| {
                state
                    .installed
                    .get(id)
                    .map(|r| &r.root)
                    .ok_or_else(unavailable)
            };
            let umu_run = match state.active_umu_id {
                Some(id) => root(&id)?.join("umu-run"),
                None => find_in_path("umu-run", &[]).ok_or_else(unavailable)?,
            };
            let proton_path = match (&profile.proton_path, state.active_proton_id) {
                (Some(path), _) => path.clone(),
                (None, Some(id)) => root(&id)?.clone(),
                (None, None) => {
                    discover_proton_installations(&[])
                        .into_iter()
                        .next()
                        .ok_or_else(unavailable)?
                        .path
                }
            };
            if !valid(&umu_run) || !valid(&proton_path.join("proton")) {
                return Err(unavailable());
            }
            Ok(Box::new(UmuProtonBackend {
                umu_run,
                proton_path,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dqxpenguin_core::{
        paths::default_dqx_dir,
        runtime::{ProcessOutput, ProcessRunner, SpawnSpec},
    };
    use std::fs;
    use tempfile::{TempDir, tempdir};

    fn fixture() -> (TempDir, AppPaths, Setup) {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let paths = AppPaths::from_roots(dir, dir, dir, dir).unwrap();
        let setup = Setup::load(&paths).unwrap();
        (tmp, paths, setup)
    }

    fn game_files(prefix: &Path) {
        for name in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let path = default_dqx_dir(prefix).join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
    }

    // No process launches, network requests or live prefix access.
    fn fake_check(setup: &Setup) -> Arc<Check> {
        struct NoProcesses;
        impl ProcessRunner for NoProcesses {
            fn run(&self, _: &SpawnSpec) -> Result<ProcessOutput> {
                Ok(ProcessOutput::default())
            }
        }
        let profile = setup.profile();
        let report =
            run_preflight_check(&profile.prefix_dir, profile.backend, None, &NoProcesses).unwrap();
        Arc::new(Check {
            report,
            engine: true,
        })
    }

    #[test]
    fn startup_is_read_only_and_requires_config_and_game_for_home() {
        let (_tmp, paths, s) = fixture();
        assert!(!paths.config_dir.exists());
        assert_eq!(s.screen, Screen::Wizard);
        assert!(!s.profile().clarity_enabled);
        s.run(Job::Save).unwrap();
        assert_eq!(Setup::load(&paths).unwrap().screen, Screen::Wizard);
        game_files(&s.profile().prefix_dir);
        let mut home = Setup::load(&paths).unwrap();
        assert_eq!(home.screen, Screen::Home);
        let _ = home.update(Message::Screen(Screen::Wizard));
        assert_eq!(home.step, Step::Folder);
        assert_eq!(home.edition, Edition::Existing);
        fs::remove_file(paths.config_file()).unwrap();
        assert_eq!(Setup::load(&paths).unwrap().screen, Screen::Wizard);
        assert!(!paths.config_file().exists());
    }

    #[test]
    fn atomic_save_preserves_folder_language_provider_and_other_profiles() {
        let (tmp, paths, mut s) = fixture();
        let folder = tmp.path().join("DQX data");
        let other = s.profile().clone();
        s.config.profiles.insert("second".into(), other.clone());
        let _ = s.update(Message::Picked(Picker::Folder, Some(folder.clone())));
        let _ = s.update(Message::Clarity(true));
        let _ = s.update(Message::Provider(TranslationProviderKind::Ollama));
        assert!(!paths.config_file().exists());
        s.run(Job::Save).unwrap();
        let saved = Setup::load(&paths).unwrap();
        assert_eq!(saved.profile().prefix_dir, folder);
        assert!(saved.profile().clarity_enabled);
        assert_eq!(
            saved.profile().translation_provider,
            TranslationProviderKind::Ollama
        );
        assert_eq!(saved.config.profiles["second"], other);
        assert!(!paths.config_file().with_extension("toml.tmp").exists());
    }

    #[test]
    fn recovered_preferences_require_explicit_save() {
        let (_tmp, paths, s) = fixture();
        s.run(Job::Save).unwrap();
        s.run(Job::Save).unwrap();
        fs::write(paths.config_file(), "broken").unwrap();
        let recovered = Setup::load(&paths).unwrap();
        assert!(!recovered.saved);
        assert!(recovered.notice.is_some());
        assert_eq!(fs::read_to_string(paths.config_file()).unwrap(), "broken");
    }

    #[test]
    fn finish_and_actions_require_applicable_state() {
        let (_tmp, _paths, mut s) = fixture();
        let _ = s.update(Message::Step(Step::Install));
        let _ = s.update(Message::Finish);
        assert_eq!(s.screen, Screen::Wizard);
        assert!(!s.allowed(Job::Trial));
        game_files(&s.profile().prefix_dir);
        let _ = s.update(Message::Scanned(Ok(fake_check(&s))));
        assert!(!s.allowed(Job::Trial));
        assert!(!s.allowed(Job::Clarity));
        assert!(!s.can_finish());
        let _ = s.update(Message::Edition(Edition::Existing));
        assert!(!s.allowed(Job::Expansion));
        let _ = s.update(Message::Picked(
            Picker::Expansion,
            Some(_tmp.path().join("Setup.exe")),
        ));
        assert!(s.allowed(Job::Expansion));
        let _ = s.update(Message::Clarity(true));
        assert!(s.allowed(Job::Clarity));
        let _ = s.update(Message::Start(Job::Save));
        assert!(!s.allowed(Job::Expansion));
        let _ = s.update(Message::Step(Step::Folder));
        assert_eq!(s.step, Step::Install);
        let _ = s.update(Message::Guide(Guide::Config));
        assert_eq!(s.guide, Guide::Config);
        let _ = s.update(Message::Done(Job::Save, Ok("Saved")));
        let _ = s.update(Message::Finish);
        assert_eq!(s.screen, Screen::Home);
    }

    #[test]
    fn changes_clear_stale_detection_and_prevent_accidental_writes() {
        let (tmp, paths, mut s) = fixture();
        game_files(&s.profile().prefix_dir);
        let _ = s.update(Message::Scanned(Ok(fake_check(&s))));
        assert!(s.game());
        let _ = s.update(Message::Picked(Picker::Folder, None));
        assert!(s.game());
        let _ = s.update(Message::Picked(
            Picker::Folder,
            Some(tmp.path().join("new")),
        ));
        assert!(s.scanning && !s.game());
        let _ = s.update(Message::Step(Step::Install));
        assert!(!s.can_finish());
        assert!(!s.allowed(Job::Save));
        assert!(!paths.config_file().exists());
    }

    #[test]
    fn picker_filters_unexpected_and_private_paths_before_use() {
        assert!(Picker::Trial.accepts(Path::new("/downloads/DQXInstaller_ft.zip")));
        assert!(Picker::Expansion.accepts(Path::new("/media/DQXVer7Installer.exe")));
        assert!(!Picker::Expansion.accepts(Path::new("/media/uninstall.exe")));
        assert!(!Picker::Trial.accepts(Path::new("/media/user_settings.ini")));
        assert!(!Picker::Trial.accepts(Path::new("/example/dqxclarity/cache/test.zip")));
        assert!(!Picker::Folder.accepts(Path::new("/")));
        assert!(!Picker::Folder.accepts(Path::new("relative")));
    }

    #[test]
    fn errors_never_display_raw_payloads() {
        let error = CoreError::InvalidInstaller("/tmp/synthetic-secret.exe".into());
        assert_eq!(safe_error(error), "Installer unavailable");
    }

    #[cfg(feature = "tiny-skia")]
    #[test]
    fn software_layout_keeps_navigation_in_both_window_sizes() {
        use iced::{
            Font, Size,
            advanced::{layout::Limits, widget::Tree},
        };
        let (_tmp, _paths, mut s) = fixture();
        s.check = Some(fake_check(&s));
        s.details = true;
        s.edit().clarity_enabled = true;
        let renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, 16.into());
        #[cfg(feature = "wgpu")]
        let renderer = iced::Renderer::Secondary(renderer);
        for size in [Size::new(960., 640.), Size::new(1280., 800.)] {
            for step in [
                Step::Folder,
                Step::Edition,
                Step::Translation,
                Step::Check,
                Step::Install,
            ] {
                s.step = step;
                let mut view = views::wizard::view(&s);
                let mut tree = Tree::new(view.as_widget());
                let layout = view.as_widget_mut().layout(
                    &mut tree,
                    &renderer,
                    &Limits::new(Size::ZERO, size),
                );
                assert_eq!(layout.size(), size);
                let body = &layout.children()[1];
                let footer = body.children().last().unwrap().bounds();
                assert!(footer.height >= 35. && footer.y + footer.height <= size.height);
                assert!(body.children()[1].size().height > 250.);
            }
        }
    }
}
