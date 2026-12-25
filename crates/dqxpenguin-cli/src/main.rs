#![forbid(unsafe_code)]

mod commands;

use std::{path::PathBuf, process::ExitCode};

use clap::{Args, Parser, Subcommand};
use dqxpenguin_core::logging::init_logging;
use tracing::error;

#[derive(Parser)]
#[command(
    version,
    about = "Manage DQX installations, settings, runtimes, prefixes and local archives"
)]
struct Cli {
    #[arg(short, long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check game, runtime and translation readiness without changing the prefix.
    Check {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        json: bool,
    },
    /// Preview or save privacy-filtered diagnostics.
    Diagnostics {
        #[command(subcommand)]
        action: DiagnosticsAction,
    },
    /// Open the official launcher for updates.
    Update {
        #[command(flatten)]
        target: Target,
        /// Skip the restart prompt when DQXBoot exits.
        #[arg(long)]
        no_relaunch_prompt: bool,
    },
    /// Open the official DQX configuration utility.
    ConfigTool(Target),
    /// Launch DQX using the profile's language unless overridden.
    Play(PlayArgs),
    /// Permanently delete a managed prefix, including the game and local saves.
    Uninstall {
        profile: String,
        /// Accept permanent loss of unregistered Easy Play characters.
        #[arg(long)]
        confirm_easy_play_loss: bool,
    },
    /// Inspect translation providers and packs or manage isolated Clarity.
    Clarity {
        #[command(subcommand)]
        action: ClarityAction,
    },
    /// Detect DQX or run an interactive installer.
    Game {
        #[command(subcommand)]
        action: GameAction,
    },
    /// Check host dependencies or manage prefix metadata.
    Prefix {
        #[command(subcommand)]
        action: PrefixAction,
    },
    /// Inspect or install compatibility runtimes.
    Runtime {
        #[command(subcommand)]
        action: RuntimeAction,
    },
    /// Print the XDG directories and sandbox type.
    Paths {
        #[arg(long)]
        json: bool,
    },
    /// Manage non-secret preferences.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Compare the file with one expected hexadecimal digest.
    VerifyHash {
        file: PathBuf,
        #[command(flatten)]
        digest: ExpectedDigest,
    },
    /// Extract ZIP, TAR, TAR.GZ or TAR.XZ to a new directory.
    Extract {
        archive: PathBuf,
        dest: PathBuf,
        /// Permit internal relative links in trusted runtime TARs only.
        #[arg(long)]
        allow_relative_symlinks: bool,
    },
}

#[derive(Args, Default)]
struct Target {
    /// Use this profile's settings instead of the active profile.
    #[arg(long, value_name = "NAME")]
    profile: Option<String>,
    /// Override the profile's prefix directory for this command.
    #[arg(long, value_name = "DIR")]
    prefix: Option<PathBuf>,
}

#[derive(Args)]
struct PlayArgs {
    #[command(flatten)]
    target: Target,
    /// Start the official Japanese launcher.
    #[arg(long, conflicts_with_all = ["english", "autorun"])]
    jp: bool,
    /// Start Clarity. Enable SimultaneousLaunch in Clarity to start DQX.
    #[arg(long)]
    english: bool,
    /// Invoke Clarity's configured Run action (English mode only).
    #[arg(long)]
    autorun: bool,
    /// Run in Gamescope at 1280×800.
    #[arg(long)]
    gamescope: bool,
    /// Select a DXVK device by part of its name.
    #[arg(long, value_name = "SUBSTR")]
    dxvk_device: Option<String>,
    /// Set DRI_PRIME for this launch.
    #[arg(long, value_name = "VAL")]
    dri_prime: Option<String>,
    /// Use WineD3D in Proton.
    #[arg(long)]
    wined3d: bool,
    /// Enable Proton logging in the launcher logs directory.
    #[arg(long)]
    proton_log: bool,
    /// Skip the restart prompt when DQXBoot exits.
    #[arg(long)]
    no_relaunch_prompt: bool,
}

