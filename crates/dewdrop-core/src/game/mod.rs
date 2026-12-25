//! Detect and interactively install the official Windows client.
pub mod detect;
pub mod installer;

pub use detect::{
    DQX_WIN_GAME_DIR, DetectedInstallation, DiscoveredInstall, PrefixSelection, detect_dqx_at,
    detect_dqx_in_prefix, discover_existing_installations, discover_installations_in_roots,
    resolve_prefix_selection,
};
pub use installer::{
    DQX_TRIAL_BASELINE_BYTES, DQX_TRIAL_MAX_DOWNLOAD_BYTES, DQX_TRIAL_URL, InstallCoordinator,
    InstallLaunchOptions, TrialDownloadResult,
};
