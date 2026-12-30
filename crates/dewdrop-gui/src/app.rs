use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::theme::UiStyle;
use crate::views::{
    self,
    diagnostics::Preview,
    errors::UserError,
    wizard::{Guide, Step},
};
use dewdrop_core::{
    CoreError, Result,
    banners::{LoadedBanner, fetch_hiroba_banners, open_banner_url},
    clarity::{
        ClarityManager, ClarityUpdateSummary, ClarityUpstreamRelease, ClpkInspection,
        EnglishPackUpdateStatus, evaluate_clarity_updates, fetch_latest_clarity_release,
        inspect_clpk,
    },
    config::{
        AppConfig, BackendKind, LoadOutcome, ProfileConfig, TranslationProviderKind,
        UiHeadingStyle, UiScale, UiTheme, UiWindowFrame,
    },
    diagnostics::{DiagnosticErrorCategory, DiagnosticExportFormat, export_report},
    game::{
        DiscoveredInstall, InstallCoordinator, InstallLaunchOptions, PrefixSelection,
        TrialDownloadResult, detect_dqx_in_prefix, discover_existing_installations,
        resolve_prefix_selection,
    },
    host_env::find_in_path,
    lock::PrefixLock,
    paths::{AppPaths, is_protected_path},
    prefix::{
        self, PrefixManager,
        deps::DiskSpaceStatus,
        snapshot::{self, PrefixSnapshotMeta},
    },
    runtime::{
        OsProcessRunner, ProcessRunner, RuntimeCatalog, RuntimeInstaller, RuntimeState,
        resolve_backend,
    },
    session::{
        GameSessionSupervisor, LaunchMode, PreflightSummary, SessionLaunchOptions,
        SessionProcessRunner, run_preflight_check,
    },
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

impl Screen {
    fn shows_discovery(self) -> bool {
        matches!(self, Self::Wizard | Self::Settings)
    }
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
    Pack,
    Report(DiagnosticExportFormat),
}

impl Picker {
    // Portal filters are only hints. Reject unexpected selections before
    // storing a path, inspecting a folder or passing a file to the core.
    fn accepts(self, path: &Path) -> bool {
        if !path.is_absolute()
            || path.parent().is_none()
            || is_protected_path(path, matches!(self, Self::Report(_)))
        {
            return false;
        }
        match self {
            Self::Folder | Self::Report(_) => true,
            Self::Pack => path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("clpk")),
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
            Self::Pack => {
                dialog
                    .add_filter("Language pack", &["clpk"])
                    .pick_file()
                    .await
            }
            Self::Report(format) => {
                dialog
                    .set_file_name(match format {
                        DiagnosticExportFormat::Text => "dewdrop-report.txt",
                        DiagnosticExportFormat::Json => "dewdrop-report.json",
                    })
                    .save_file()
                    .await
            }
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
    UpdateEnglishPack,
    SyncEnglishMods,
    Launch(LaunchMode),
    Runtime(usize),
    Rollback,
    Snapshot,
    Restore(usize),
    ClearCaches,
    Delete,
    Preview,
    Export,
    Inspect,
}

impl Job {
    pub fn activity(self) -> &'static str {
        match self {
            Self::Save => "Saving preferences…",
            Self::Launch(LaunchMode::UpdateOnly) => "Updating via DQXBoot…",
            Self::Launch(LaunchMode::ConfigUtility) => "Running DQXConfig…",
            Self::Launch(_) => "Game session in progress…",
            Self::Runtime(_) => "Installing or activating the selected release…",
            Self::Rollback => "Switching Proton versions…",
            Self::Snapshot => "Saving metadata…",
            Self::Restore(_) => "Restoring metadata…",
            Self::ClearCaches => "Clearing runtime caches…",
            Self::Delete => "Removing the managed game folder…",
            Self::Preview => "Collecting diagnostics…",
            Self::Export => "Saving report…",
            Self::Inspect => "Inspecting language pack…",
            Self::Trial => "Preparing or running the trial installer…",
            Self::Expansion => "Running the expansion installer…",
            Self::Clarity => "Installing or updating DQXClarity…",
            Self::UpdateEnglishPack => "Updating English language pack and Game/mods…",
            Self::SyncEnglishMods => "Refreshing English menu files in Game/mods…",
        }
    }
}

type Outcome<T> = std::result::Result<T, Arc<UserError>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProviderFilter {
    #[default]
    Recommended,
    Free,
    Local,
    Paid,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTopic {
    EasyPlay,
    ClaritySafety,
    PostUpdateRecovery,
    SimultaneousLaunch,
    EnglishMenus,
    LanguagePackPlugins(Option<usize>),
    SelfUpdate,
    Gamescope,
    GpuSelection,
    ProtonTroubleshooting,
    MetadataSnapshots,
    SystemChecks,
}

impl HelpTopic {
    pub fn content(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::EasyPlay => (
                "What is Easy Play (かんたんプレイ)?",
                &[
                    "Easy Play is Square Enix's quick-start mode that lets you play without creating a Square Enix account. Those characters are saved only inside this folder on your PC, not on Square Enix's servers.",
                    "If you already sign in with a Square Enix account, your characters live safely on Square Enix's servers — local files in this folder are just settings and screenshots.",
                    "To protect an Easy Play character before deleting this folder, launch the game into your Easy Play session and link/register it to a Square Enix account in the launcher or Adventurer's Plaza — or back up Documents/My Games/DRAGON QUEST X inside this folder.",
                ],
            ),
            Self::PostUpdateRecovery => (
                "After a Dragon Quest X update",
                &[
                    "With English enabled, Dewdrop automatically checks for DQXClarity and English pack updates.",
                    "Click Update English Pack to download the pack and refresh existing English menus in Game/mods in one step.",
                    "If Square Enix just patched the game, the community pack may need time to catch up. Click Refresh Status later.",
                ],
            ),
            Self::ClaritySafety => (
                "About DQXClarity & account safety",
                &[
                    "DQXClarity is an optional community translation tool not endorsed by Square Enix. You can always play the official Japanese client separately.",
                    "DQXClarity stores DirectLogin passwords and paid API keys in plaintext in its own user_settings.ini. Sign in through the official Square Enix launcher (SimultaneousLaunch) so your password is never stored there.",
                    "Dewdrop installs DQXClarity inside its own subfolder and never reads or copies its settings or cookies.",
                ],
            ),
            Self::SimultaneousLaunch => (
                "How to auto-launch Dragon Quest X from DQXClarity",
                &[
                    "Fresh installs done through Dewdrop already enable auto-launch (\"Launch DQX Launcher with dqxclarity\").",
                    "1. To configure or change it manually, click Open DQXClarity Settings on Home.",
                    "2. Open Game → Install Configuration and confirm DQX Folder Path points to your DRAGON QUEST X folder (this unlocks the Launch sub-tab).",
                    "3. Open Game → Launch and check \"Launch DQX Launcher with dqxclarity\" (avoid DirectLogin if you do not want passwords stored in plaintext in user_settings.ini).",
                    "4. Click Run once to save, then turn on Skip DQXClarity settings on launch in Dewdrop and save settings.",
                ],
            ),
            Self::EnglishMenus => (
                "Setting up English menus, UI, and items",
                &[
                    "DQXClarity translates the game in two parts: live dialogue comes from your translation service, while static menus, UI, items, skills, and quests come from en.clpk unpacked into Game/mods by DragonHook (version.dll).",
                    "Fresh installs from Dewdrop download en.clpk and pre-enable it automatically — click Open DQXClarity Settings → Game → Add DragonHook once to install version.dll and unpack en.clpk together.",
                    "If you already had a DQXClarity user_settings.ini before upgrading Dewdrop, Dewdrop left it untouched: open DQXClarity → Language, click Download next to English if needed, and check the checkbox to its left so it unpacks into Game/mods.",
                    "Click Refresh Status in Dewdrop to check for menu files, then relaunch the game.",
                ],
            ),
            Self::LanguagePackPlugins(_) => (
                "Why does this pack mention executable plugins?",
                &[
                    "A .clpk pack can bundle small Windows DLL helpers (such as textfix.dll or textscroll.dll) alongside translated text to fix formatting and scrolling.",
                    "Only install language packs from sources you trust.",
                ],
            ),
            Self::SelfUpdate => (
                "Why did the updater close?",
                &[
                    "Square Enix's DQXBoot normally downloads a launcher update, closes itself, and expects to be reopened once more to finish downloading game patches.",
                ],
            ),
            Self::Gamescope => (
                "What is Gamescope (1280 × 800)?",
                &[
                    "Gamescope runs the game inside a nested 1280 × 800 window that keeps scaling and focus predictable on Steam Deck Game Mode and tiling desktops.",
                    "On a regular desktop monitor you can turn Gamescope off to use native window resolutions or troubleshoot display issues.",
                ],
            ),
            Self::GpuSelection => (
                "Choosing a graphics card on dual-GPU PCs",
                &[
                    "If your PC has both integrated graphics and a dedicated card, click your dedicated GPU chip above to set DRI_PRIME so Linux routes the game to the faster card.",
                    "DXVK device filter narrows DirectX-to-Vulkan selection by matching part of the GPU name (for example, 9070). Leave both blank to use the system default.",
                ],
            ),
            Self::ProtonTroubleshooting => (
                "When to use these troubleshooting switches",
                &[
                    "Disable Xalia turns off Proton's controller helper overlay if a controller or launcher window hangs on startup.",
                    "Enable Proton logs writes a detailed compatibility log on your computer for debugging — keep those logs private because they can include local paths.",
                    "Use WineD3D switches rendering to OpenGL until Dewdrop closes. It is slower than Vulkan and meant only for diagnosing graphics issues.",
                ],
            ),
            Self::MetadataSnapshots => (
                "What metadata snapshots include",
                &[
                    "Snapshots back up only Windows registry files and compatibility metadata inside this game folder. They are small and fast to restore.",
                    "They do NOT include game installation files or Easy Play character saves. Take one before switching compatibility engine versions.",
                ],
            ),
            Self::SystemChecks => (
                "Understanding system compatibility checks",
                &[
                    "Japanese Text Support checks for the ja_JP.UTF-8 locale so Japanese filenames and system windows display cleanly.",
                    "Cutscene Video Support checks system GStreamer libraries. Missing system components do not always block playback because Proton often bundles its own video support.",
                    "Multiple Graphics Cards means both an integrated and dedicated GPU were found — you can choose which card to use in Settings.",
                ],
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Loaded(Outcome<Box<Setup>>),
    Retry,
    Screen(Screen),
    Step(Step),
    Guide(Guide),
    Details,
    Dismiss,
    ToggleGuide,
    ToggleHelp(HelpTopic),
    ProviderFilter(ProviderFilter),
    BannersLoaded(Vec<LoadedBanner>),
    ClarityReleaseChecked(Option<ClarityUpstreamRelease>),
    DismissPostUpdate,
    BannerPrev,
    BannerNext,
    BannerAutoNext,
    BannerOpen,
    ToggleBanners,
    Escape,
    ActivityTick,
    Theme(UiTheme),
    WindowFrame(UiWindowFrame),
    HeadingStyle(UiHeadingStyle),
    Scale(UiScale),
    ScaleUp,
    ScaleDown,
    ScaleReset,
    TogglePixelFont,
    ToggleHeadingsOnly,
    Autorun,
    Advanced,
    Backend(BackendKind),
    Gamescope,
    Xalia,
    ProtonLog,
    WineD3d,
    Dxvk(String),
    Prime(String),
    ManagedProton,
    ArmRestore(Option<usize>),
    AcceptLoss,
    ArmDelete,
    Format(DiagnosticExportFormat),
    Previewed(Outcome<Arc<Preview>>),
    Inspected(Outcome<Arc<ClpkInspection>>),
    Browse(Picker),
    Picked(Picker, Option<PathBuf>),
    SelectDiscovered(PathBuf),
    DefaultFolder,
    Edition(Edition),
    AutomaticDownload,
    Clarity(bool),
    Provider(TranslationProviderKind),
    Scan,
    Scanned(Outcome<Arc<Check>>),
    OfficialOnly(OfficialStatus, Arc<UserError>),
    Start(Job),
    Done(Job, Outcome<&'static str>),
    Finish,
}

#[derive(Debug, Clone)]
pub struct OfficialStatus {
    pub easy_play: bool,
    gamescope: bool,
}

#[derive(Debug)]
pub struct Check {
    pub report: PreflightSummary,
    pub engine: bool,
    pub runtime: Outcome<RuntimeState>,
    pub snapshots: Outcome<Vec<PrefixSnapshotMeta>>,
    // None means discovery has not run. An empty search is still cacheable.
    pub discovered: Option<Vec<DiscoveredInstall>>,
    pub prefix_exists: bool,
}

#[derive(Debug, Clone)]
pub struct BannerSlide {
    pub title: String,
    pub link_url: String,
    pub handle: iced::widget::image::Handle,
}

#[derive(Debug, Clone)]
pub struct Setup {
    config: AppConfig,
    pub paths: Arc<AppPaths>,
    default_folder: PathBuf,
    pub saved: bool,
    pub screen: Screen,
    pub step: Step,
    pub edition: Edition,
    pub trial: Option<PathBuf>,
    pub expansion: Option<PathBuf>,
    pub details: bool,
    pub advanced: bool,
    pub show_guide: bool,
    pub use_wined3d: bool,
    pub restore: Option<usize>,
    pub accept_loss: bool,
    pub armed: bool,
    pub relaunch: bool,
    pub upstream_clarity: Option<ClarityUpstreamRelease>,
    pub checking_updates: bool,
    pub pre_launch_game_version: Option<String>,
    pub game_just_updated: Option<(String, String)>,
    pub format: DiagnosticExportFormat,
    pub preview: Option<Arc<Preview>>,
    pub pack: Option<Arc<ClpkInspection>>,
    pub guide: Guide,
    pub check: Option<Arc<Check>>,
    pub official_only: Option<OfficialStatus>,
    pub standalone_hint: Option<PathBuf>,
    pub picked_matches: Vec<DiscoveredInstall>,
    pub expanded_help: Option<HelpTopic>,
    pub provider_filter: ProviderFilter,
    pub banners: Vec<BannerSlide>,
    pub banner_index: usize,
    pub banners_loading: bool,
    banner_pause_ticks: u8,
    pub activity_frame: u8,
    pub scanning: bool,
    pub picking: bool,
    pub job: Option<Job>,
    pub notice: Option<&'static str>,
    pub error: Option<String>,
}

fn safe_error(error: CoreError) -> Arc<UserError> {
    Arc::new(UserError::from_core_error(&error))
}

// Core managers take ownership. Keep every job on the same XDG roots as startup.
fn owned_paths(paths: &AppPaths) -> AppPaths {
    AppPaths {
        config_dir: paths.config_dir.clone(),
        data_dir: paths.data_dir.clone(),
        cache_dir: paths.cache_dir.clone(),
        state_dir: paths.state_dir.clone(),
    }
}

async fn worker<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Outcome<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| safe_error(CoreError::InvalidLaunch("background task stopped")))?
        .map_err(safe_error)
}

async fn fetch_clarity_release_quiet() -> Option<ClarityUpstreamRelease> {
    fetch_latest_clarity_release().await.ok()
}

async fn fetch_banners_quiet() -> Vec<LoadedBanner> {
    fetch_hiroba_banners().await.unwrap_or_default()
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
                    let scan = setup.scan();
                    let banners = if setup.profile().show_banners {
                        setup.banners_loading = true;
                        Task::perform(fetch_banners_quiet(), Message::BannersLoaded)
                    } else {
                        Task::none()
                    };
                    let updates = setup.check_clarity_updates();
                    *self = Self::Ready(setup);
                    Task::batch([scan, banners, updates])
                }
                Err(e) => {
                    *self = Self::Failed(e.message());
                    Task::none()
                }
            },
            msg => match self {
                Self::Ready(setup) => setup.update(msg),
                _ => Task::none(),
            },
        }
    }

    pub fn theme(&self) -> iced::Theme {
        match self {
            Self::Ready(setup) => setup.style(),
            Self::Loading | Self::Failed(_) => UiStyle::default(),
        }
        .iced_theme()
    }

    pub fn scale_factor(&self) -> f32 {
        match self {
            Self::Ready(setup) => setup.profile().ui_scale.factor(),
            Self::Loading | Self::Failed(_) => UiScale::Normal.factor(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        views::view(self)
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        let mut subs = Vec::new();
        if let Self::Ready(setup) = self {
            subs.push(iced::event::listen_with(|event, status, _window| {
                if status != iced::event::Status::Ignored {
                    return None;
                }
                let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key, modifiers, ..
                }) = event
                else {
                    return None;
                };
                if matches!(
                    key,
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
                ) {
                    return Some(Message::Escape);
                }
                if modifiers.command() {
                    return match key.as_ref() {
                        iced::keyboard::Key::Character("=" | "+") => Some(Message::ScaleUp),
                        iced::keyboard::Key::Character("-" | "_") => Some(Message::ScaleDown),
                        iced::keyboard::Key::Character("0") => Some(Message::ScaleReset),
                        _ => None,
                    };
                }
                None
            }));
            if setup.screen == Screen::Home
                && setup.profile().show_banners
                && setup.banners.len() > 1
            {
                subs.push(
                    iced::time::every(std::time::Duration::from_secs(8))
                        .map(|_| Message::BannerAutoNext),
                );
            }
            if setup.job.is_some() || setup.scanning {
                subs.push(
                    iced::time::every(std::time::Duration::from_millis(240))
                        .map(|_| Message::ActivityTick),
                );
            }
        }
        iced::Subscription::batch(subs)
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
            paths: Arc::new(owned_paths(paths)),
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
            advanced: false,
            show_guide: false,
            use_wined3d: false,
            restore: None,
            accept_loss: false,
            armed: false,
            relaunch: false,
            upstream_clarity: None,
            checking_updates: false,
            pre_launch_game_version: None,
            game_just_updated: None,
            format: DiagnosticExportFormat::Text,
            preview: None,
            pack: None,
            guide: Guide::Installer,
            check: None,
            official_only: None,
            standalone_hint: None,
            picked_matches: Vec::new(),
            expanded_help: None,
            provider_filter: ProviderFilter::Recommended,
            banners: Vec::new(),
            banner_index: 0,
            banners_loading: false,
            banner_pause_ticks: 0,
            activity_frame: 0,
            scanning: false,
            picking: false,
            job: None,
            notice,
            error: None,
        })
    }

    pub fn name(&self) -> &str {
        &self.config.active_profile
    }

    pub fn managed(&self) -> bool {
        self.profile().prefix_dir == self.default_folder
    }

    pub fn profile(&self) -> &ProfileConfig {
        &self.config.profiles[&self.config.active_profile]
    }

    pub fn style(&self) -> UiStyle {
        UiStyle::from_profile(self.profile())
    }

    fn edit(&mut self) -> &mut ProfileConfig {
        self.saved = false;
        self.preview = None;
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

    pub fn ready(&self, english: bool) -> bool {
        if let Some(status) = &self.official_only {
            return !english && (!self.profile().use_gamescope || status.gamescope);
        }
        self.check.as_ref().is_some_and(|c| {
            c.engine
                && c.report.game.is_some()
                && (!self.profile().use_gamescope || c.report.dependencies.gamescope.is_some())
                && if english {
                    self.profile().clarity_enabled && c.report.ready_for_english_play
                } else {
                    c.report.ready_for_japanese_play
                }
        })
    }

    pub fn can_arm(&self) -> bool {
        self.screen == Screen::Uninstall
            && !self.busy()
            && self.managed()
            && self.check.as_ref().is_some_and(|c| {
                c.prefix_exists
                    && c.report.prefix_dir == self.profile().prefix_dir
                    && (c.report.easy_play.is_none() || self.accept_loss)
            })
    }

    pub fn allowed(&self, job: Job) -> bool {
        if self.busy() {
            return false;
        }
        let setup = self.screen == Screen::Wizard && self.step == Step::Install;
        let home = self.screen == Screen::Home;
        let advanced = self.screen == Screen::Settings && self.advanced;
        let check = self.check.as_deref();
        let prefix = advanced && check.is_some_and(|c| c.prefix_exists);
        match job {
            Job::Save => (setup || self.screen != Screen::Wizard) && !self.saved,
            Job::Trial => {
                setup
                    && self.edition == Edition::Trial
                    && !self.game()
                    && check.is_some_and(|c| {
                        c.engine
                            && c.report.dependencies.disk_status != DiskSpaceStatus::Insufficient
                    })
            }
            Job::Expansion => {
                ((setup && self.edition == Edition::Existing) || home)
                    && self.game()
                    && self.expansion.is_some()
                    && check.is_some_and(|c| c.engine)
            }
            Job::Clarity => (setup || home) && self.profile().clarity_enabled && self.game(),
            Job::UpdateEnglishPack => home && self.profile().clarity_enabled && self.ready(true),
            Job::SyncEnglishMods => {
                home && self.profile().clarity_enabled
                    && self.ready(true)
                    && check.is_some_and(|c| {
                        let status = &c.report.clarity;
                        status.only_english_pack_present
                            && status.dragonhook.as_ref().is_some_and(|h| h.installed)
                            && status.game_mods_populated
                    })
            }
            Job::Launch(mode) => {
                home && self.ready(matches!(mode, LaunchMode::EnglishClarity { .. }))
            }
            Job::Runtime(i) => {
                advanced
                    && RuntimeCatalog::builtin().releases.get(i).is_some()
                    && check.is_some_and(|c| c.runtime.is_ok())
            }
            Job::Rollback => {
                advanced
                    && check.is_some_and(|c| {
                        c.runtime
                            .as_ref()
                            .is_ok_and(|r| r.previous_proton_id.is_some())
                    })
            }
            Job::Snapshot | Job::ClearCaches => prefix,
            Job::Restore(i) => {
                prefix
                    && self.restore == Some(i)
                    && check.is_some_and(|c| c.snapshots.as_ref().is_ok_and(|list| i < list.len()))
            }
            Job::Delete => self.armed && self.can_arm(),
            Job::Preview => self.screen == Screen::Diagnostics,
            Job::Export => self.screen == Screen::Diagnostics && self.preview.is_some(),
            Job::Inspect => home,
        }
    }

    pub fn start(&self, job: Job) -> Option<Message> {
        self.allowed(job).then_some(Message::Start(job))
    }

    fn disarm(&mut self) {
        self.restore = None;
        self.accept_loss = false;
        self.armed = false;
        self.expanded_help = None;
    }

    pub fn can_finish(&self) -> bool {
        self.step == Step::Install && self.saved && self.game() && !self.busy()
    }

    pub fn can_return_home(&self) -> bool {
        self.saved && self.game() && !self.busy()
    }

    pub fn clarity_updates(&self) -> Option<ClarityUpdateSummary> {
        Some(evaluate_clarity_updates(
            &self.check.as_ref()?.report.clarity,
            self.upstream_clarity.as_ref()?,
        ))
    }

    fn check_clarity_updates(&mut self) -> Task<Message> {
        self.checking_updates = self.profile().clarity_enabled;
        if !self.checking_updates {
            return Task::none();
        }
        Task::perform(
            fetch_clarity_release_quiet(),
            Message::ClarityReleaseChecked,
        )
    }

    fn scan(&mut self) -> Task<Message> {
        self.disarm();
        self.scanning = true;
        // Retain the previous discovery results in the worker while invalidating readiness.
        let setup = self.clone();
        self.check = None;
        self.official_only = None;
        Task::perform(
            worker(move || setup.inspect(&OsProcessRunner, discover_existing_installations)),
            |result| result.unwrap_or_else(|e| Message::Scanned(Err(e))),
        )
    }

    fn inspect(
        &self,
        runner: &dyn ProcessRunner,
        discover: impl FnOnce(&AppPaths) -> Vec<DiscoveredInstall>,
    ) -> Result<Message> {
        let profile = self.profile();
        let prefix = &profile.prefix_dir;
        let runtime = RuntimeInstaller::new(owned_paths(&self.paths))
            .state()
            .map_err(safe_error);
        let state = match profile.backend {
            BackendKind::UmuProton => runtime.as_ref().ok(),
            BackendKind::SystemWine => None,
        };
        let engine = resolve_backend(profile, state, runner).is_ok();
        let mut report =
            match run_preflight_check(prefix, profile.backend, Some(self.name().into()), runner) {
                Ok(report) => report,
                // Damaged Clarity metadata can stop preflight before it checks DQX.
                // Independently verify the official client. Never enable maintenance here.
                Err(error)
                    if engine
                        && Picker::Folder.accepts(prefix)
                        && !prefix.is_symlink()
                        && prefix.is_dir()
                        && prefix
                            .canonicalize()
                            .is_ok_and(|p| !is_protected_path(&p, false))
                        && detect_dqx_in_prefix(prefix)?.is_some() =>
                {
                    let status = OfficialStatus {
                        easy_play: prefix::detect_easy_play_data(prefix)?.is_some(),
                        gamescope: find_in_path("gamescope", &[]).is_some(),
                    };
                    return Ok(Message::OfficialOnly(status, safe_error(error)));
                }
                Err(error) => return Err(error),
            };
        // Host discovery alone misses managed runtimes and profile overrides.
        report.ready_for_japanese_play = engine && report.game.is_some();
        report.ready_for_english_play = report.ready_for_japanese_play && report.clarity.installed;
        Ok(Message::Scanned(Ok(Arc::new(Check {
            report,
            engine,
            runtime,
            snapshots: snapshot::list_snapshots(&self.paths, self.name()).map_err(safe_error),
            discovered: if self.screen.shows_discovery() {
                Some(discover(&self.paths))
            } else {
                self.check.as_ref().and_then(|c| c.discovered.clone())
            },
            prefix_exists: prefix.is_dir() && !prefix.is_symlink(),
        }))))
    }

    fn set_prefix_path(&mut self, path: PathBuf) {
        if path != self.profile().prefix_dir {
            let profile = self.edit();
            profile.prefix_dir = path;
            profile.game_dir = None;
            profile.clarity_autorun = false;
            self.expansion = None;
            self.pack = None;
            self.relaunch = false;
            self.pre_launch_game_version = None;
            self.game_just_updated = None;
        }
    }

    fn folder(&mut self, path: PathBuf) -> Task<Message> {
        self.standalone_hint = None;
        self.picked_matches.clear();
        self.error = None;
        let selection = resolve_prefix_selection(&path)
            .unwrap_or_else(|_| PrefixSelection::Unresolved(path.components().collect()));
        match selection {
            PrefixSelection::Prefix {
                prefix_dir,
                auto_adjusted,
            } => {
                self.set_prefix_path(prefix_dir);
                if auto_adjusted {
                    self.notice = Some("Located the enclosing game prefix folder automatically.");
                }
            }
            PrefixSelection::MultiplePrefixes(matches) => {
                self.set_prefix_path(path.components().collect());
                self.picked_matches = matches;
                self.notice =
                    Some("Multiple installations found inside this folder — pick one below.");
            }
            PrefixSelection::StandaloneGame(install) => {
                self.set_prefix_path(path.components().collect());
                self.standalone_hint = Some(install.root_dir);
                self.notice =
                    Some("Found Dragon Quest X game files, but outside a compatibility folder.");
            }
            PrefixSelection::Unresolved(norm) => {
                self.set_prefix_path(norm);
            }
        }
        self.scan()
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        use Message as M;
        match msg {
            M::Guide(tab) => self.guide = tab,
            M::ToggleGuide => self.show_guide = !self.show_guide,
            M::ToggleHelp(topic) => {
                self.expanded_help = (self.expanded_help != Some(topic)).then_some(topic);
            }
            M::ProviderFilter(filter) => self.provider_filter = filter,
            M::ClarityReleaseChecked(release) => {
                self.checking_updates = false;
                if release.is_some() {
                    self.upstream_clarity = release;
                }
            }
            M::DismissPostUpdate => {
                self.game_just_updated = None;
                self.relaunch = false;
            }
            M::BannersLoaded(items) => {
                self.banners_loading = false;
                self.banners = items
                    .into_iter()
                    .map(|b| BannerSlide {
                        title: b.title,
                        link_url: b.link_url,
                        handle: iced::widget::image::Handle::from_bytes(b.image_bytes),
                    })
                    .collect();
                self.banner_index = 0;
            }
            M::BannerNext if !self.banners.is_empty() => {
                self.banner_index = (self.banner_index + 1) % self.banners.len();
                self.banner_pause_ticks = 2;
            }
            M::BannerPrev if !self.banners.is_empty() => {
                self.banner_index =
                    (self.banner_index + self.banners.len() - 1) % self.banners.len();
                self.banner_pause_ticks = 2;
            }
            M::BannerAutoNext if !self.banners.is_empty() => {
                if self.banner_pause_ticks > 0 {
                    self.banner_pause_ticks -= 1;
                } else {
                    self.banner_index = (self.banner_index + 1) % self.banners.len();
                }
            }
            M::ActivityTick => {
                self.activity_frame = (self.activity_frame + 1) % 3;
            }
            M::Escape => {
                if self.expanded_help.is_some() {
                    self.expanded_help = None;
                } else if self.armed {
                    self.armed = false;
                } else if self.restore.is_some() {
                    self.restore = None;
                } else if self.error.is_some() || self.notice.is_some() {
                    self.error = None;
                    self.notice = None;
                } else if self.show_guide && self.screen == Screen::Home {
                    self.show_guide = false;
                }
            }
            M::BannerOpen => {
                if let Some(slide) = self.banners.get(self.banner_index) {
                    let url = slide.link_url.clone();
                    return Task::future(async move {
                        let _ = tokio::task::spawn_blocking(move || open_banner_url(&url)).await;
                    })
                    .discard();
                }
            }
            M::Dismiss => {
                self.error = None;
                self.notice = None;
            }
            M::Previewed(result) if self.job == Some(Job::Preview) => {
                self.job = None;
                match result {
                    Ok(preview) => self.preview = Some(preview),
                    Err(e) => self.error = Some(e.message()),
                }
            }
            M::Inspected(result) if self.job == Some(Job::Inspect) => {
                self.job = None;
                match result {
                    Ok(pack) => self.pack = Some(pack),
                    Err(e) => self.error = Some(e.message()),
                }
            }
            M::OfficialOnly(status, error) if self.job.is_none() => {
                self.scanning = false;
                self.check = None;
                self.official_only = Some(status);
                self.error = Some(error.message());
            }
            M::Scanned(result) if self.job.is_none() => {
                self.disarm();
                self.scanning = false;
                match result {
                    Ok(check) => {
                        if let Some(before) = self.pre_launch_game_version.take()
                            && let Some(after) = check
                                .report
                                .game
                                .as_ref()
                                .and_then(|g| g.game_version.clone())
                            && after != before
                        {
                            self.game_just_updated = Some((before, after));
                            self.relaunch = false;
                        }
                        if self.step == Step::Folder {
                            self.edition = if check.report.game.is_some() {
                                Edition::Existing
                            } else {
                                Edition::Trial
                            };
                        }
                        // Navigation may have changed screens during a Home scan.
                        if self.screen.shows_discovery() && check.discovered.is_none() {
                            return self.scan();
                        }
                        self.check = Some(check);
                    }
                    Err(e) => self.error = Some(e.message()),
                }
            }
            M::Done(job, result) if self.job == Some(job) => {
                self.job = None;
                match result {
                    Ok(note) => {
                        self.notice = (!matches!(job, Job::Launch(_))).then_some(note);
                        if job == Job::Save {
                            self.saved = true;
                        }
                    }
                    Err(e)
                        if job == Job::Export
                            && matches!(
                                e.category,
                                DiagnosticErrorCategory::Storage
                                    | DiagnosticErrorCategory::Configuration
                            ) =>
                    {
                        self.error = Some("Report could not be saved. Choose a writable folder and a regular file outside protected locations. Symbolic links are blocked.".into());
                    }
                    Err(e) => self.error = Some(e.message()),
                }
                if let Job::Launch(mode) = job {
                    self.relaunch = mode == LaunchMode::UpdateOnly;
                }
                if matches!(
                    job,
                    Job::Launch(_) | Job::Clarity | Job::UpdateEnglishPack | Job::SyncEnglishMods
                ) {
                    return Task::batch([self.scan(), self.check_clarity_updates()]);
                }
                if !matches!(job, Job::Save | Job::Export) {
                    return self.scan();
                }
            }
            _ if self.job.is_some() => {}
            M::Picked(kind, path) if !self.scanning => {
                self.picking = false;
                if let Some(path) = path {
                    if !kind.accepts(&path) {
                        self.error = Some(
                            match kind {
                                Picker::Pack => "Choose a local .clpk language pack.",
                                Picker::Report(_) => {
                                    "Choose a regular report file outside protected folders."
                                }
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
                        Picker::Expansion => {
                            self.expansion = Some(path);
                            if self.screen == Screen::Home {
                                return self.update(M::Start(Job::Expansion));
                            }
                        }
                        Picker::Pack if self.allowed(Job::Inspect) => {
                            self.job = Some(Job::Inspect);
                            self.pack = None;
                            return Task::perform(
                                worker(move || inspect_clpk(&path).map(Arc::new)),
                                M::Inspected,
                            );
                        }
                        Picker::Report(format)
                            if self.allowed(Job::Export) && self.format == format =>
                        {
                            let preview =
                                self.preview.clone().expect("preview required for export");
                            self.job = Some(Job::Export);
                            return Task::perform(
                                worker(move || {
                                    export_report(&preview.report, &path, format, true)?;
                                    Ok("Report saved.")
                                }),
                                |result| M::Done(Job::Export, result),
                            );
                        }
                        _ => {}
                    }
                }
            }
            _ if self.picking => {}
            M::Screen(next) => {
                self.disarm();
                self.screen = next;
                self.notice = None;
                if next == Screen::Wizard {
                    self.step = Step::Folder;
                }
                let scroll = operation::snap_to("page", scrollable::RelativeOffset::START);
                if next.shows_discovery()
                    && !self.scanning
                    && self.check.as_ref().is_none_or(|c| c.discovered.is_none())
                {
                    return Task::batch([scroll, self.scan()]);
                }
                return scroll;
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
                let profile = self.edit();
                profile.clarity_enabled = enabled;
                if !enabled {
                    profile.clarity_autorun = false;
                    self.checking_updates = false;
                    self.game_just_updated = None;
                } else {
                    if profile.translation_provider == TranslationProviderKind::None {
                        profile.translation_provider = TranslationProviderKind::GoogleFree;
                    }
                    if self.upstream_clarity.is_none() && !self.checking_updates {
                        return self.check_clarity_updates();
                    }
                }
            }
            M::Theme(theme) if theme != self.profile().ui_theme => self.edit().ui_theme = theme,
            M::WindowFrame(frame) if frame != self.profile().ui_frame => {
                self.edit().ui_frame = frame
            }
            M::Scale(scale) if scale != self.profile().ui_scale => self.edit().ui_scale = scale,
            M::ScaleUp => {
                let next = self.profile().ui_scale.step_up();
                if next != self.profile().ui_scale {
                    self.edit().ui_scale = next;
                }
            }
            M::ScaleDown => {
                let next = self.profile().ui_scale.step_down();
                if next != self.profile().ui_scale {
                    self.edit().ui_scale = next;
                }
            }
            M::ScaleReset if self.profile().ui_scale != UiScale::Normal => {
                self.edit().ui_scale = UiScale::Normal;
            }
            M::HeadingStyle(style)
                if self.profile().ui_pixel_font || style != self.profile().ui_headings =>
            {
                let profile = self.edit();
                profile.ui_pixel_font = false;
                profile.ui_headings = style;
            }
            M::TogglePixelFont => self.edit().ui_pixel_font = !self.profile().ui_pixel_font,
            M::ToggleHeadingsOnly => {
                let profile = self.edit();
                if !profile.ui_pixel_font && profile.ui_headings != UiHeadingStyle::ModernSans {
                    profile.ui_pixel_font = true;
                } else {
                    profile.ui_pixel_font = false;
                    if profile.ui_headings == UiHeadingStyle::ModernSans {
                        profile.ui_headings = UiHeadingStyle::DotGothic;
                    }
                }
            }
            M::ToggleBanners => {
                let enabled = !self.profile().show_banners;
                self.edit().show_banners = enabled;
                if enabled && self.banners.is_empty() && !self.banners_loading {
                    self.banners_loading = true;
                    return Task::perform(fetch_banners_quiet(), Message::BannersLoaded);
                }
            }
            M::Provider(kind)
                if self.profile().clarity_enabled
                    && kind != self.profile().translation_provider =>
            {
                self.edit().translation_provider = kind
            }
            _ if self.scanning => {}
            M::AcceptLoss
                if self.screen == Screen::Uninstall
                    && self.managed()
                    && self
                        .check
                        .as_ref()
                        .is_some_and(|c| c.report.easy_play.is_some()) =>
            {
                self.accept_loss = !self.accept_loss;
                self.armed = false;
            }
            M::ArmDelete if self.can_arm() => self.armed = !self.armed,
            M::ArmRestore(index) if self.screen == Screen::Settings && self.advanced => {
                self.restore = index
            }
            M::Format(format) => {
                self.format = format;
                self.notice = None;
            }
            M::Autorun => self.edit().clarity_autorun = !self.profile().clarity_autorun,
            M::Advanced => {
                self.advanced = !self.advanced;
                self.restore = None;
            }
            M::Backend(kind) if kind != self.profile().backend => {
                self.edit().backend = kind;
                return self.scan();
            }
            M::ManagedProton => {
                self.edit().proton_path = None;
                return self.scan();
            }
            M::Gamescope => self.edit().use_gamescope = !self.profile().use_gamescope,
            M::Xalia => self.edit().disable_xalia = !self.profile().disable_xalia,
            M::ProtonLog => self.edit().enable_proton_log = !self.profile().enable_proton_log,
            M::WineD3d => self.use_wined3d = !self.use_wined3d,
            M::Dxvk(value) => self.edit().dxvk_device_filter = (!value.is_empty()).then_some(value),
            M::Prime(value) => self.edit().dri_prime = (!value.is_empty()).then_some(value),
            M::Scan => {
                self.error = None;
                return Task::batch([self.scan(), self.check_clarity_updates()]);
            }
            M::Browse(kind) => {
                self.notice = None;
                self.picking = true;
                return Task::perform(kind.pick(), move |path| M::Picked(kind, path));
            }
            M::DefaultFolder => return self.folder(self.default_folder.clone()),
            M::SelectDiscovered(path) => {
                self.standalone_hint = None;
                self.picked_matches.clear();
                self.error = None;
                self.set_prefix_path(path);
                return self.scan();
            }
            M::Start(Job::Inspect | Job::Export) => {}
            M::Start(job) if self.allowed(job) => {
                if matches!(job, Job::Launch(_)) {
                    self.pre_launch_game_version = self
                        .check
                        .as_ref()
                        .and_then(|c| c.report.game.as_ref())
                        .and_then(|g| g.game_version.clone());
                    self.game_just_updated = None;
                }
                let setup = self.clone();
                self.disarm();
                self.job = Some(job);
                self.notice = None;
                self.error = None;
                if job != Job::Save {
                    self.preview = None;
                }
                if job == Job::Preview {
                    return Task::perform(
                        worker(move || {
                            let state = RuntimeInstaller::new(owned_paths(&setup.paths)).state()?;
                            Preview::collect(setup.profile(), &state, &OsProcessRunner)
                                .map(Arc::new)
                        }),
                        M::Previewed,
                    );
                }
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
        let installer = || RuntimeInstaller::new(owned_paths(&self.paths));
        let engine = || match profile.backend {
            BackendKind::SystemWine => resolve_backend(profile, None, &OsProcessRunner),
            BackendKind::UmuProton => {
                resolve_backend(profile, Some(&installer().state()?), &OsProcessRunner)
            }
        };
        match job {
            Job::Preview | Job::Export | Job::Inspect => {
                Err(CoreError::InvalidLaunch("missing selection"))
            }
            Job::Launch(mode) => {
                let mut options = SessionLaunchOptions {
                    dxvk_device_filter: profile.dxvk_device_filter.clone(),
                    dri_prime: profile.dri_prime.clone(),
                    use_gamescope: profile.use_gamescope,
                    enable_proton_log: profile.enable_proton_log,
                    disable_xalia: profile.disable_xalia,
                    use_wined3d: self.use_wined3d,
                    ..Default::default()
                };
                if profile.enable_proton_log && profile.backend == BackendKind::UmuProton {
                    let dir = self.paths.logs_dir();
                    dewdrop_core::paths::ensure_private_dir(&dir)?;
                    options.proton_log_dir = Some(dir);
                }
                let summary = GameSessionSupervisor::new().run_session(
                    engine()?.as_ref(),
                    &SessionProcessRunner,
                    prefix,
                    mode,
                    &options,
                    |_, _| false,
                )?;
                if summary.last_exit_code != Some(0) {
                    return Err(CoreError::SessionFailed {
                        status: summary.last_exit_code,
                    });
                }
                Ok("Session finished.")
            }
            Job::Runtime(index) => {
                let catalog = RuntimeCatalog::builtin();
                let release = catalog
                    .releases
                    .get(index)
                    .ok_or_else(|| CoreError::InvalidRuntime("unknown release".into()))?;
                let installer = installer();
                if installer.state()?.installed.contains_key(&release.id) {
                    installer.activate(&release.id)?;
                } else {
                    tokio::runtime::Handle::current().block_on(installer.install(release))?;
                }
                Ok("Managed release activated.")
            }
            Job::Rollback => {
                installer().rollback()?;
                Ok("Previous Proton activated. Restore its metadata snapshot if needed.")
            }
            Job::Snapshot | Job::Restore(_) | Job::ClearCaches => {
                if !self.allowed(job) || !prefix.is_dir() || prefix.is_symlink() {
                    return Err(CoreError::InvalidPath(prefix.clone()));
                }
                let lock = PrefixLock::acquire(prefix)?;
                if job == Job::ClearCaches {
                    prefix::clear_runtime_caches(prefix, &lock)?;
                    return Ok("Runtime caches cleared.");
                }
                if let Job::Restore(i) = job {
                    let meta = self
                        .check
                        .as_ref()
                        .and_then(|c| c.snapshots.as_ref().ok())
                        .and_then(|list| list.get(i))
                        .ok_or(CoreError::InvalidSnapshot("unconfirmed snapshot"))?;
                    snapshot::restore_snapshot(&self.paths, self.name(), prefix, &lock, &meta.id)?;
                    return Ok("Metadata restored.");
                }
                let runtime =
                    if profile.backend == BackendKind::UmuProton && profile.proton_path.is_none() {
                        installer().state()?.active_proton_id
                    } else {
                        None
                    };
                snapshot::create_snapshot(&self.paths, self.name(), prefix, &lock, runtime)?;
                Ok("Metadata snapshot saved. Game files and saves are excluded.")
            }
            Job::Delete => {
                if !self.allowed(job) {
                    return Err(CoreError::InvalidPath(prefix.clone()));
                }
                // Without an explicit acknowledgement, the core checks again under its lock.
                PrefixManager::new(owned_paths(&self.paths))
                    .safe_delete_prefix(self.name(), self.accept_loss)?;
                Ok("Managed game folder removed.")
            }
            Job::Save => {
                self.config.save_atomic(&self.paths.config_file())?;
                Ok("Configuration saved.")
            }
            Job::SyncEnglishMods => {
                ClarityManager::new(owned_paths(&self.paths)).sync_english_pack_mods(prefix)?;
                Ok("English menu files refreshed in Game/mods.")
            }
            Job::Clarity | Job::UpdateEnglishPack => {
                use EnglishPackUpdateStatus::*;
                let manager = ClarityManager::new(owned_paths(&self.paths));
                let rt = tokio::runtime::Handle::current();
                // The asset behind "latest" can change even without a new Clarity version.
                let release = fresh_clarity_release(|| rt.block_on(fetch_latest_clarity_release()));
                let tag = release.as_ref().map(|r| r.tag_name.as_str());
                let expected_zip_sha = release
                    .as_ref()
                    .and_then(|r| r.clarity_zip_sha256.as_deref());
                let expected_pack_sha = release
                    .as_ref()
                    .and_then(|r| r.english_pack_sha256.as_deref());
                if job == Job::Clarity {
                    rt.block_on(manager.install_or_update_verified(
                        prefix,
                        None,
                        tag,
                        expected_zip_sha,
                    ))?;
                }
                let pack = rt.block_on(manager.update_english_pack_for_tag(
                    prefix,
                    tag,
                    expected_pack_sha,
                ))?;
                if job == Job::UpdateEnglishPack {
                    return Ok(match pack.status {
                        UpdatedAndSynced { .. } => "English pack updated and Game/mods refreshed.",
                        AlreadyUpToDate => "English pack is already up to date.",
                        DeferredMultiplePacks => {
                            "Multiple language packs detected — open DQXClarity Settings → Language to update packs safely."
                        }
                        Installed => {
                            "English pack installed. Open DQXClarity Settings to enable it."
                        }
                        UpdatedPackOnly => {
                            "English pack updated. Open DQXClarity Settings → Game → Add DragonHook to apply menu files."
                        }
                    });
                }
                if manager.bootstrap_fresh_settings(prefix, profile.translation_provider)? {
                    Ok(
                        "DQXClarity and English pack installed with pre-configured settings. Click Open DQXClarity Settings → Game → Add DragonHook once.",
                    )
                } else {
                    Ok(match pack.status {
                        Installed => {
                            "DQXClarity and English pack installed. Your existing DQXClarity settings were preserved."
                        }
                        UpdatedAndSynced { .. } => {
                            "DQXClarity and English menu files updated. Your existing DQXClarity settings were preserved."
                        }
                        UpdatedPackOnly => {
                            "DQXClarity and English pack updated. Open DQXClarity Settings → Game → Add DragonHook to apply menu files."
                        }
                        AlreadyUpToDate => {
                            "DQXClarity updated. English pack is already up to date and your existing settings were preserved."
                        }
                        DeferredMultiplePacks => {
                            "DQXClarity updated. Multiple language packs detected — open DQXClarity Settings → Language to update packs safely."
                        }
                    })
                }
            }
            Job::Trial | Job::Expansion => {
                let backend = engine()?;
                let coordinator = InstallCoordinator::new(owned_paths(&self.paths));
                let options = InstallLaunchOptions {
                    dxvk_device_filter: profile.dxvk_device_filter.clone(),
                    dri_prime: profile.dri_prime.clone(),
                    use_gamescope: profile.use_gamescope,
                    ..Default::default()
                };
                if job == Job::Trial {
                    InstallCoordinator::check_disk_for_install(prefix, false)?;
                    let download = tokio::runtime::Handle::current()
                        .block_on(prepare_trial(&coordinator, self.trial.as_deref()))?;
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

fn fresh_clarity_release(
    fetch: impl FnOnce() -> Result<ClarityUpstreamRelease>,
) -> Option<ClarityUpstreamRelease> {
    fetch().ok()
}

async fn prepare_trial(
    coordinator: &InstallCoordinator,
    local_zip: Option<&Path>,
) -> Result<TrialDownloadResult> {
    if local_zip.is_none() {
        match coordinator.prepare_trial_installer(None, true).await {
            Err(CoreError::TrialInstallerMissing(_)) => {}
            result => return result,
        }
    }
    coordinator.prepare_trial_installer(local_zip, false).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use dewdrop_core::{
        paths::default_dqx_dir,
        runtime::{ProcessOutput, SpawnSpec},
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
    struct NoProcesses;
    impl ProcessRunner for NoProcesses {
        fn run(&self, _: &SpawnSpec) -> Result<ProcessOutput> {
            Ok(ProcessOutput::default())
        }
    }
    fn fake_check(setup: &Setup) -> Arc<Check> {
        let profile = setup.profile();
        let report =
            run_preflight_check(&profile.prefix_dir, profile.backend, None, &NoProcesses).unwrap();
        Arc::new(Check {
            report,
            engine: true,
            runtime: Ok(RuntimeState::default()),
            snapshots: Ok(vec![]),
            discovered: Some(vec![]),
            prefix_exists: profile.prefix_dir.is_dir(),
        })
    }

    const BEFORE: &str = "8.1.347803.1";
    const AFTER: &str = "8.1.347803.2";

    fn release(version: &str, pack_hash: &str) -> ClarityUpstreamRelease {
        ClarityUpstreamRelease {
            tag_name: format!("v{version}"),
            normalized_version: version.into(),
            published_at: None,
            clarity_zip_sha256: None,
            english_pack_sha256: Some(pack_hash.repeat(64)),
            english_pack_updated_at: None,
        }
    }

    fn english_check(s: &Setup, version: &str) -> Arc<Check> {
        use dewdrop_core::clarity::{ClpkDigestStatus, DragonHookStatus};
        let mut check = fake_check(s);
        let r = &mut Arc::get_mut(&mut check).unwrap().report;
        r.game.as_mut().unwrap().game_version = Some(version.into());
        r.ready_for_japanese_play = true;
        r.ready_for_english_play = true;
        let status = &mut r.clarity;
        status.installed = true;
        status.version_update = Some("6.9.0".into());
        status.only_english_pack_present = true;
        status.game_mods_populated = true;
        status.dragonhook = Some(DragonHookStatus {
            installed: true,
            path: "version.dll".into(),
            observed_sha256: None,
            matches_v690_reference: true,
        });
        status.language_packs = vec![ClpkInspection {
            path: "en.clpk".into(),
            format_version: 1,
            language: Some("English".into()),
            author: None,
            built_at: None,
            download_url: None,
            file_size: 100,
            observed_file_sha256: "a".repeat(64),
            observed_payload_sha256: "b".repeat(64),
            digest_status: ClpkDigestStatus::MatchesSelfDeclaredHeader,
            entry_count: 12,
            executable_entries: vec![],
            has_executable_plugins: false,
            warnings: vec![],
        }];
        check
    }

    fn recovery_home(base: &Setup, patched: bool) -> Setup {
        let mut s = base.clone();
        s.screen = Screen::Home;
        s.edit().clarity_enabled = true;
        s.saved = true;
        s.expanded_help = None;
        s.show_guide = false;
        s.check = Some(english_check(&s, if patched { AFTER } else { BEFORE }));
        s.upstream_clarity = Some(release("6.9.0", if patched { "a" } else { "c" }));
        s.game_just_updated = patched.then(|| (BEFORE.into(), AFTER.into()));
        s
    }

    #[test]
    fn pack_verification_uses_only_the_current_release() {
        let cached = release("6.9.0", "a");
        let rebuilt = ClarityUpstreamRelease {
            tag_name: "v6.10.0".into(),
            normalized_version: "6.10.0".into(),
            published_at: None,
            clarity_zip_sha256: Some("c".repeat(64)),
            english_pack_sha256: Some("b".repeat(64)),
            english_pack_updated_at: None,
        };
        let fresh = fresh_clarity_release(|| Ok(rebuilt)).unwrap();
        assert_eq!(fresh.tag_name, "v6.10.0");
        assert_eq!(fresh.clarity_zip_sha256, Some("c".repeat(64)));
        assert_eq!(fresh.english_pack_sha256, Some("b".repeat(64)));
        assert_ne!(fresh.english_pack_sha256, cached.english_pack_sha256);
        assert_eq!(
            fresh_clarity_release(|| Err(CoreError::InvalidClarityTag)),
            None
        );
        let no_digests = fresh_clarity_release(|| {
            Ok(ClarityUpstreamRelease {
                clarity_zip_sha256: None,
                english_pack_sha256: None,
                ..cached
            })
        })
        .unwrap();
        assert_eq!(no_digests.clarity_zip_sha256, None);
        assert_eq!(no_digests.english_pack_sha256, None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn trial_retry_reuses_extracted_media_and_respects_explicit_zip() {
        let (tmp, paths, _) = fixture();
        let installer = paths
            .downloads_dir()
            .join("DQX_Trial_Installer/DQXInstaller_ft.exe");
        fs::create_dir_all(installer.parent().unwrap()).unwrap();
        fs::write(&installer, b"synthetic").unwrap();
        let coordinator = InstallCoordinator::new(paths);
        let trial = prepare_trial(&coordinator, None).await.unwrap();
        assert!(trial.reused_cache);
        assert_eq!(trial.installer_exe, installer);
        let missing = tmp.path().join("missing.zip");
        assert!(matches!(prepare_trial(&coordinator, Some(&missing)).await,
            Err(CoreError::InvalidPath(path)) if path == missing));

        // A malformed cache is not a cache miss and must not start a download.
        fs::create_dir(&trial.zip_path).unwrap();
        assert!(matches!(prepare_trial(&coordinator, None).await,
            Err(CoreError::InvalidPath(path)) if path == trial.zip_path));
    }

    #[test]
    fn discovery_runs_only_for_wizard_and_settings_and_survives_home_refresh() {
        let (tmp, _, mut s) = fixture();
        let foreign = tmp.path().join("Steam/steamapps/compatdata/123");
        game_files(&foreign);
        let discover = |_: &AppPaths| {
            dewdrop_core::game::discover_installations_in_roots(std::slice::from_ref(&foreign), &[])
        };
        let skip = |_: &AppPaths| panic!("unexpected foreign prefix discovery");
        s.screen = Screen::Home;
        let _ = s.update(s.inspect(&NoProcesses, skip).unwrap());
        assert!(s.check.as_ref().unwrap().discovered.is_none());

        for screen in [Screen::Wizard, Screen::Settings] {
            let mut setup = s.clone();
            let _ = setup.update(Message::Screen(screen));
            assert!(setup.scanning);
            let _ = setup.update(setup.inspect(&NoProcesses, discover).unwrap());
            assert!(!setup.scanning);
            for other in [Screen::Home, Screen::Diagnostics, Screen::Uninstall] {
                let _ = setup.update(Message::Screen(other));
                let _ = setup.update(setup.inspect(&NoProcesses, skip).unwrap());
                let found = setup.check.as_ref().unwrap().discovered.as_ref().unwrap();
                assert_eq!(found.len(), 1);
                assert_eq!(found[0].prefix_dir, foreign);
            }
            let _ = setup.update(Message::Screen(screen));
            assert!(!setup.scanning);
        }
    }

    #[test]
    fn opening_settings_during_home_scan_discovers_once_even_when_empty() {
        let (_tmp, _, mut s) = fixture();
        s.screen = Screen::Home;
        let home = s.inspect(&NoProcesses, |_| unreachable!()).unwrap();
        let _ = s.scan();
        let _ = s.update(Message::Screen(Screen::Settings));
        let _ = s.update(home);
        assert!(s.scanning);
        let _ = s.update(s.inspect(&NoProcesses, |_| vec![]).unwrap());
        assert!(!s.scanning);
        let _ = s.update(Message::Screen(Screen::Wizard));
        assert!(!s.scanning);
    }

    #[test]
    fn release_checks_are_opt_in_and_survive_scans_and_failed_refreshes() {
        let (_tmp, _, mut s) = fixture();
        game_files(&s.profile().prefix_dir);
        assert_eq!(s.check_clarity_updates().units(), 0);
        assert!(!s.checking_updates);
        assert!(s.update(Message::Clarity(true)).units() > 0);
        assert!(s.checking_updates);
        let _ = s.update(Message::Scan);
        let _ = s.update(Message::ClarityReleaseChecked(Some(release("6.10.0", "a"))));
        assert!(s.scanning && !s.checking_updates);
        let _ = s.update(Message::Scanned(Ok(english_check(&s, BEFORE))));
        let u = s.clarity_updates().unwrap();
        assert!(u.clarity_update_available && !u.english_pack_update_available);
        let _ = s.update(Message::ClarityReleaseChecked(Some(release("6.9.0", "c"))));
        let _ = s.update(Message::ClarityReleaseChecked(None));
        let u = s.clarity_updates().unwrap();
        assert!(!u.clarity_update_available && u.english_pack_update_available);
        let _ = s.update(Message::Clarity(false));
        assert_eq!(s.check_clarity_updates().units(), 0);
    }

    #[test]
    fn launch_tracks_game_patch_and_relaunch_until_dismissed() {
        let (_tmp, _, base) = fixture();
        game_files(&base.profile().prefix_dir);
        let job = Job::Launch(LaunchMode::UpdateOnly);
        for after in [AFTER, BEFORE] {
            let mut s = recovery_home(&base, false);
            let _ = s.update(Message::Start(job));
            let _ = s.update(Message::Done(job, Ok("Finished")));
            assert_eq!(s.pre_launch_game_version.as_deref(), Some(BEFORE));
            assert!(s.relaunch && s.scanning && s.checking_updates);
            let _ = s.update(Message::Scanned(Ok(english_check(&s, after))));
            assert!(s.pre_launch_game_version.is_none());
            assert_eq!(
                s.game_just_updated,
                (after != BEFORE).then(|| (BEFORE.into(), after.into()))
            );
            assert_eq!(s.relaunch, after == BEFORE);
            let _ = s.update(Message::DismissPostUpdate);
            assert!(!s.relaunch && s.game_just_updated.is_none());
        }
    }

    #[test]
    fn pack_jobs_require_english_home_and_sync_requires_existing_single_pack_menus() {
        let (_tmp, _, base) = fixture();
        game_files(&base.profile().prefix_dir);
        let mut s = recovery_home(&base, false);
        for job in [Job::UpdateEnglishPack, Job::SyncEnglishMods] {
            assert!(s.allowed(job));
            s.screen = Screen::Settings;
            assert!(!s.allowed(job));
            s.screen = Screen::Home;
            s.edit().clarity_enabled = false;
            assert!(!s.allowed(job));
            s.edit().clarity_enabled = true;
            s.scanning = true;
            assert!(!s.allowed(job));
            s.scanning = false;
        }
        for i in 0..4 {
            let mut check = english_check(&s, BEFORE);
            let r = &mut Arc::get_mut(&mut check).unwrap().report;
            match i {
                0 => r.clarity.only_english_pack_present = false,
                1 => r.clarity.dragonhook.as_mut().unwrap().installed = false,
                2 => r.clarity.game_mods_populated = false,
                _ => r.ready_for_english_play = false,
            }
            s.check = Some(check);
            assert!(!s.allowed(Job::SyncEnglishMods));
            assert_eq!(s.allowed(Job::UpdateEnglishPack), i != 3);
        }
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
        let report = Picker::Report(DiagnosticExportFormat::Json);
        assert!(!report.accepts(Path::new("/etc/machine-id")));
        assert!(!report.accepts(Path::new("/tmp/MACHINE-ID")));
        assert!(report.accepts(Path::new("/tmp/report.json")));
        assert!(!Picker::Folder.accepts(Path::new("/")));
        assert!(!Picker::Folder.accepts(Path::new("relative")));
    }

    #[test]
    fn errors_never_display_raw_payloads() {
        let error = CoreError::InvalidInstaller("/tmp/synthetic-secret.exe".into());
        assert_eq!(safe_error(error).title, "Installer unavailable");
    }

    #[cfg(feature = "tiny-skia")]
    fn load_embedded_fonts() {
        static LOAD_FONTS: std::sync::Once = std::sync::Once::new();
        LOAD_FONTS.call_once(|| {
            iced_tiny_skia::graphics::text::font_system()
                .write()
                .expect("font system")
                .load_font(std::borrow::Cow::Borrowed(crate::theme::DOTGOTHIC16_TTF));
        });
    }

    #[cfg(feature = "tiny-skia")]
    #[test]
    fn software_layout_keeps_navigation_in_both_window_sizes() {
        use iced::{
            Font, Size,
            advanced::{layout::Limits, widget::Tree},
        };
        load_embedded_fonts();
        let (_tmp, _paths, mut s) = fixture();
        let mut check = fake_check(&s);
        let alt = _tmp.path().join("detected-alt");
        game_files(&alt);
        if let Some(install) = detect_dqx_in_prefix(&alt).unwrap() {
            Arc::get_mut(&mut check)
                .unwrap()
                .discovered
                .as_mut()
                .unwrap()
                .push(DiscoveredInstall {
                    prefix_dir: alt,
                    installation: install,
                    easy_play_detected: true,
                });
        }
        s.check = Some(check);
        s.details = true;
        s.edit().clarity_enabled = true;
        let renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, 16.into());
        #[cfg(feature = "wgpu")]
        let renderer = iced::Renderer::Secondary(renderer);
        for size in [
            Size::new(960., 640.),
            crate::INITIAL_SIZE,
            Size::new(1280., 800.),
        ] {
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

    #[test]
    fn uninstall_requires_fresh_consent_and_checks_again_under_lock() {
        let (_tmp, _, mut s) = fixture();
        let prefix = s.profile().prefix_dir.clone();
        game_files(&prefix);
        s.screen = Screen::Uninstall;
        s.check = Some(fake_check(&s));
        assert!(!s.allowed(Job::Delete));
        let _ = s.update(Message::ArmDelete);
        assert!(s.allowed(Job::Delete));

        let saves = prefix.join("drive_c/users/player/Documents/My Games/DRAGON QUEST X");
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("save"), b"local").unwrap();
        assert!(matches!(
            s.run(Job::Delete),
            Err(CoreError::EasyPlayDataPresent { .. })
        ));
        let _ = s.update(Message::Scan);
        let _ = s.update(Message::Scanned(Ok(fake_check(&s))));
        let _ = s.update(Message::ArmDelete);
        assert!(!s.armed && !s.allowed(Job::Delete));
        assert!(s.run(Job::Delete).is_err());
        let _ = s.update(Message::AcceptLoss);
        assert!(!s.allowed(Job::Delete));
        let _ = s.update(Message::ArmDelete);
        assert!(s.allowed(Job::Delete));
        let _ = s.update(Message::AcceptLoss);
        assert!(!s.armed && !s.allowed(Job::Delete));
        let _ = s.update(Message::AcceptLoss);
        let _ = s.update(Message::ArmDelete);
        let _ = s.update(Message::Screen(Screen::Home));
        assert!(!s.armed && !s.accept_loss);
        assert!(saves.is_dir());
        let _ = s.update(Message::Screen(Screen::Uninstall));
        let _ = s.update(Message::AcceptLoss);
        let _ = s.update(Message::ArmDelete);
        let result = s.run(Job::Delete).unwrap();
        assert!(!prefix.exists());
        let _ = s.update(Message::Start(Job::Delete));
        let _ = s.update(Message::Done(Job::Delete, Ok(result)));
        assert!(s.scanning && !s.armed && !s.accept_loss);
    }

    #[test]
    fn uninstall_never_redirects_an_external_profile_to_the_managed_folder() {
        let (tmp, _, mut s) = fixture();
        game_files(&s.default_folder);
        let external = tmp.path().join("external");
        game_files(&external);
        s.edit().prefix_dir = external.clone();
        s.screen = Screen::Uninstall;
        s.check = Some(fake_check(&s));
        let _ = s.update(Message::ArmDelete);
        assert!(!s.armed);
        s.armed = true;
        s.accept_loss = true;
        assert!(!s.allowed(Job::Delete));
        assert!(s.run(Job::Delete).is_err());
        assert!(external.exists() && s.default_folder.exists());
    }

    #[test]
    fn damaged_clarity_metadata_does_not_block_the_official_client() {
        let (tmp, _, mut s) = fixture();
        let wine = tmp.path().join("wine");
        fs::write(&wine, []).unwrap();
        s.edit().backend = BackendKind::SystemWine;
        s.edit().wine_path = Some(wine);
        s.edit().clarity_enabled = true;
        s.screen = Screen::Home;
        let home = tmp.path().join("real_home");
        let link = tmp.path().join("home_link");
        fs::create_dir(&home).unwrap();
        std::os::unix::fs::symlink(&home, &link).unwrap();
        s.edit().prefix_dir = link.join("prefix");
        let prefix = &s.profile().prefix_dir;
        game_files(prefix);
        let clarity = dewdrop_core::paths::isolated_clarity_dir(prefix);
        fs::create_dir_all(&clarity).unwrap();
        fs::write(clarity.join("version.update"), [b'x'; 65]).unwrap();
        let _ = s.update(s.inspect(&NoProcesses, |_| unreachable!()).unwrap());
        assert!(s.error.is_some() && s.check.is_none());
        assert!(s.allowed(Job::Launch(LaunchMode::JapaneseBase)));
        assert!(!s.allowed(Job::Launch(LaunchMode::EnglishClarity { autorun: false })));
        assert!(!s.allowed(Job::Clarity));
        let _ = s.update(Message::Screen(Screen::Uninstall));
        assert!(!s.can_arm());
    }

    #[test]
    fn home_launch_modes_require_readiness_and_lock_other_actions() {
        let (_tmp, _, mut s) = fixture();
        let jp = Job::Launch(LaunchMode::JapaneseBase);
        let en = Job::Launch(LaunchMode::EnglishClarity { autorun: true });
        let update = Job::Launch(LaunchMode::UpdateOnly);
        s.screen = Screen::Home;
        assert!(!s.allowed(jp) && !s.allowed(en));
        game_files(&s.profile().prefix_dir);
        let mut check = fake_check(&s);
        let report = &mut Arc::get_mut(&mut check).unwrap().report;
        report.ready_for_japanese_play = true;
        report.ready_for_english_play = false;
        s.check = Some(check);
        let _ = s.update(Message::Clarity(true));
        assert!(s.allowed(jp) && !s.allowed(en));
        let report = &mut Arc::get_mut(s.check.as_mut().unwrap()).unwrap().report;
        report.clarity.installed = true;
        report.ready_for_english_play = true;
        assert!(s.allowed(en));
        let _ = s.update(Message::Clarity(false));
        assert!(!s.allowed(en) && s.allowed(jp));
        let _ = s.update(Message::Clarity(true));
        let _ = s.update(Message::Start(update));
        for job in [
            jp,
            en,
            update,
            Job::Launch(LaunchMode::ConfigUtility),
            Job::Clarity,
        ] {
            assert!(!s.allowed(job));
        }
        let _ = s.update(Message::Screen(Screen::Uninstall));
        assert_eq!(s.screen, Screen::Home);
        let _ = s.update(Message::Done(update, Ok("Finished")));
        assert!(s.scanning && s.relaunch);
    }

    #[test]
    fn appearance_previews_immediately_and_persists_only_on_save() {
        let (_tmp, paths, mut s) = fixture();
        s.screen = Screen::Settings;
        assert!(s.style().full_pixel_font);
        s.saved = true;
        let _ = s.update(Message::ToggleHeadingsOnly);
        assert!(!s.saved);
        assert!(!s.style().full_pixel_font);
        assert_eq!(s.style().headings, UiHeadingStyle::DotGothic);
        let verify = |s: &Setup| {
            let t = s.style();
            assert_eq!(t.preset, UiTheme::MateriaBlue);
            assert_eq!(t.frame, UiWindowFrame::Minimal);
            assert!(!t.full_pixel_font);
            assert_eq!(t.headings, UiHeadingStyle::RetroMono);
        };
        for change in [
            Message::Theme(UiTheme::MateriaBlue),
            Message::WindowFrame(UiWindowFrame::Minimal),
            Message::HeadingStyle(UiHeadingStyle::RetroMono),
        ] {
            s.saved = true;
            let _ = s.update(change);
            assert!(!s.saved && s.allowed(Job::Save));
        }
        verify(&s);
        assert!(!paths.config_file().exists());
        s.run(Job::Save).unwrap();
        let mut loaded = Setup::load(&paths).unwrap();
        verify(&loaded);
        let _ = loaded.update(Message::Theme(UiTheme::MateriaBlue));
        assert!(loaded.saved);
        let _ = loaded.update(Message::ToggleHeadingsOnly);
        assert!(!loaded.saved);
        assert!(loaded.style().full_pixel_font);
        loaded.run(Job::Save).unwrap();
        let mut reloaded = Setup::load(&paths).unwrap();
        assert!(reloaded.style().full_pixel_font);
        let _ = reloaded.update(Message::TogglePixelFont);
        assert!(!reloaded.style().full_pixel_font);
        assert_eq!(reloaded.style().headings, UiHeadingStyle::RetroMono);
        let _ = reloaded.update(Message::TogglePixelFont);
        assert!(reloaded.style().full_pixel_font);
    }

    #[test]
    fn provider_graphics_and_backend_edits_only_persist_on_save() {
        let (_tmp, paths, mut s) = fixture();
        s.screen = Screen::Settings;
        for change in [
            Message::Clarity(true),
            Message::Provider(TranslationProviderKind::Ollama),
            Message::Gamescope,
            Message::Xalia,
            Message::ProtonLog,
            Message::Dxvk("9070".into()),
            Message::Prime("1".into()),
            Message::Backend(BackendKind::SystemWine),
        ] {
            s.saved = true;
            let _ = s.update(change);
            assert!(!s.saved);
        }
        let _ = s.update(Message::Scanned(Ok(fake_check(&s))));
        let _ = s.update(Message::WineD3d);
        assert!(s.use_wined3d && s.allowed(Job::Save));
        assert!(!paths.config_file().exists());
        s.run(Job::Save).unwrap();
        let saved = Setup::load(&paths).unwrap();
        let p = saved.profile();
        assert_eq!(p.backend, BackendKind::SystemWine);
        assert_eq!(p.translation_provider, TranslationProviderKind::Ollama);
        assert!(p.clarity_enabled && p.disable_xalia && p.enable_proton_log && p.use_gamescope);
        assert_eq!(p.dxvk_device_filter.as_deref(), Some("9070"));
        assert_eq!(p.dri_prime.as_deref(), Some("1"));
        assert!(!saved.use_wined3d);
        assert!(!paths.config_file().with_extension("toml.tmp").exists());
        let _ = s.update(Message::Dxvk(String::new()));
        let _ = s.update(Message::Prime(String::new()));
        assert!(s.profile().dxvk_device_filter.is_none() && s.profile().dri_prime.is_none());
    }

    #[test]
    fn preview_is_read_only_and_matches_each_export_byte_for_byte() {
        let (tmp, paths, mut s) = fixture();
        s.edit().prefix_dir = tmp.path().join("synthetic-private-host");
        s.screen = Screen::Diagnostics;
        assert!(!s.allowed(Job::Export));
        let _ = s.update(Message::Start(Job::Preview));
        assert!(s.busy() && !s.allowed(Job::Export));
        let preview =
            Preview::collect(s.profile(), &RuntimeState::default(), &NoProcesses).unwrap();
        let _ = s.update(Message::Previewed(Ok(Arc::new(preview))));
        assert!(s.allowed(Job::Export));
        for format in [DiagnosticExportFormat::Text, DiagnosticExportFormat::Json] {
            let _ = s.update(Message::Format(format));
            assert_eq!(s.format, format);
            let content = s.preview.as_ref().unwrap().contents(s.format);
            assert_eq!(
                content.starts_with('{'),
                format == DiagnosticExportFormat::Json
            );
            assert!(!content.contains("synthetic-private-host"));
            assert!(!content.contains(tmp.path().to_str().unwrap()));
            assert!(!s.profile().prefix_dir.exists() && !paths.config_dir.exists());
            assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
        }
        let preview = s.preview.as_ref().unwrap();
        let file = tmp.path().join("report");
        for format in [DiagnosticExportFormat::Text, DiagnosticExportFormat::Json] {
            export_report(&preview.report, &file, format, true).unwrap();
            assert_eq!(
                fs::read(&file).unwrap(),
                preview.contents(format).as_bytes()
            );
        }
        assert!(!Picker::Report(s.format).accepts(&tmp.path().join("dqxclarity/cache/report")));
        assert!(!Picker::Pack.accepts(&tmp.path().join("dqxclarity/cache/test.clpk")));
        let _ = s.update(Message::Gamescope);
        assert!(s.preview.is_none() && !s.allowed(Job::Export));
    }

    #[test]
    fn metadata_restore_needs_confirmation_and_cache_cleanup_honors_the_lock() {
        let (_tmp, paths, mut s) = fixture();
        s.screen = Screen::Settings;
        s.advanced = true;
        let prefix = s.profile().prefix_dir.clone();
        let cache = prefix.join("drive_c/users/player/AppData/Local/dxvk");
        fs::create_dir_all(&cache).unwrap();
        let registry = prefix.join("system.reg");
        fs::write(&registry, b"original").unwrap();
        s.check = Some(fake_check(&s));
        s.run(Job::Snapshot).unwrap();
        fs::write(&registry, b"changed").unwrap();
        let mut check = fake_check(&s);
        Arc::get_mut(&mut check).unwrap().snapshots =
            Ok(snapshot::list_snapshots(&paths, s.name()).unwrap());
        s.check = Some(check);
        assert!(!s.allowed(Job::Restore(0)));
        let _ = s.update(Message::ArmRestore(Some(0)));
        assert!(s.allowed(Job::Restore(0)) && !s.allowed(Job::Restore(1)));
        s.run(Job::Restore(0)).unwrap();
        assert_eq!(fs::read(&registry).unwrap(), b"original");
        let lock = PrefixLock::acquire(&prefix).unwrap();
        assert!(matches!(
            s.run(Job::ClearCaches),
            Err(CoreError::PrefixLocked { .. })
        ));
        assert!(cache.exists());
        drop(lock);
        s.run(Job::ClearCaches).unwrap();
        assert!(!cache.exists() && registry.exists());
    }

    #[cfg(feature = "tiny-skia")]
    #[test]
    fn all_screens_keep_navigation_and_a_scrollable_body_at_both_sizes() {
        use iced::{
            Font, Size,
            advanced::{layout::Limits, widget::Tree},
        };
        load_embedded_fonts();
        let (_tmp, _, mut s) = fixture();
        game_files(&s.profile().prefix_dir);
        s.edit().clarity_enabled = true;
        s.advanced = true;
        s.show_guide = true;
        s.expanded_help = Some(HelpTopic::EasyPlay);
        s.check = Some(fake_check(&s));
        s.preview = Some(Arc::new(
            Preview::collect(s.profile(), &RuntimeState::default(), &NoProcesses).unwrap(),
        ));
        let renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, 16.into());
        #[cfg(feature = "wgpu")]
        let renderer = iced::Renderer::Secondary(renderer);
        let mut states = [
            Screen::Wizard,
            Screen::Home,
            Screen::Settings,
            Screen::Diagnostics,
            Screen::Uninstall,
        ]
        .map(|screen| {
            let mut state = s.clone();
            state.screen = screen;
            state
        })
        .to_vec();
        states.extend([recovery_home(&s, false), recovery_home(&s, true)]);
        // Exercise the single frame, wider headings and shorter sidebar at every size.
        let mut minimal = recovery_home(&s, false);
        let profile = minimal.edit();
        profile.ui_theme = UiTheme::MateriaBlue;
        profile.ui_frame = UiWindowFrame::Minimal;
        profile.ui_headings = UiHeadingStyle::RetroMono;
        minimal.saved = true;
        states.push(minimal.clone());
        minimal.screen = Screen::Settings;
        states.push(minimal);
        for size in [
            Size::new(960., 640.),
            crate::INITIAL_SIZE,
            Size::new(1280., 800.),
            Size::new(1600., 900.),
        ] {
            for state in &states {
                let screen = state.screen;
                let app = App::Ready(Box::new(state.clone()));
                let mut view = app.view();
                let mut tree = Tree::new(view.as_widget());
                let layout = view.as_widget_mut().layout(
                    &mut tree,
                    &renderer,
                    &Limits::new(Size::ZERO, size),
                );
                assert_eq!(layout.size(), size);
                let [rail, page] = layout.children() else {
                    panic!("missing navigation")
                };
                assert!(rail.size().width >= 200. && rail.size().height == size.height);
                assert!(page.bounds().x + page.size().width <= size.width);
                let scroll = &page.children()[1];
                assert!(
                    scroll.size().height > 350. && scroll.size().width > 550.,
                    "{screen:?}"
                );
                assert!(scroll.bounds().y + scroll.size().height <= size.height);
                if matches!(
                    screen,
                    Screen::Settings | Screen::Home | Screen::Diagnostics
                ) {
                    assert!(
                        scroll.children()[0].size().height > scroll.size().height,
                        "{screen:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn picking_drive_c_with_trailing_slash_resolves_enclosing_prefix() {
        let (tmp, _, mut s) = fixture();
        let prefix = tmp.path().join("existing-prefix");
        game_files(&prefix);
        let picked = prefix.join("drive_c/");
        assert!(Picker::Folder.accepts(&picked));
        let _ = s.update(Message::Picked(Picker::Folder, Some(picked)));
        assert_eq!(s.profile().prefix_dir, prefix);
        assert!(s.notice.is_some());
        assert!(s.standalone_hint.is_none());
        assert!(!s.saved);
    }

    #[test]
    fn picking_standalone_folder_and_selecting_discovered_install() {
        let (tmp, _, mut s) = fixture();
        let standalone = tmp.path().join("standalone/DRAGON QUEST X");
        for name in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let path = standalone.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        let _ = s.update(Message::Picked(Picker::Folder, Some(standalone.clone())));
        assert_eq!(s.standalone_hint.as_deref(), Some(standalone.as_path()));
        let _ = s.update(Message::Scanned(Ok(fake_check(&s))));
        let discovered = tmp.path().join("detected-prefix");
        game_files(&discovered);
        let _ = s.update(Message::SelectDiscovered(discovered.clone()));
        assert_eq!(s.profile().prefix_dir, discovered);
        assert!(s.standalone_hint.is_none());
        assert!(!s.saved);
    }

    #[test]
    fn help_topics_toggle_collapse_and_clear_on_screen_change() {
        let (_tmp, _, mut s) = fixture();
        assert!(s.expanded_help.is_none());
        for topic in [
            HelpTopic::EasyPlay,
            HelpTopic::ClaritySafety,
            HelpTopic::SimultaneousLaunch,
            HelpTopic::EnglishMenus,
            HelpTopic::LanguagePackPlugins(None),
            HelpTopic::SelfUpdate,
            HelpTopic::Gamescope,
            HelpTopic::GpuSelection,
            HelpTopic::ProtonTroubleshooting,
            HelpTopic::MetadataSnapshots,
            HelpTopic::SystemChecks,
        ] {
            let (title, lines) = topic.content();
            assert!(!title.is_empty() && !lines.is_empty());
        }
        let (title, lines) = HelpTopic::PostUpdateRecovery.content();
        assert_eq!(title, "After a Dragon Quest X update");
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("automatically"));
        assert!(lines[1].contains("Update English Pack") && lines[1].contains("Game/mods"));
        assert!(lines[2].contains("Refresh Status"));
        let (title, lines) = HelpTopic::EasyPlay.content();
        let joined = lines.join(" ");
        assert!(title.contains("Easy Play") && joined.contains("link/register"));
        let (_, auto_lines) = HelpTopic::SimultaneousLaunch.content();
        let auto_joined = auto_lines.join(" ");
        assert!(auto_joined.contains("Launch DQX Launcher with dqxclarity"));
        assert!(auto_joined.contains("Skip DQXClarity settings on launch"));
        let (_, menu_lines) = HelpTopic::EnglishMenus.content();
        let menu_joined = menu_lines.join(" ");
        assert!(menu_joined.contains("Add DragonHook"));
        assert!(menu_joined.contains("Download"));
        assert!(menu_joined.contains("checkbox"));
        assert!(menu_joined.contains("Game/mods"));
        let _ = s.update(Message::ToggleHelp(HelpTopic::EasyPlay));
        assert_eq!(s.expanded_help, Some(HelpTopic::EasyPlay));
        let _ = s.update(Message::ToggleHelp(HelpTopic::ClaritySafety));
        assert_eq!(s.expanded_help, Some(HelpTopic::ClaritySafety));
        let _ = s.update(Message::ToggleHelp(HelpTopic::ClaritySafety));
        assert!(s.expanded_help.is_none());
        let _ = s.update(Message::ToggleHelp(HelpTopic::EasyPlay));
        let _ = s.update(Message::Screen(Screen::Settings));
        assert!(s.expanded_help.is_none());
    }

    #[test]
    fn autorun_persists_from_home_via_save() {
        let (_tmp, paths, mut s) = fixture();
        s.screen = Screen::Home;
        assert!(!s.profile().clarity_autorun);
        let _ = s.update(Message::Autorun);
        assert!(s.profile().clarity_autorun);
        assert!(!s.saved && s.allowed(Job::Save));
        s.run(Job::Save).unwrap();
        let reloaded = Setup::load(&paths).unwrap();
        assert!(reloaded.profile().clarity_autorun);
    }

    #[test]
    fn banner_carousel_wraps_and_toggle_persists_without_dirtying_navigation() {
        let (_tmp, paths, mut s) = fixture();
        s.saved = true;
        let _ = s.update(Message::BannersLoaded(vec![
            LoadedBanner {
                title: "First".into(),
                link_url: "https://hiroba.dqx.jp/sc/topics/1".into(),
                image_bytes: vec![0xFF, 0xD8, 0xFF],
            },
            LoadedBanner {
                title: "Second".into(),
                link_url: "https://hiroba.dqx.jp/sc/topics/2".into(),
                image_bytes: vec![0xFF, 0xD8, 0xFF],
            },
        ]));
        assert_eq!(s.banners.len(), 2);
        assert_eq!(s.banner_index, 0);
        assert!(s.saved);
        let _ = s.update(Message::BannerPrev);
        assert_eq!(s.banner_index, 1);
        let _ = s.update(Message::BannerNext);
        assert_eq!(s.banner_index, 0);
        assert!(s.saved);
        // Auto-advance skips immediately after manual navigation so slides don't jump under the cursor.
        let _ = s.update(Message::BannerAutoNext);
        assert_eq!(s.banner_index, 0);
        let _ = s.update(Message::BannerAutoNext);
        assert_eq!(s.banner_index, 0);
        let _ = s.update(Message::BannerAutoNext);
        assert_eq!(s.banner_index, 1);
        let _ = s.update(Message::ToggleBanners);
        assert!(!s.profile().show_banners && !s.saved);
        s.run(Job::Save).unwrap();
        assert!(!Setup::load(&paths).unwrap().profile().show_banners);
    }

    #[test]
    fn escape_dismisses_active_overlays_in_priority_order() {
        let (_tmp, _, mut s) = fixture();
        s.screen = Screen::Home;
        s.expanded_help = Some(HelpTopic::EasyPlay);
        s.armed = true;
        s.restore = Some(0);
        s.error = Some("Example error".into());
        s.show_guide = true;

        let _ = s.update(Message::Escape);
        assert!(s.expanded_help.is_none() && s.armed);
        let _ = s.update(Message::Escape);
        assert!(!s.armed && s.restore == Some(0));
        let _ = s.update(Message::Escape);
        assert!(s.restore.is_none() && s.error.is_some());
        let _ = s.update(Message::Escape);
        assert!(s.error.is_none() && s.show_guide);
        let _ = s.update(Message::Escape);
        assert!(!s.show_guide);
    }

    #[test]
    fn ui_scale_updates_live_supports_shortcuts_and_persists_on_save() {
        let (_tmp, paths, mut s) = fixture();
        s.screen = Screen::Settings;
        s.saved = true;
        assert_eq!(s.profile().ui_scale, UiScale::Normal);
        assert_eq!(App::Ready(Box::new(s.clone())).scale_factor(), 1.0);

        let _ = s.update(Message::ScaleUp);
        assert_eq!(s.profile().ui_scale, UiScale::Comfortable);
        assert!(!s.saved);
        assert!((App::Ready(Box::new(s.clone())).scale_factor() - 1.10).abs() < f32::EPSILON);

        let _ = s.update(Message::ScaleUp);
        let _ = s.update(Message::ScaleUp);
        let _ = s.update(Message::ScaleUp);
        assert_eq!(s.profile().ui_scale, UiScale::ExtraLarge);

        let _ = s.update(Message::ScaleDown);
        assert_eq!(s.profile().ui_scale, UiScale::Large);
        assert!((App::Ready(Box::new(s.clone())).scale_factor() - 1.25).abs() < f32::EPSILON);

        s.run(Job::Save).unwrap();
        let mut reloaded = Setup::load(&paths).unwrap();
        assert_eq!(reloaded.profile().ui_scale, UiScale::Large);
        let _ = reloaded.update(Message::ScaleReset);
        assert_eq!(reloaded.profile().ui_scale, UiScale::Normal);
        assert!(!reloaded.saved);
    }

    #[test]
    fn enabling_clarity_from_none_defaults_to_google_free() {
        let (_tmp, _, mut s) = fixture();
        assert_eq!(
            s.profile().translation_provider,
            TranslationProviderKind::None
        );
        let _ = s.update(Message::Clarity(true));
        assert_eq!(
            s.profile().translation_provider,
            TranslationProviderKind::GoogleFree
        );
        // Explicit diagnostic choice is preserved if already selected or chosen afterwards.
        let _ = s.update(Message::Provider(TranslationProviderKind::None));
        assert_eq!(
            s.profile().translation_provider,
            TranslationProviderKind::None
        );
    }

    #[cfg(all(feature = "tiny-skia", feature = "image"))]
    #[test]
    #[ignore]
    fn render_live_banner_snapshot() {
        use iced::{
            Font, Rectangle, Size,
            advanced::{layout::Limits, renderer as iced_renderer, widget::Tree},
            mouse,
        };
        use std::io::Write;

        let Some(out_dir) = std::env::var_os("DEWDROP_LIVE_BANNER_DIR")
            .or_else(|| std::env::var_os("DQXPENGUIN_LIVE_BANNER_DIR"))
        else {
            return;
        };
        let out_dir = PathBuf::from(out_dir);
        fs::create_dir_all(&out_dir).unwrap();
        load_embedded_fonts();
        let loaded = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(fetch_hiroba_banners())
            .unwrap();
        assert!(!loaded.is_empty(), "expected at least one Hiroba banner");

        let (_tmp, _, mut s) = fixture();
        game_files(&s.profile().prefix_dir);
        s.saved = true;
        s.screen = Screen::Home;
        s.config
            .profiles
            .get_mut("default")
            .unwrap()
            .clarity_enabled = true;
        let saves = s
            .profile()
            .prefix_dir
            .join("drive_c/users/player/Documents/My Games/DRAGON QUEST X");
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("save"), b"local").unwrap();
        let mut mc = fake_check(&s);
        {
            let r = &mut Arc::get_mut(&mut mc).unwrap().report;
            r.ready_for_japanese_play = true;
            r.ready_for_english_play = true;
            r.clarity.installed = true;
            r.clarity.version_update = Some("6.9.0".into());
            r.clarity.game_mods_populated = true;
            r.dependencies.gamescope = Some(PathBuf::from("/usr/bin/gamescope"));
        }
        s.check = Some(mc);
        let _ = s.update(Message::BannersLoaded(loaded));

        let size = crate::INITIAL_SIZE;
        let pixels = Size::new(size.width as u32, size.height as u32);
        let bounds = Rectangle::with_size(size);
        let viewport = iced_tiny_skia::graphics::Viewport::with_physical_size(pixels, 1.0);
        let t = s.style();
        let theme = t.iced_theme();
        let style = iced_renderer::Style {
            text_color: t.ivory,
        };
        #[cfg(feature = "wgpu")]
        let mut renderer =
            iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(Font::DEFAULT, 14.into()));
        #[cfg(not(feature = "wgpu"))]
        let mut renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, 14.into());
        let app = App::Ready(Box::new(s));
        let mut view = app.view();
        let mut tree = Tree::new(view.as_widget());
        let layout =
            view.as_widget_mut()
                .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
        let mut messages = Vec::new();
        let mut shell = iced::advanced::Shell::new(&mut messages);
        view.as_widget_mut().update(
            &mut tree,
            &iced::Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            )),
            iced::advanced::Layout::new(&layout),
            mouse::Cursor::Unavailable,
            &renderer,
            &mut iced::advanced::clipboard::Null,
            &mut shell,
            &bounds,
        );
        view.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &style,
            iced::advanced::Layout::new(&layout),
            mouse::Cursor::Unavailable,
            &bounds,
        );
        #[cfg(feature = "wgpu")]
        let rgba = match &mut renderer {
            iced::Renderer::Secondary(tiny) => {
                iced_tiny_skia::window::compositor::screenshot(tiny, &viewport, t.canvas)
            }
            _ => panic!("expected tiny-skia renderer"),
        };
        #[cfg(not(feature = "wgpu"))]
        let rgba =
            iced_tiny_skia::window::compositor::screenshot(&mut renderer, &viewport, t.canvas);
        let mut file = fs::File::create(out_dir.join("home_live_banners.ppm")).unwrap();
        writeln!(file, "P6\n{} {}\n255", pixels.width, pixels.height).unwrap();
        let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
        for px in rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
        }
        file.write_all(&rgb).unwrap();
    }

    #[test]
    fn provider_filter_does_not_dirty_saved_and_return_home_requires_saved_game() {
        let (_tmp, _, mut s) = fixture();
        s.saved = true;
        assert!(!s.can_return_home());
        let _ = s.update(Message::ProviderFilter(ProviderFilter::Local));
        assert_eq!(s.provider_filter, ProviderFilter::Local);
        assert!(s.saved);
        game_files(&s.profile().prefix_dir);
        s.check = Some(fake_check(&s));
        assert!(s.can_return_home());
        s.saved = false;
        assert!(!s.can_return_home());
        s.saved = true;
        s.scanning = true;
        assert!(!s.can_return_home());
    }

    #[cfg(feature = "tiny-skia")]
    #[test]
    #[ignore]
    fn render_ui_audit_snapshots() {
        use iced::{
            Font, Rectangle, Size,
            advanced::{layout::Limits, renderer as iced_renderer, widget::Tree},
            mouse,
        };
        use std::io::Write;

        let Some(out_dir) = std::env::var_os("DEWDROP_SNAPSHOT_DIR")
            .or_else(|| std::env::var_os("DQXPENGUIN_SNAPSHOT_DIR"))
        else {
            return;
        };
        let out_dir = PathBuf::from(out_dir);
        fs::create_dir_all(&out_dir).unwrap();
        load_embedded_fonts();

        let render_at_scale = |name: &str, state: &Setup, size: Size, scale: f32| {
            let pixels = Size::new(size.width as u32, size.height as u32);
            let logical = Size::new(size.width / scale, size.height / scale);
            let bounds = Rectangle::with_size(logical);
            let viewport = iced_tiny_skia::graphics::Viewport::with_physical_size(pixels, scale);
            let t = state.style();
            let theme = t.iced_theme();
            let style = iced_renderer::Style {
                text_color: t.ivory,
            };
            #[cfg(feature = "wgpu")]
            let mut renderer =
                iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(Font::DEFAULT, 14.into()));
            #[cfg(not(feature = "wgpu"))]
            let mut renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, 14.into());
            let app = App::Ready(Box::new(state.clone()));
            let mut view = app.view();
            let mut tree = Tree::new(view.as_widget());
            let layout = view.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &Limits::new(Size::ZERO, logical),
            );
            let mut messages = Vec::new();
            let mut shell = iced::advanced::Shell::new(&mut messages);
            view.as_widget_mut().update(
                &mut tree,
                &iced::Event::Window(iced::window::Event::RedrawRequested(
                    std::time::Instant::now(),
                )),
                iced::advanced::Layout::new(&layout),
                mouse::Cursor::Unavailable,
                &renderer,
                &mut iced::advanced::clipboard::Null,
                &mut shell,
                &bounds,
            );
            view.as_widget().draw(
                &tree,
                &mut renderer,
                &theme,
                &style,
                iced::advanced::Layout::new(&layout),
                mouse::Cursor::Unavailable,
                &bounds,
            );
            #[cfg(feature = "wgpu")]
            let rgba = match &mut renderer {
                iced::Renderer::Secondary(tiny) => {
                    iced_tiny_skia::window::compositor::screenshot(tiny, &viewport, t.canvas)
                }
                _ => panic!("expected tiny-skia renderer"),
            };
            #[cfg(not(feature = "wgpu"))]
            let rgba =
                iced_tiny_skia::window::compositor::screenshot(&mut renderer, &viewport, t.canvas);
            let mut file = fs::File::create(out_dir.join(format!("{name}.ppm"))).unwrap();
            writeln!(file, "P6\n{} {}\n255", pixels.width, pixels.height).unwrap();
            let mut rgb = Vec::with_capacity((pixels.width * pixels.height * 3) as usize);
            for px in rgba.as_chunks::<4>().0 {
                rgb.extend_from_slice(&px[..3]);
            }
            file.write_all(&rgb).unwrap();
        };
        let render_at = |name: &str, state: &Setup, size: Size| {
            render_at_scale(name, state, size, state.profile().ui_scale.factor());
        };
        let render_one = |name: &str, state: &Setup| {
            render_at(name, state, Size::new(1280., 800.));
        };

        let (tmp, _, base) = fixture();
        let alt = tmp.path().join("detected-prefix");
        game_files(&alt);
        let alt_install = detect_dqx_in_prefix(&alt).unwrap().unwrap();
        let discovered = vec![DiscoveredInstall {
            prefix_dir: alt,
            installation: alt_install,
            easy_play_detected: true,
        }];

        // Wizard Step 1: auto-discovered install promoted above default empty folder.
        let mut s1 = base.clone();
        s1.screen = Screen::Wizard;
        s1.step = Step::Folder;
        let mut c1 = fake_check(&s1);
        Arc::get_mut(&mut c1).unwrap().discovered = Some(discovered.clone());
        Arc::get_mut(&mut c1)
            .unwrap()
            .report
            .dependencies
            .disk_status = DiskSpaceStatus::Sufficient;
        Arc::get_mut(&mut c1)
            .unwrap()
            .report
            .dependencies
            .available_disk_bytes = Some(866 * (1u64 << 30));
        s1.check = Some(c1);
        render_one("wizard_step1_detected", &s1);

        // Wizard Step 3: English enabled with Recommended provider filter.
        let mut s3 = s1.clone();
        s3.step = Step::Translation;
        let _ = s3.update(Message::Clarity(true));
        s3.provider_filter = ProviderFilter::Recommended;
        render_one("wizard_step3_translation", &s3);

        // Wizard Step 4: split System compatibility and Game folder cards.
        let mut s4 = s1.clone();
        s4.step = Step::Check;
        let mut c4 = fake_check(&s4);
        {
            let inner = Arc::get_mut(&mut c4).unwrap();
            inner.discovered = Some(discovered.clone());
            inner.report.dependencies.multi_gpu_detected = true;
            inner.report.dependencies.ja_jp_locale = true;
            inner.report.dependencies.disk_status = DiskSpaceStatus::Sufficient;
            inner.report.dependencies.available_disk_bytes = Some(866 * (1u64 << 30));
            inner.report.dependencies.gpus = vec![
                "03:00.0 VGA compatible controller: Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070/9070 XT/9070 GRE] (rev c0)".into(),
                "0f:00.0 VGA compatible controller: Advanced Micro Devices, Inc. [AMD/ATI] Raphael (rev c1)".into(),
            ];
        }
        s4.check = Some(c4);
        render_one("wizard_step4_check", &s4);

        // Wizard Step 5: upgraded Japanese Button Guide.
        let mut s5 = s1.clone();
        game_files(&s5.profile().prefix_dir);
        s5.saved = true;
        s5.step = Step::Install;
        s5.check = Some(fake_check(&s5));
        s5.guide = Guide::Installer;
        render_one("wizard_step5_guide", &s5);

        // Prepare realistic game-present state for main screens.
        let mut main = base.clone();
        game_files(&main.profile().prefix_dir);
        let saves_dir = main
            .profile()
            .prefix_dir
            .join("drive_c/users/player/Documents/My Games/DRAGON QUEST X");
        fs::create_dir_all(&saves_dir).unwrap();
        fs::write(saves_dir.join("save0"), b"local").unwrap();
        main.saved = true;
        let mut mc = fake_check(&main);
        {
            let r = &mut Arc::get_mut(&mut mc).unwrap().report;
            r.ready_for_japanese_play = true;
            r.ready_for_english_play = true;
            r.clarity.installed = true;
            r.clarity.version_update = Some("2.4.1".into());
            r.dependencies.multi_gpu_detected = true;
            r.dependencies.gamescope = Some(PathBuf::from("/usr/bin/gamescope"));
            r.dependencies.gpus = vec![
                "03:00.0 VGA compatible controller: Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070/9070 XT/9070 GRE] (rev c0)".into(),
                "0f:00.0 VGA compatible controller: Advanced Micro Devices, Inc. [AMD/ATI] Raphael (rev c1)".into(),
            ];
            Arc::get_mut(&mut mc).unwrap().discovered = Some(discovered);
        }
        main.check = Some(mc);

        // Home (English enabled + Easy Play Learn more expanded).
        let mut home_en = main.clone();
        home_en.screen = Screen::Home;
        home_en
            .config
            .profiles
            .get_mut("default")
            .unwrap()
            .clarity_enabled = true;
        home_en.expanded_help = Some(HelpTopic::EasyPlay);
        render_one("home_english", &home_en);
        render_one("home_pack_update_available", &recovery_home(&main, false));
        render_one("home_post_game_patch", &recovery_home(&main, true));
        let mut home_default = recovery_home(&main, true);
        home_default.game_just_updated = None;
        render_at("home_default_1000x800", &home_default, crate::INITIAL_SIZE);
        let mut home_scaled = home_default.clone();
        home_scaled.edit().ui_scale = UiScale::Large;
        home_scaled.saved = true;
        render_at(
            "home_scale_125_1280x800",
            &home_scaled,
            Size::new(1280., 800.),
        );
        render_at(
            "home_pack_update_1000x800",
            &recovery_home(&main, false),
            crate::INITIAL_SIZE,
        );

        let mut materia = recovery_home(&main, false);
        let profile = materia.edit();
        profile.ui_theme = UiTheme::MateriaBlue;
        profile.ui_frame = UiWindowFrame::ClassicBevel;
        profile.ui_headings = UiHeadingStyle::RetroMono;
        materia.saved = true;
        render_at(
            "theme_materia_blue_home_1000x800",
            &materia,
            crate::INITIAL_SIZE,
        );

        for (name, preset, headings) in [
            (
                "theme_mako_emerald_home",
                UiTheme::MakoEmerald,
                UiHeadingStyle::ModernSans,
            ),
            (
                "theme_royal_crimson_home",
                UiTheme::RoyalCrimson,
                UiHeadingStyle::ModernSans,
            ),
            (
                "theme_tavern_umber_home",
                UiTheme::TavernUmber,
                UiHeadingStyle::ModernSans,
            ),
            (
                "theme_classic_retro_home",
                UiTheme::ClassicRetro,
                UiHeadingStyle::RetroMono,
            ),
        ] {
            let mut state = home_default.clone();
            let profile = state.edit();
            profile.ui_theme = preset;
            profile.ui_frame = UiWindowFrame::ClassicBevel;
            profile.ui_headings = headings;
            state.saved = true;
            render_one(name, &state);
        }

        materia.screen = Screen::Settings;
        materia.edit().clarity_enabled = false;
        materia.saved = true;
        render_one("theme_settings_appearance", &materia);

        let mut materia_dot = recovery_home(&main, false);
        let profile = materia_dot.edit();
        profile.ui_theme = UiTheme::MateriaBlue;
        profile.ui_frame = UiWindowFrame::ClassicBevel;
        profile.ui_headings = UiHeadingStyle::DotGothic;
        profile.ui_pixel_font = false;
        materia_dot.saved = true;
        render_at(
            "theme_materia_blue_dotgothic_home",
            &materia_dot,
            crate::INITIAL_SIZE,
        );

        let mut twilight_dot = home_default.clone();
        twilight_dot.edit().ui_headings = UiHeadingStyle::DotGothic;
        twilight_dot.edit().ui_pixel_font = false;
        twilight_dot.saved = true;
        render_one("theme_twilight_dotgothic_home", &twilight_dot);

        let mut settings_dot = materia.clone();
        settings_dot.edit().ui_headings = UiHeadingStyle::DotGothic;
        settings_dot.edit().ui_pixel_font = false;
        settings_dot.saved = true;
        render_one("theme_settings_dotgothic", &settings_dot);

        let mut s5_dot = s5.clone();
        s5_dot.edit().ui_headings = UiHeadingStyle::DotGothic;
        s5_dot.edit().ui_pixel_font = false;
        s5_dot.saved = true;
        render_one("wizard_step5_guide_dotgothic", &s5_dot);

        let mut materia_full = materia_dot.clone();
        materia_full.edit().ui_pixel_font = true;
        materia_full.saved = true;
        render_at(
            "theme_materia_blue_full_dotgothic_home",
            &materia_full,
            crate::INITIAL_SIZE,
        );

        let mut twilight_full = twilight_dot.clone();
        twilight_full.edit().ui_pixel_font = true;
        twilight_full.saved = true;
        render_one("theme_twilight_full_dotgothic_home", &twilight_full);

        let mut settings_full = settings_dot.clone();
        settings_full.edit().ui_pixel_font = true;
        settings_full.saved = true;
        render_one("theme_settings_full_dotgothic", &settings_full);

        let mut settings_adv = settings_dot.clone();
        settings_adv.advanced = true;
        settings_adv.saved = true;
        render_at(
            "theme_settings_advanced_typography",
            &settings_adv,
            Size::new(1280., 2600.),
        );

        let mut s5_full = s5_dot.clone();
        s5_full.edit().ui_pixel_font = true;
        s5_full.saved = true;
        render_one("wizard_step5_guide_full_dotgothic", &s5_full);

        // Home (Japanese-only hero + compact English opt-in card).
        let mut home_jp = main.clone();
        home_jp.screen = Screen::Home;
        home_jp
            .config
            .profiles
            .get_mut("default")
            .unwrap()
            .clarity_enabled = false;
        render_one("home_japanese", &home_jp);

        // Settings (friendly GPU names, provider note, Gamescope help).
        let mut settings = main.clone();
        settings.screen = Screen::Settings;
        settings
            .config
            .profiles
            .get_mut("default")
            .unwrap()
            .clarity_enabled = true;
        settings
            .config
            .profiles
            .get_mut("default")
            .unwrap()
            .translation_provider = TranslationProviderKind::Ollama;
        settings.expanded_help = Some(HelpTopic::Gamescope);
        render_one("settings", &settings);

        // Diagnostics empty state.
        let mut diag = main.clone();
        diag.screen = Screen::Diagnostics;
        diag.preview = None;
        render_one("diagnostics_empty", &diag);

        // Uninstall with Easy Play warning + scope summary.
        let mut uninstall = main.clone();
        uninstall.screen = Screen::Uninstall;
        render_one("uninstall", &uninstall);
    }
}
