//! Isolated Clarity installation, read-only health checks and launch planning.
pub mod clpk;
pub mod install;
pub mod updates;

use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Duration,
};

use rustix::fs::{Mode, OFlags};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    CoreError, Result,
    config::TranslationProviderKind,
    game::{DQX_WIN_GAME_DIR, DetectedInstallation, detect_dqx_in_prefix},
    paths::{fd_path, is_protected_path, isolated_clarity_dir, open_beneath, open_root},
    runtime::{CompatibilityBackend, LaunchRequest, ProtonVerb, SpawnSpec},
};

pub use clpk::{ClpkDigestStatus, ClpkInspection, inspect_clpk};
pub use install::{
    CLARITY_ENGLISH_PACK_URL, CLARITY_LATEST_ZIP_URL, CLARITY_MAX_ZIP_BYTES, ClarityInstallResult,
    ClarityManager, ENGLISH_PACK_FILE, EnglishPackUpdateResult, EnglishPackUpdateStatus,
    KNOWN_DRAGONHOOK_V690_SHA256,
};
pub use updates::{
    CLARITY_RELEASES_API_URL, ClarityUpdateSummary, ClarityUpstreamRelease,
    evaluate_clarity_updates, fetch_latest_clarity_release, parse_clarity_release_json,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ProviderTier {
    PaidApi,
    FreeApi,
    SelfHostedLocal,
    Diagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranslationProviderInfo {
    pub kind: TranslationProviderKind,
    pub clarity_key: &'static str,
    pub display_name: &'static str,
    pub tier: ProviderTier,
    pub requires_api_key: bool,
    pub supports_custom_endpoint: bool,
    pub default_endpoint: Option<&'static str>,
    pub notes: &'static str,
}

// [CONFIRMED FROM SOURCE] BackendFactory.cs and AppConfig.cs at 618c48bdcdcd554011f8b6de2f23effa3e940159.
pub fn all_translation_providers() -> &'static [TranslationProviderInfo] {
    use ProviderTier::*;
    use TranslationProviderKind as Kind;
    const KEYS: &str = "Clarity stores API keys in plaintext in user_settings.ini.";
    const OPTIONAL: &str = "Depends on the server. Clarity stores optional API keys in plaintext in user_settings.ini.";
    &[
        TranslationProviderInfo {
            kind: Kind::DeepL,
            clarity_key: "deepl",
            display_name: "DeepL",
            tier: PaidApi,
            requires_api_key: true,
            supports_custom_endpoint: false,
            default_endpoint: Some("https://api.deepl.com/v2/translate"),
            notes: KEYS,
        },
        TranslationProviderInfo {
            kind: Kind::OpenAi,
            clarity_key: "chatgpt",
            display_name: "OpenAI",
            tier: PaidApi,
            requires_api_key: true,
            supports_custom_endpoint: false,
            default_endpoint: Some("https://api.openai.com/v1/chat/completions"),
            notes: KEYS,
        },
        TranslationProviderInfo {
            kind: Kind::OpenAiCompatible,
            clarity_key: "openaicompat",
            display_name: "OpenAI compatible",
            tier: SelfHostedLocal,
            requires_api_key: false,
            supports_custom_endpoint: true,
            default_endpoint: Some("http://localhost:8080/v1"),
            notes: OPTIONAL,
        },
        TranslationProviderInfo {
            kind: Kind::GoogleCloud,
            clarity_key: "google",
            display_name: "Google Cloud Translation",
            tier: PaidApi,
            requires_api_key: true,
            supports_custom_endpoint: false,
            default_endpoint: Some("https://translation.googleapis.com/language/translate/v2"),
            notes: KEYS,
        },
        TranslationProviderInfo {
            kind: Kind::GoogleFree,
            clarity_key: "googlefree",
            display_name: "Google Translate (web)",
            tier: FreeApi,
            requires_api_key: false,
            supports_custom_endpoint: false,
            default_endpoint: Some("https://translate.google.com/m"),
            notes: "Uses the mobile translation page.",
        },
        TranslationProviderInfo {
            kind: Kind::GoogleTranslatePa,
            clarity_key: "googletranslatepa",
            display_name: "Google Translate PA",
            tier: FreeApi,
            requires_api_key: false,
            supports_custom_endpoint: false,
            default_endpoint: Some("https://translate.googleapis.com/translate_a/single"),
            notes: "Uses the Google Translate web endpoint.",
        },
        TranslationProviderInfo {
            kind: Kind::LibreTranslate,
            clarity_key: "libretranslate",
            display_name: "LibreTranslate",
            tier: SelfHostedLocal,
            requires_api_key: false,
            supports_custom_endpoint: true,
            default_endpoint: Some("https://libretranslate.com"),
            notes: OPTIONAL,
        },
        TranslationProviderInfo {
            kind: Kind::Yandex,
            clarity_key: "yandex",
            display_name: "Yandex",
            tier: FreeApi,
            requires_api_key: false,
            supports_custom_endpoint: false,
            default_endpoint: Some("https://translate.yandex.net/api/v1/tr.json/translate"),
            notes: "Uses the Android translation endpoint.",
        },
        TranslationProviderInfo {
            kind: Kind::Ollama,
            clarity_key: "ollama",
            display_name: "Ollama",
            tier: SelfHostedLocal,
            requires_api_key: false,
            supports_custom_endpoint: true,
            default_endpoint: Some("http://127.0.0.1:11434"),
            notes: "Use http://127.0.0.1:11434 under Wine. The web pipe times out after 6 s, so slow responses may be lost.",
        },
        TranslationProviderInfo {
            kind: Kind::Echo,
            clarity_key: "echo",
            display_name: "Echo",
            tier: Diagnostic,
            requires_api_key: false,
            supports_custom_endpoint: false,
            default_endpoint: None,
            notes: "Returns the input for testing.",
        },
        TranslationProviderInfo {
            kind: Kind::None,
            clarity_key: "none",
            display_name: "Disabled",
            tier: Diagnostic,
            requires_api_key: false,
            supports_custom_endpoint: false,
            default_endpoint: None,
            notes: "Disables machine translation.",
        },
    ]
}

pub fn provider_info(kind: TranslationProviderKind) -> &'static TranslationProviderInfo {
    all_translation_providers()
        .iter()
        .find(|info| info.kind == kind)
        .expect("every provider has registry metadata")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DragonHookStatus {
    pub installed: bool,
    pub path: PathBuf,
    pub observed_sha256: Option<String>,
    pub matches_v690_reference: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ClarityStatus {
    pub installed: bool,
    pub install_dir: PathBuf,
    pub executable: Option<PathBuf>,
    pub version_update: Option<String>,
    pub dragonhook: Option<DragonHookStatus>,
    pub game_mods_populated: bool,
    pub only_english_pack_present: bool,
    pub english_pack_newer_than_mods: bool,
    pub language_packs: Vec<ClpkInspection>,
    pub warnings: Vec<String>,
}

// Also guard caller-supplied paths (inspect-pack, --local-zip, --prefix).
fn check_path(path: &Path) -> Result<()> {
    if is_protected_path(path, false) {
        return Err(CoreError::InvalidPath(path.into()));
    }
    Ok(())
}

struct Root {
    path: PathBuf,
    fd: File,
}

impl Root {
    fn new(path: &Path) -> Result<Self> {
        check_path(path)?;
        let fd = open_root(path, OFlags::PATH)?;
        // An allowed ancestor alias must not disguise a private directory.
        check_path(&fs::read_link(fd_path(&fd))?)?;
        Ok(Self {
            path: path.into(),
            fd,
        })
    }

    fn prefix(path: &Path) -> Result<Self> {
        let root = Self::new(path)?;
        // UMU may leave an unused pfx -> . alias beside the real drive_c.
        // Never descend through that alias or accept a redirected pfx.
        let pfx = path.join("pfx");
        let drive = path.join("drive_c");
        let direct = root.directory_exists(&drive)?;
        let nested = if direct
            && fs::read_link(fd_path(&root.fd).join("pfx"))
                .is_ok_and(|target| target == Path::new("."))
        {
            false
        } else {
            root.directory_exists(&pfx.join("drive_c"))?
        };
        // Check before considering the legacy fallback, even if the primary
        // install appears absent through a redirected tools directory.
        let drive = if nested { pfx.join("drive_c") } else { drive };
        root.directory_exists(&drive.join("dewdrop-tools"))?;
        Ok(root)
    }

    fn relative<'a>(&self, path: &'a Path) -> Result<&'a Path> {
        path.strip_prefix(&self.path)
            .map_err(|_| CoreError::InvalidPath(path.into()))
    }

    fn lookup(&self, path: &Path, flags: OFlags) -> Result<Option<File>> {
        check_path(path)?;
        match open_beneath(&self.fd, self.relative(path)?, flags, Mode::empty()) {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn directory(&self, path: &Path) -> Result<Option<File>> {
        self.lookup(path, OFlags::PATH | OFlags::DIRECTORY)
    }

    fn directory_exists(&self, path: &Path) -> Result<bool> {
        Ok(self.directory(path)?.is_some())
    }

    fn regular_exists(&self, path: &Path) -> Result<bool> {
        let Some(file) = self.lookup(path, OFlags::PATH)? else {
            return Ok(false);
        };
        validate_regular(&file, path)?;
        Ok(true)
    }

    fn open_regular(&self, path: &Path) -> Result<File> {
        if !self.regular_exists(path)? {
            return Err(CoreError::InvalidPath(path.into()));
        }
        let file = open_beneath(
            &self.fd,
            self.relative(path)?,
            OFlags::RDONLY | OFlags::NONBLOCK,
            Mode::empty(),
        )?;
        validate_regular(&file, path)?;
        Ok(file)
    }
}

fn validate_regular(file: &File, path: &Path) -> Result<()> {
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(CoreError::InvalidPath(path.into()));
    }
    Ok(())
}

/// Standalone inputs and Game.ver are anchored at their immediate directory.
pub(crate) fn open_regular(path: &Path) -> Result<File> {
    check_path(path)?;
    let path = std::path::absolute(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| CoreError::InvalidPath(path.clone()))?;
    Root::new(parent)?.open_regular(&path)
}

fn read_version(root: &Root, dir: &Path) -> Result<Option<String>> {
    let path = dir.join("version.update");
    if !root.regular_exists(&path)? {
        return Ok(None);
    }
    let file = root.open_regular(&path)?;
    if file.metadata()?.len() > 64 {
        return Err(CoreError::PrefixFileTooLarge { path });
    }
    let mut version = String::new();
    file.take(64).read_to_string(&mut version)?;
    Ok(Some(version.trim().to_owned()))
}

fn regular_sha256(mut file: File) -> Result<String> {
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(hex::encode(digest.finalize()))
}

fn game_directory<'a>(root: &Root, game: &'a DetectedInstallation) -> Result<&'a Path> {
    let dir = game
        .game_exe
        .parent()
        .ok_or_else(|| CoreError::InvalidPath(game.game_exe.clone()))?;
    if !root.directory_exists(dir)? {
        return Err(CoreError::InvalidPath(dir.into()));
    }
    Ok(dir)
}

