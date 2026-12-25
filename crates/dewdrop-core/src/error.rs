use std::{io, path::PathBuf};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid session transition from {from:?} via {event:?}")]
    InvalidSessionTransition {
        from: crate::session::SessionState,
        event: crate::session::SessionEvent,
    },
    #[error("Game/DQXConfig.exe is missing in {prefix}")]
    ConfigUtilityMissing { prefix: PathBuf },
    #[error("session process failed (exit code {status:?})")]
    SessionFailed { status: Option<i32> },
    #[error("could not run {program}: {source}")]
    Spawn { program: PathBuf, source: io::Error },
    #[error("invalid launch request: {0}")]
    InvalidLaunch(&'static str),
    #[error("unapproved download URL or redirect")]
    InvalidDownloadUrl,
    #[error("Clarity download failed: {0}")]
    ClarityDownload(reqwest::Error),
    #[error("invalid Clarity release tag")]
    InvalidClarityTag,
    #[error("unexpected Clarity release layout")]
    InvalidClarityLayout,
    #[error("Clarity executable missing at {0}")]
    ClarityMissing(PathBuf),
    #[error("invalid CLPK: {0}")]
    InvalidClpk(&'static str),
    #[error("runtime download failed: {0}")]
    Download(reqwest::Error),
    #[error("runtime archive size differs from the pinned {0} bytes")]
    DownloadSize(u64),
    #[error("trial download failed: {0}")]
    TrialDownload(reqwest::Error),
    #[error("trial archive exceeds the {limit} byte safety limit")]
    TrialTooLarge { limit: u64 },
    #[error("trial installer unavailable at {0}. Supply a trial ZIP or download it again")]
    TrialInstallerMissing(PathBuf),
    #[error("expected a regular, non-symlink .exe installer at {0}")]
    InvalidInstaller(PathBuf),
    #[error("DQX base game not installed in {prefix}")]
    BaseGameNotInstalled { prefix: PathBuf },
    #[error("DQX installer failed (exit code {status:?})")]
    InstallerFailed { status: Option<i32> },
    #[error(
        "installer exited without Boot/DQXBoot.exe and Game/DQXGame.exe in the default installation directory in {prefix}"
    )]
    InstallationNotDetected { prefix: PathBuf },
    #[error(
        "insufficient disk space: {available_bytes} bytes available, {required_bytes} bytes (48 GiB) required"
    )]
    InsufficientDiskSpace {
        available_bytes: u64,
        required_bytes: u64,
    },
    #[error("invalid or unavailable runtime: {0}")]
    InvalidRuntime(String),
    #[error("invalid runtime layout at {0}")]
    InvalidRuntimeLayout(PathBuf),
    #[error("no previous Proton runtime to restore")]
    NoPreviousProton,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("invalid or unavailable path: {0}")]
    InvalidPath(PathBuf),
    #[error("prefix already in use: {path}")]
    PrefixLocked { path: PathBuf },
    #[error("wineboot --init failed (exit code {status:?})")]
    PrefixInitFailed { status: Option<i32> },
    #[error("no Wine or Proton metadata found in {path}")]
    EmptyPrefix { path: PathBuf },
    #[error("invalid prefix snapshot: {0}")]
    InvalidSnapshot(&'static str),
    #[error("prefix metadata file exceeds the size limit: {path}")]
    PrefixFileTooLarge { path: PathBuf },
    #[error(
        "Local DQX data found at {path}. Deleting this prefix will permanently erase unregistered Easy Play characters. Explicit confirmation required."
    )]
    EasyPlayDataPresent { path: PathBuf },
    #[error("expected {0} hexadecimal digits")]
    InvalidDigest(usize),
    #[error("digest mismatch: expected {expected}, got {actual}")]
    DigestMismatch { expected: String, actual: String },
    #[error("unsupported archive format")]
    UnsupportedArchive,
    #[error("unsafe archive entry: {0:?}")]
    UnsafeArchiveEntry(PathBuf),
    #[error("archive exceeds the {0} limit")]
    ArchiveLimitExceeded(&'static str),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Walk(#[from] walkdir::Error),
    #[error("invalid configuration: {0}")]
    InvalidConfig(&'static str),
    #[error("cannot load config ({primary_error}) or backup ({backup_error})")]
    CorruptConfig {
        primary_error: Box<CoreError>,
        backup_error: Box<CoreError>,
    },
    #[error("JSON serialization failed")]
    Json(#[from] serde_json::Error),
    #[error("TOML serialization failed")]
    Toml(#[from] toml::ser::Error),
}
