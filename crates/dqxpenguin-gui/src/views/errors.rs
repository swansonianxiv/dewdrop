use dqxpenguin_core::{
    CoreError,
    diagnostics::{DiagnosticErrorCategory, SanitizedErrorEntry},
};

#[derive(Debug)]
pub struct UserError {
    pub title: &'static str,
    pub explanation: &'static str,
    pub remediation: &'static str,
    pub category: DiagnosticErrorCategory,
    pub exit_code: Option<i32>,
}

impl UserError {
    pub fn from_core_error(error: &CoreError) -> Self {
        use CoreError::*;
        let entry = SanitizedErrorEntry::from_core_error(error);
        let (title, explanation, remediation) = match error {
            PrefixLocked { .. } => (
                "Game folder in use",
                "Another session is using this folder.",
                "Close game and installer windows, then retry.",
            ),
            EasyPlayDataPresent { .. } => (
                "Local saves detected",
                "Removal would permanently erase unregistered Easy Play characters.",
                "Register your characters or back up your saves before continuing.",
            ),
            InsufficientDiskSpace { .. } => (
                "Not enough disk space",
                "The game needs at least 48 GiB.",
                "Free up space or choose another drive.",
            ),
            InvalidInstaller(_) | TrialInstallerMissing(_) => (
                "Installer unavailable",
                "The selected installer is missing or unsafe.",
                "Choose a fresh copy from Square Enix.",
            ),
            InstallerFailed { .. } | PrefixInitFailed { .. } => (
                "Setup stopped",
                "The installer or compatibility engine closed with an error.",
                "Check disk space and the selected engine, then retry setup.",
            ),
            BaseGameNotInstalled { .. } | InstallationNotDetected { .. } => (
                "Game not found",
                "The base game files are missing.",
                "Open Setup to select the correct folder or install the game.",
            ),
            ConfigUtilityMissing { .. } => (
                "Config tool missing",
                "DQXConfig is unavailable.",
                "Run Update Game to check for missing files.",
            ),
            InvalidRuntime(_) | InvalidRuntimeLayout(_) | NoPreviousProton => (
                "Engine unavailable",
                "The selected compatibility engine is missing or incomplete.",
                "Open Advanced in Settings and select an installed engine.",
            ),
            InvalidSnapshot(_) | EmptyPrefix { .. } | PrefixFileTooLarge { .. } => (
                "Metadata unavailable",
                "The game folder or snapshot has missing or invalid metadata.",
                "Check the selected folder or try a different snapshot.",
            ),
            InvalidClpk(_) => (
                "Unreadable language pack",
                "This pack is damaged or unsupported.",
                "Choose a trusted .clpk file.",
            ),
            ClarityMissing(_) | InvalidClarityLayout | InvalidClarityTag => (
                "DQXClarity unavailable",
                "The translation tool is missing or incomplete.",
                "Install or update DQXClarity, or play in Japanese.",
            ),
            InvalidDownloadUrl | ClarityDownload(_) | TrialDownload(_) | Download(_) => (
                "Download stopped",
                "The source was unavailable or blocked for safety.",
                "Check your connection and retry from DQXPenguin.",
            ),
            DownloadSize(_)
            | TrialTooLarge { .. }
            | InvalidDigest(_)
            | DigestMismatch { .. }
            | UnsupportedArchive
            | UnsafeArchiveEntry(_)
            | ArchiveLimitExceeded(_)
            | Zip(_) => (
                "File rejected",
                "The file failed a safety or integrity check.",
                "Get a fresh copy from the original source.",
            ),
            InvalidConfig(_) | CorruptConfig { .. } | Json(_) | Toml(_) => (
                "Settings unavailable",
                "Launcher settings or saved state could not be processed.",
                "Check your configuration and backup before retrying.",
            ),
            SessionFailed { .. } => (
                "Session stopped",
                "The program closed with an error.",
                "Try Update Game, then launch the official Japanese client.",
            ),
            InvalidLaunch(
                "Sync requires en.clpk as the only language pack."
                | "Install DragonHook before syncing English mods.",
            ) => (
                "English menus could not be refreshed",
                "Refreshing menus requires DragonHook and English as the only installed pack.",
                "Check Game and Language in DQXClarity Settings, then click Refresh Status.",
            ),
            Spawn { .. } | InvalidLaunch(_) | InvalidSessionTransition { .. } => (
                "Launch failed",
                "A required program could not start.",
                "Check the selected engine and Gamescope settings.",
            ),
            InvalidPath(_) | Io(_) | Walk(_) => (
                "File unavailable",
                "The file or folder could not be accessed safely.",
                "Check permissions and free space. Avoid symbolic links.",
            ),
        };
        Self {
            title,
            explanation,
            remediation,
            category: entry.category,
            exit_code: entry.exit_code,
        }
    }

    pub fn message(&self) -> String {
        let code = self
            .exit_code
            .map(|n| format!(" (exit code {n})"))
            .unwrap_or_default();
        format!(
            "{}{code}\n{} {}",
            self.title, self.explanation, self.remediation
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_static_advice_and_exit_codes_reach_the_ui() {
        use CoreError::*;
        use DiagnosticErrorCategory as Kind;
        const SECRET: &str = "/home/private/https://example.invalid/?token=synthetic-secret";
        for (error, category) in [
            (InvalidRuntime(SECRET.into()), Kind::Runtime),
            (
                PrefixLocked {
                    path: SECRET.into(),
                },
                Kind::Prefix,
            ),
            (
                EasyPlayDataPresent {
                    path: SECRET.into(),
                },
                Kind::Prefix,
            ),
            (InvalidClpk(SECRET), Kind::Clarity),
            (InvalidConfig(SECRET), Kind::Configuration),
            (InvalidLaunch(SECRET), Kind::Session),
            (UnsafeArchiveEntry(SECRET.into()), Kind::Archive),
            (Io(std::io::Error::other(SECRET)), Kind::Storage),
            (InvalidInstaller(SECRET.into()), Kind::Game),
            (InvalidDownloadUrl, Kind::Download),
        ] {
            let mapped = UserError::from_core_error(&error);
            assert_eq!(mapped.category, category);
            assert!(!mapped.remediation.is_empty());
            for term in ["/home", "https:", "token", "synthetic-secret"] {
                assert!(!mapped.message().contains(term));
            }
        }
        assert!(
            UserError::from_core_error(&SessionFailed { status: Some(42) })
                .message()
                .contains("exit code 42")
        );
    }
}
