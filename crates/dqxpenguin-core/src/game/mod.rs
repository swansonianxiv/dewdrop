//! Detect and interactively install the official Windows client.
pub mod detect;
pub mod installer;

pub use detect::{DQX_WIN_GAME_DIR, DetectedInstallation, detect_dqx_at, detect_dqx_in_prefix};
pub use installer::{
    DQX_TRIAL_BASELINE_BYTES, DQX_TRIAL_MAX_DOWNLOAD_BYTES, DQX_TRIAL_URL, InstallCoordinator,
    InstallLaunchOptions, TrialDownloadResult,
};