fn inspect_hook(
    root: &Root,
    game: Option<&DetectedInstallation>,
) -> Result<Option<DragonHookStatus>> {
    let Some(game) = game else {
        return Ok(None);
    };
    let path = game_directory(root, game)?.join("version.dll");
    let installed = root.regular_exists(&path)?;
    let observed_sha256 = if installed {
        Some(regular_sha256(root.open_regular(&path)?)?)
    } else {
        None
    };
    Ok(Some(DragonHookStatus {
        installed,
        path,
        matches_v690_reference: observed_sha256.as_deref() == Some(KNOWN_DRAGONHOOK_V690_SHA256),
        observed_sha256,
    }))
}

fn inspect_game_mods_populated(root: &Root, game: Option<&DetectedInstallation>) -> Result<bool> {
    let Some(game) = game else {
        return Ok(false);
    };
    let mods_dir = game_directory(root, game)?.join("mods");
    let Some(dir) = root.directory(&mods_dir)? else {
        return Ok(false);
    };
    Ok(fs::read_dir(fd_path(&dir))?.next().transpose()?.is_some())
}

#[derive(Default)]
struct PackFiles {
    clpk_paths: Vec<PathBuf>,
    other_packs: bool,
}

fn scan_pack_files(root: &Root, packs: &Path) -> Result<PackFiles> {
    let mut files = PackFiles::default();
    if let Some(dir) = root.directory(packs)? {
        for entry in fs::read_dir(fd_path(&dir))? {
            let entry = entry?;
            let path = packs.join(entry.file_name());
            let Some(ext) = path.extension() else {
                continue;
            };
            let clpk = ext.eq_ignore_ascii_case("clpk");
            if !(clpk || ext.eq_ignore_ascii_case("zip")) || entry.file_type()?.is_dir() {
                continue;
            }
            // Even uninspectable packs must block a single-pack rebuild.
            files.other_packs |= entry.file_name() != ENGLISH_PACK_FILE;
            if clpk {
                files.clpk_paths.push(path);
            }
        }
        files.clpk_paths.sort();
    }
    Ok(files)
}