#[derive(Subcommand)]
enum DiagnosticsAction {
    /// Show a report without saving it.
    Preview {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        json: bool,
    },
    /// Print the preview and save the same report to a private file.
    Export {
        output: PathBuf,
        #[command(flatten)]
        target: Target,
        /// Defaults to JSON for .json filenames and text otherwise.
        #[arg(long, value_enum)]
        format: Option<ReportFormat>,
        /// Replace an existing regular file.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ReportFormat {
    Text,
    Json,
}

#[derive(Subcommand)]
enum ClarityAction {
    /// List supported translation backends without reading Clarity settings.
    Providers {
        #[arg(long)]
        json: bool,
    },
    /// Check GitHub for newer DQXClarity or English language pack releases without modifying files.
    CheckUpdates {
        #[arg(long, value_name = "DIR")]
        prefix: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Rebuild Game/mods from the sole installed en.clpk language pack.
    SyncMods {
        #[arg(long, value_name = "DIR")]
        prefix: Option<PathBuf>,
    },
    /// Inspect the active profile or the specified prefix without modifying it.
    Status {
        #[arg(long, value_name = "DIR")]
        prefix: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Read a CLPK header and ZIP directory without extracting anything.
    InspectPack {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Install or update Clarity without running it.
    Install {
        #[arg(long, value_name = "DIR")]
        prefix: Option<PathBuf>,
        #[arg(long, value_name = "PATH")]
        local_zip: Option<PathBuf>,
        #[arg(long)]
        tag: Option<String>,
    },
}

#[derive(Subcommand)]
enum GameAction {
    /// Look for DQX without changing the installation or prefix.
    Detect {
        #[arg(long, value_name = "DIR", conflicts_with = "dir")]
        prefix: Option<PathBuf>,
        /// Installation root containing Boot and Game.
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Run the official free trial installer. Keep its default destination.
    Install {
        #[arg(long)]
        profile: Option<String>,
        /// Use an existing official trial ZIP instead of downloading.
        #[arg(long)]
        installer_zip: Option<PathBuf>,
        /// Use only local or cached installer files.
        #[arg(long)]
        skip_download: bool,
        /// Continue even if less than 48 GiB is free.
        #[arg(long)]
        force_low_disk: bool,
    },
    /// Run a trusted Setup.exe or DQXVerNInstaller.exe in an existing DQX prefix.
    Expand {
        installer_exe: PathBuf,
        #[arg(long)]
        profile: Option<String>,
    },
}

#[derive(Subcommand)]
enum PrefixAction {
    /// Inspect host dependencies and optionally scan a prefix for local saves.
    Check {
        #[arg(long, value_name = "DIR")]
        prefix: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Back up registry and runtime metadata only. Excludes saves and game files.
    Snapshot {
        profile: String,
        #[arg(long, value_name = "DIR")]
        prefix: Option<PathBuf>,
        #[arg(long)]
        runtime_id: Option<String>,
    },
    /// List metadata snapshots, newest first.
    Snapshots {
        profile: String,
        #[arg(long)]
        json: bool,
    },
    /// Verify a snapshot and replace the saved registry and metadata files.
    Restore {
        profile: String,
        snapshot_id: String,
        #[arg(long, value_name = "DIR")]
        prefix: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum RuntimeAction {
    /// List pinned runtime releases.
    Catalog {
        #[arg(long)]
        json: bool,
    },
    /// Inspect the host without creating a prefix or downloading runtimes.
    Detect {
        #[arg(long)]
        json: bool,
    },
    /// Download, verify and activate a pinned runtime.
    Install { id: String },
    /// Switch back to the previous Proton build.
    Rollback,
}

#[derive(Args)]
#[group(required = true, multiple = false)]
struct ExpectedDigest {
    #[arg(long)]
    sha256: Option<String>,
    #[arg(long)]
    sha512: Option<String>,
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Write a default UMU profile.
    Init {
        /// Replace an existing configuration.
        #[arg(long)]
        force: bool,
    },
    /// Print the validated configuration as TOML.
    Show,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Err(e) = init_logging(cli.verbose) {
        eprintln!("Logging failed: {e}");
        return ExitCode::FAILURE;
    }
    match commands::run(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!(error = %e, "command failed");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostics_arguments() {
        let parse = |args: &[&str]| {
            Cli::try_parse_from(
                ["cli", "diagnostics"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
        };
        for args in [
            &["preview"][..],
            &[
                "preview",
                "--profile",
                "trial",
                "--prefix",
                "/tmp/test",
                "--json",
            ],
            &["export", "report.JSON"],
            &[
                "export",
                "report",
                "--format",
                "text",
                "--force",
                "--profile",
                "trial",
                "--prefix",
                "/tmp/test",
            ],
            &["export", "report", "--format", "json"],
        ] {
            parse(args).unwrap();
        }
        for args in [
            &["export"][..],
            &["export", "report", "--format", "zip"],
            &["preview", "--force"],
        ] {
            assert!(parse(args).is_err());
        }
    }

    #[test]
    fn workflow_arguments() {
        for args in [
            &[
                "check",
                "--profile",
                "trial",
                "--prefix",
                "/tmp/test",
                "--json",
            ][..],
            &["update", "--profile", "trial", "--no-relaunch-prompt"],
            &["config-tool", "--prefix", "/tmp/test"],
            &["play"],
            &["play", "--jp", "--no-relaunch-prompt"],
            &[
                "play",
                "--english",
                "--autorun",
                "--gamescope",
                "--dxvk-device",
                "9070",
                "--dri-prime",
                "1",
                "--wined3d",
                "--proton-log",
            ],
            &["uninstall", "trial"],
            &["uninstall", "trial", "--confirm-easy-play-loss"],
        ] {
            Cli::try_parse_from(["cli"].into_iter().chain(args.iter().copied())).unwrap();
        }
        for conflict in ["--english", "--autorun"] {
            assert!(Cli::try_parse_from(["cli", "play", "--jp", conflict]).is_err());
        }
        assert!(Cli::try_parse_from(["cli", "uninstall"]).is_err());
        assert!(
            Cli::try_parse_from(["cli", "uninstall", "trial", "--prefix", "/tmp/test"]).is_err()
        );
    }

    #[test]
    fn clarity_arguments() {
        for argv in [
            &["providers", "--json"][..],
            &["check-updates"],
            &["check-updates", "--prefix", "prefix"],
            &["check-updates", "--json"],
            &["check-updates", "--prefix", "prefix", "--json"],
            &["sync-mods"],
            &["sync-mods", "--prefix", "prefix"],
            &["status", "--prefix", "prefix", "--json"],
            &["inspect-pack", "pack.clpk", "--json"],
            &[
                "install",
                "--prefix",
                "prefix",
                "--local-zip",
                "release.zip",
                "--tag",
                "v1",
            ],
        ] {
            Cli::try_parse_from(["cli", "clarity"].into_iter().chain(argv.iter().copied()))
                .unwrap();
        }
    }

    #[test]
    fn game_arguments() {
        assert!(
            Cli::try_parse_from(["cli", "game", "detect", "--prefix", "a", "--dir", "b"]).is_err()
        );
        for argv in [
            &["detect", "--dir", "game", "--json"][..],
            &["detect"],
            &[
                "install",
                "--profile",
                "trial",
                "--installer-zip",
                "trial.zip",
                "--skip-download",
                "--force-low-disk",
            ],
            &["expand", "Setup.exe", "--profile", "trial"],
        ] {
            assert!(
                Cli::try_parse_from(["cli", "game"].into_iter().chain(argv.iter().copied()))
                    .is_ok()
            );
        }
    }

    #[test]
    fn require_exactly_one_digest() {
        let args = ["cli", "verify-hash", "file"];
        assert!(Cli::try_parse_from(args).is_err());
        assert!(
            Cli::try_parse_from(args.into_iter().chain(["--sha256", "a", "--sha512", "b"]))
                .is_err()
        );
        for opt in ["--sha256", "--sha512"] {
            assert!(Cli::try_parse_from(args.into_iter().chain([opt, "a"])).is_ok());
        }
    }
}