fn english_pack_newer_than_mods(
    root: &Root,
    dest: &Path,
    game: Option<&DetectedInstallation>,
) -> Result<bool> {
    let Some(game) = game else { return Ok(false) };
    let mods = game_directory(root, game)?.join("mods");
    let Some(dir) = root.directory(&mods)? else {
        return Ok(false);
    };
    let Some(pack) = root.lookup(dest, OFlags::PATH)? else {
        return Ok(false);
    };
    validate_regular(&pack, dest)?;
    let pack_time = pack.metadata()?.modified()?;
    let mut found = false;
    for entry in walkdir::WalkDir::new(fd_path(&dir))
        .follow_root_links(true)
        .follow_links(false)
        .min_depth(1)
        .max_depth(3)
        .into_iter()
        .take(2000)
    {
        let entry = entry?;
        if entry.file_type().is_symlink() {
            continue;
        }
        found = true;
        let modified = entry.metadata()?.modified()?;
        if pack_time.duration_since(modified).unwrap_or_default() <= Duration::from_secs(2) {
            return Ok(false);
        }
    }
    Ok(found)
}

pub fn inspect_clarity_status(prefix_dir: &Path) -> Result<ClarityStatus> {
    let root = match Root::prefix(prefix_dir) {
        Ok(root) => root,
        Err(CoreError::Io(e)) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(ClarityStatus {
                install_dir: isolated_clarity_dir(prefix_dir),
                ..Default::default()
            });
        }
        Err(e) => return Err(e),
    };
    let install_dir = isolated_clarity_dir(prefix_dir);
    root.directory_exists(&install_dir)?;
    let exe = install_dir.join("dqxclarity.exe");
    let executable = root.regular_exists(&exe)?.then_some(exe);
    let version_update = read_version(&root, &install_dir)?;
    let game = detect_dqx_in_prefix(prefix_dir)?;
    let dragonhook = inspect_hook(&root, game.as_ref())?;
    let game_mods_populated = inspect_game_mods_populated(&root, game.as_ref())?;
    let mut warnings = vec![];
    if dragonhook
        .as_ref()
        .is_some_and(|h| h.installed && !h.matches_v690_reference)
    {
        warnings.push(
            "Game/version.dll differs from the v6.9.0 reference. Clarity may overwrite it.".into(),
        );
    }
    let mut language_packs = vec![];
    let packs = install_dir.join("language-packs");
    let files = scan_pack_files(&root, &packs)?;
    let dest = packs.join(ENGLISH_PACK_FILE);
    let english_present = files.clpk_paths.contains(&dest) && root.regular_exists(&dest)?;
    let only_english_pack_present = english_present && !files.other_packs;
    let english_pack_newer_than_mods = game_mods_populated
        && english_present
        && english_pack_newer_than_mods(&root, &dest, game.as_ref())?;
    for path in files.clpk_paths {
        match root
            .open_regular(&path)
            .and_then(|file| clpk::inspect_file(&path, file))
        {
            Ok(pack) => language_packs.push(pack),
            Err(e) => warnings.push(format!("Could not inspect {path:?}: {e}")),
        }
    }
    Ok(ClarityStatus {
        installed: executable.is_some(),
        install_dir,
        executable,
        version_update,
        dragonhook,
        game_mods_populated,
        only_english_pack_present,
        english_pack_newer_than_mods,
        language_packs,
        warnings,
    })
}

#[derive(Debug, Clone)]
pub struct ClarityLaunchOptions {
    pub autorun: bool,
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
}

impl Default for ClarityLaunchOptions {
    fn default() -> Self {
        Self {
            autorun: false,
            dxvk_device_filter: None,
            dri_prime: None,
            use_gamescope: false,
            gamescope_resolution: None,
            enable_proton_log: false,
            proton_log_dir: None,
            disable_xalia: false,
            use_wined3d: false,
            locale: Some(crate::runtime::DQX_JAPANESE_LOCALE.into()),
            extra_dll_overrides: Vec::new(),
        }
    }
}

/// Start only Clarity. Users select SimultaneousLaunch in Clarity itself.
/// The optional /r invokes its configured Run action without changing that setting.
pub fn build_clarity_launch_spec(
    backend: &dyn CompatibilityBackend,
    prefix_dir: &Path,
    opts: &ClarityLaunchOptions,
) -> Result<SpawnSpec> {
    let root = Root::prefix(prefix_dir)?;
    let dir = isolated_clarity_dir(prefix_dir);
    let executable = dir.join("dqxclarity.exe");
    if !root.directory_exists(&dir)? || !root.regular_exists(&executable)? {
        return Err(CoreError::ClarityMissing(executable));
    }
    let mut dll_overrides = opts.extra_dll_overrides.clone();
    dll_overrides.push(("version".into(), "n,b".into()));
    let wine_path = detect_dqx_in_prefix(prefix_dir).ok().flatten().map_or_else(
        || DQX_WIN_GAME_DIR.to_owned(),
        |game| game.windows_game_dir(prefix_dir),
    );
    backend.build_launch_spec(&LaunchRequest {
        executable,
        args: if opts.autorun {
            vec!["/r".into()]
        } else {
            vec![]
        },
        cwd: Some(dir),
        prefix_dir: prefix_dir.into(),
        wine_path: Some(wine_path),
        dll_overrides,
        dxvk_device_filter: opts.dxvk_device_filter.clone(),
        dri_prime: opts.dri_prime.clone(),
        use_gamescope: opts.use_gamescope,
        gamescope_resolution: opts.gamescope_resolution,
        enable_proton_log: opts.enable_proton_log,
        proton_log_dir: opts.proton_log_dir.clone(),
        disable_xalia: opts.disable_xalia,
        use_wined3d: opts.use_wined3d,
        locale: opts.locale.clone(),
        proton_verb: ProtonVerb::WaitForExitAndRun,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{paths::default_dqx_dir, runtime::UmuProtonBackend};
    use rustix::{fd::OwnedFd, fs::inotify};
    use std::os::unix::fs::symlink;

    pub(super) fn watch_secret(path: &Path) -> OwnedFd {
        let watcher = inotify::init(inotify::CreateFlags::NONBLOCK).unwrap();
        inotify::add_watch(&watcher, path, inotify::WatchFlags::ALL_EVENTS).unwrap();
        watcher
    }

    pub(super) fn assert_untouched(watcher: &OwnedFd) {
        assert_eq!(
            rustix::io::read(watcher, &mut [0u8; 512]),
            Err(rustix::io::Errno::WOULDBLOCK)
        );
    }

    #[test]
    fn no_access_to_settings_or_cookies_even_on_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let dir = isolated_clarity_dir(prefix);
        let cache = prefix.join("drive_c/users/steamuser/AppData/Roaming/dqxclarity/cache");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(dir.join("language-packs")).unwrap();
        let settings = dir.join("user_settings.ini");
        let cookie = cache.join("session.clpk");
        let secret = "SYNTHETIC_SECRET_456";
        for path in [&settings, &cookie] {
            fs::write(path, secret).unwrap();
        }
        fs::write(dir.join("dqxclarity.exe"), []).unwrap();
        fs::write(dir.join("version.update"), "6.9.0\n").unwrap();
        symlink(&settings, dir.join("language-packs/bad.clpk")).unwrap();
        let settings_watch = watch_secret(&settings);
        let cookie_watch = watch_secret(&cookie);
        let status = inspect_clarity_status(prefix).unwrap();
        assert!(status.installed && !status.warnings.is_empty());
        assert_eq!(status.version_update.as_deref(), Some("6.9.0"));
        assert!(!serde_json::to_string(&status).unwrap().contains(secret));
        assert!(!format!("{status:?}").contains(secret));
        fs::remove_file(dir.join("version.update")).unwrap();
        symlink(&settings, dir.join("version.update")).unwrap();
        for err in [
            inspect_clarity_status(prefix).unwrap_err(),
            inspect_clpk(&settings).unwrap_err(),
            inspect_clpk(&cookie).unwrap_err(),
        ] {
            assert!(!format!("{err} {err:?}").contains(secret));
        }
        assert_untouched(&settings_watch);
        assert_untouched(&cookie_watch);
    }

    #[test]
    fn detects_hook_and_bounds_the_version_without_writing() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let root = default_dqx_dir(prefix);
        let empty = inspect_clarity_status(prefix).unwrap();
        assert!(!empty.installed && empty.dragonhook.is_none());
        assert_eq!(fs::read_dir(prefix).unwrap().count(), 0);
        for name in ["Boot/DQXBoot.exe", "Game/DQXGame.exe", "Game/version.dll"] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"test").unwrap();
        }
        let status = inspect_clarity_status(prefix).unwrap();
        assert!(!status.game_mods_populated);
        let hook = status.dragonhook.unwrap();
        assert!(hook.installed && !hook.matches_v690_reference);
        assert_eq!(
            hook.observed_sha256.unwrap(),
            hex::encode(Sha256::digest(b"test"))
        );
        let mods_dir = root.join("Game/mods");
        fs::create_dir_all(&mods_dir).unwrap();
        assert!(!inspect_clarity_status(prefix).unwrap().game_mods_populated);
        fs::write(mods_dir.join("sample.dat"), b"mod").unwrap();
        assert!(inspect_clarity_status(prefix).unwrap().game_mods_populated);
        fs::create_dir_all(&status.install_dir).unwrap();
        fs::write(status.install_dir.join("version.update"), [b'a'; 65]).unwrap();
        assert!(matches!(
            inspect_clarity_status(prefix),
            Err(CoreError::PrefixFileTooLarge { .. })
        ));
    }

    #[test]
    fn umu_self_alias_uses_real_drive_and_rejects_linked_hook() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let root = default_dqx_dir(prefix);
        for name in ["Boot/DQXBoot.exe", "Game/DQXGame.exe"] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        symlink(".", prefix.join("pfx")).unwrap();
        assert!(
            inspect_clarity_status(prefix)
                .unwrap()
                .install_dir
                .starts_with(prefix.join("drive_c"))
        );
        symlink("DQXGame.exe", root.join("Game/version.dll")).unwrap();
        assert!(inspect_clarity_status(prefix).is_err());
    }

    #[test]
    fn registry_covers_all_provider_keys() {
        use TranslationProviderKind::*;
        let expected = [
            (DeepL, "deepl"),
            (OpenAi, "chatgpt"),
            (OpenAiCompatible, "openaicompat"),
            (GoogleCloud, "google"),
            (GoogleFree, "googlefree"),
            (GoogleTranslatePa, "googletranslatepa"),
            (LibreTranslate, "libretranslate"),
            (Yandex, "yandex"),
            (Ollama, "ollama"),
            (Echo, "echo"),
            (None, "none"),
        ];
        assert_eq!(all_translation_providers().len(), expected.len());
        for (kind, key) in expected {
            let p = provider_info(kind);
            assert_eq!(p.clarity_key, key);
            if p.requires_api_key {
                assert!(p.notes.contains("plaintext") && p.notes.contains("user_settings.ini"));
            }
        }
        assert_eq!(
            provider_info(Ollama).default_endpoint,
            Some("http://127.0.0.1:11434")
        );
        assert!(provider_info(Ollama).notes.contains("6 s"));
    }

    #[test]
    fn builds_one_umu_invocation_and_rejects_executable_links() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path();
        let dir = isolated_clarity_dir(prefix);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("dqxclarity.exe");
        let backend = UmuProtonBackend {
            umu_run: "/bin/umu-run".into(),
            proton_path: "/fake/proton".into(),
        };
        let mut opts = ClarityLaunchOptions {
            autorun: true,
            extra_dll_overrides: vec![
                ("Version.dll".into(), "b".into()),
                ("test".into(), "n".into()),
            ],
            ..Default::default()
        };
        assert!(build_clarity_launch_spec(&backend, prefix, &opts).is_err());
        fs::write(&exe, []).unwrap();
        let spec = build_clarity_launch_spec(&backend, prefix, &opts).unwrap();
        assert_eq!(spec.env["WINEDLLOVERRIDES"], "test=n;version=n,b");
        assert_eq!(spec.env["WINEPATH"], DQX_WIN_GAME_DIR);
        assert_eq!(spec.env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(spec.env["WINEPREFIX"], prefix.to_str().unwrap());
        for key in ["LANG", "LC_ALL", "LC_CTYPE", "HOST_LC_ALL"] {
            assert_eq!(spec.env[key], "ja_JP.UTF-8");
        }
        assert_eq!(spec.cwd.as_deref(), Some(dir.as_path()));
        assert_eq!(spec.args, [exe.to_str().unwrap(), "/r"]);
        opts.autorun = false;
        assert_eq!(
            build_clarity_launch_spec(&backend, prefix, &opts)
                .unwrap()
                .args
                .len(),
            1
        );
        fs::remove_file(&exe).unwrap();
        symlink("/bin/true", &exe).unwrap();
        assert!(build_clarity_launch_spec(&backend, prefix, &opts).is_err());
    }
}
