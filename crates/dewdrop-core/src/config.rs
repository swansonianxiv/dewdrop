use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tempfile::TempPath;

use crate::{
    CoreError, Result,
    paths::{AppPaths, validate_profile},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    pub schema_version: u32,
    pub active_profile: String,
    pub profiles: BTreeMap<String, ProfileConfig>,
}

fn default_true() -> bool {
    true
}

fn ignore_legacy_bool<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<(), D::Error> {
    let _ = bool::deserialize(d)?;
    Ok(())
}

#[allow(clippy::manual_non_exhaustive)] // Accepts legacy `show_mascot` under deny_unknown_fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileConfig {
    pub backend: BackendKind,
    pub proton_path: Option<PathBuf>,
    pub wine_path: Option<PathBuf>,
    pub prefix_dir: PathBuf,
    pub game_dir: Option<PathBuf>,
    pub dxvk_device_filter: Option<String>,
    pub dri_prime: Option<String>,
    pub use_gamescope: bool,
    pub enable_proton_log: bool,
    pub disable_xalia: bool,
    pub clarity_enabled: bool,
    #[serde(default)]
    pub clarity_autorun: bool,
    #[serde(default = "default_true")]
    pub show_banners: bool,
    #[serde(default)]
    pub ui_theme: UiTheme,
    #[serde(default)]
    pub ui_frame: UiWindowFrame,
    #[serde(default)]
    pub ui_headings: UiHeadingStyle,
    #[serde(default = "default_true")]
    pub ui_pixel_font: bool,
    #[serde(default)]
    pub ui_scale: UiScale,
    #[serde(
        default,
        rename = "show_mascot",
        skip_serializing,
        deserialize_with = "ignore_legacy_bool"
    )]
    _legacy_show_mascot: (),
    pub translation_provider: TranslationProviderKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiTheme {
    #[default]
    TwilightIndigo,
    MateriaBlue,
    MakoEmerald,
    RoyalCrimson,
    TavernUmber,
    ClassicRetro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiWindowFrame {
    #[default]
    ClassicBevel,
    Minimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiHeadingStyle {
    #[default]
    ModernSans,
    RetroMono,
    DotGothic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiScale {
    Compact,
    #[default]
    Normal,
    Comfortable,
    Large,
    ExtraLarge,
}

impl UiScale {
    pub const ALL: [Self; 5] = [
        Self::Compact,
        Self::Normal,
        Self::Comfortable,
        Self::Large,
        Self::ExtraLarge,
    ];

    pub const fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.90,
            Self::Normal => 1.00,
            Self::Comfortable => 1.10,
            Self::Large => 1.25,
            Self::ExtraLarge => 1.40,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Compact => "90%",
            Self::Normal => "100%",
            Self::Comfortable => "110%",
            Self::Large => "125%",
            Self::ExtraLarge => "140%",
        }
    }

    pub const fn step_up(self) -> Self {
        match self {
            Self::Compact => Self::Normal,
            Self::Normal => Self::Comfortable,
            Self::Comfortable => Self::Large,
            Self::Large | Self::ExtraLarge => Self::ExtraLarge,
        }
    }

    pub const fn step_down(self) -> Self {
        match self {
            Self::Compact | Self::Normal => Self::Compact,
            Self::Comfortable => Self::Normal,
            Self::Large => Self::Comfortable,
            Self::ExtraLarge => Self::Large,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendKind {
    UmuProton,
    SystemWine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranslationProviderKind {
    DeepL,
    OpenAi,
    OpenAiCompatible,
    GoogleCloud,
    GoogleFree,
    GoogleTranslatePa,
    LibreTranslate,
    Yandex,
    Ollama,
    Echo,
    None,
}

#[derive(Debug)]
pub enum LoadOutcome<T = AppConfig> {
    Loaded(T),
    RecoveredFromBackup { config: T, primary_error: CoreError },
}

impl AppConfig {
    pub fn new(paths: &AppPaths) -> Result<Self> {
        let profile = ProfileConfig {
            backend: BackendKind::UmuProton,
            proton_path: None,
            wine_path: None,
            prefix_dir: paths.prefix_dir("default")?,
            game_dir: None,
            dxvk_device_filter: None,
            dri_prime: None,
            use_gamescope: false,
            enable_proton_log: false,
            disable_xalia: false,
            clarity_enabled: false,
            clarity_autorun: false,
            show_banners: true,
            ui_theme: UiTheme::default(),
            ui_frame: UiWindowFrame::default(),
            ui_headings: UiHeadingStyle::default(),
            ui_pixel_font: true,
            ui_scale: UiScale::default(),
            _legacy_show_mascot: (),
            translation_provider: TranslationProviderKind::None,
        };
        Ok(Self {
            schema_version: 1,
            active_profile: "default".into(),
            profiles: BTreeMap::from([("default".into(), profile)]),
        })
    }

    fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            return Err(CoreError::InvalidConfig("unsupported schema version"));
        }
        if !self.profiles.contains_key(&self.active_profile) {
            return Err(CoreError::InvalidConfig("active profile is missing"));
        }
        for (name, profile) in &self.profiles {
            validate_profile(name).map_err(|_| CoreError::InvalidConfig("invalid profile name"))?;
            if !profile.prefix_dir.is_absolute() {
                return Err(CoreError::InvalidConfig("prefix path must be absolute"));
            }
        }
        Ok(())
    }

    fn parse(data: &[u8]) -> Result<Self> {
        // Parser diagnostics can include input lines, including unknown secret fields.
        let config: Self = toml::from_slice(data)
            .map_err(|_| CoreError::InvalidConfig("invalid TOML or profile fields"))?;
        config.validate()?;
        Ok(config)
    }

    pub fn save_atomic(&self, path: &Path) -> Result<()> {
        self.write(path, true)
    }

    pub fn create_atomic(&self, path: &Path) -> Result<()> {
        self.write(path, false)
    }

    fn write(&self, path: &Path, replace: bool) -> Result<()> {
        self.validate()?;
        save(
            path,
            toml::to_string_pretty(self)?.as_bytes(),
            replace,
            Self::parse,
        )
    }

    pub fn load_or_recover(path: &Path) -> Result<Option<LoadOutcome>> {
        load(path, Self::parse)
    }
}

/// For non-secret launcher state only.
pub fn save_state<T: Serialize + DeserializeOwned>(path: &Path, state: &T) -> Result<()> {
    save(
        path,
        &serde_json::to_vec_pretty(state)?,
        true,
        parse_state::<T>,
    )
}

pub fn load_state<T: DeserializeOwned>(path: &Path) -> Result<Option<LoadOutcome<T>>> {
    load(path, parse_state)
}

fn parse_state<T: DeserializeOwned>(data: &[u8]) -> Result<T> {
    serde_json::from_slice(data).map_err(|_| CoreError::InvalidConfig("invalid state JSON"))
}

fn sidecar(path: impl AsRef<Path>, suffix: &str) -> PathBuf {
    let mut name = path.as_ref().as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn read(path: &Path) -> Result<Vec<u8>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(CoreError::InvalidPath(path.into()));
    }
    Ok(fs::read(path)?)
}

fn load<T>(path: &Path, parse: fn(&[u8]) -> Result<T>) -> Result<Option<LoadOutcome<T>>> {
    let primary = match read(path) {
        Err(CoreError::Io(e)) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    match parse(&primary) {
        Ok(config) => Ok(Some(LoadOutcome::Loaded(config))),
        Err(primary_error) => match read(&sidecar(path, ".bak")).and_then(|data| parse(&data)) {
            Ok(config) => Ok(Some(LoadOutcome::RecoveredFromBackup {
                config,
                primary_error,
            })),
            Err(backup_error) => Err(CoreError::CorruptConfig {
                primary_error: Box::new(primary_error),
                backup_error: Box::new(backup_error),
            }),
        },
    }
}

fn stage(path: &Path, bytes: &[u8]) -> Result<TempPath> {
    let tmp = sidecar(path, ".tmp");
    // A previous process may have crashed. Never open an existing temp file for writing.
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let guard = TempPath::try_from_path(tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(guard)
}

fn save<T>(path: &Path, bytes: &[u8], replace: bool, parse: fn(&[u8]) -> Result<T>) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    crate::paths::create_private_dir_all(parent)?;
    // Serialize writers sharing the fixed .tmp and .bak names on Linux.
    let dir = File::open(parent)?;
    dir.lock()?;
    let previous = match read(path) {
        Ok(_) if !replace => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "config already exists, use --force to replace it",
            )
            .into());
        }
        Ok(data) => Some(data),
        Err(CoreError::Io(e)) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let tmp = stage(path, bytes)?;
    // Never rotate a corrupt primary over the last usable backup.
    if let Some(old) = previous.filter(|data| parse(data).is_ok()) {
        let backup = sidecar(path, ".bak");
        stage(&backup, &old)?
            .persist(&backup)
            .map_err(|e| e.error)?;
        dir.sync_all()?;
    }
    tmp.persist(path).map_err(|e| e.error)?;
    dir.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn save_recover_and_report_double_corruption() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let paths = AppPaths::from_roots(root, root, root, root).unwrap();
        let path = paths.config_file();
        let backup = sidecar(&path, ".bak");
        assert!(AppConfig::load_or_recover(&path).unwrap().is_none());
        let first = AppConfig::new(&paths).unwrap();
        first.create_atomic(&path).unwrap();
        assert_eq!(
            paths.config_dir.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(first.create_atomic(&path).is_err());
        let mut second = first.clone();
        second.profiles.get_mut("default").unwrap().use_gamescope = true;
        second.save_atomic(&path).unwrap();
        assert!(
            matches!(AppConfig::load_or_recover(&path).unwrap(),Some(LoadOutcome::Loaded(c)) if c == second)
        );
        assert!(!sidecar(&path, ".tmp").exists());
        fs::write(&path, b"broken").unwrap();
        assert!(
            matches!(AppConfig::load_or_recover(&path).unwrap(),Some(LoadOutcome::RecoveredFromBackup{config,..}) if config == first)
        );
        first.save_atomic(&path).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), fs::read(&path).unwrap());
        fs::write(&path, [0xff]).unwrap();
        fs::write(&backup, b"bad").unwrap();
        assert!(matches!(
            AppConfig::load_or_recover(&path),
            Err(CoreError::CorruptConfig { .. })
        ));
    }

    #[test]
    fn synthetic_secret_never_in_errors_or_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let path = root.join("config.toml");
        let config =
            AppConfig::new(&AppPaths::from_roots(root, root, root, root).unwrap()).unwrap();
        let secret = "SYNTHETIC_SECRET_123";
        fs::write(
            &path,
            format!(
                "api_key = '{secret}'\n{}",
                toml::to_string(&config).unwrap()
            ),
        )
        .unwrap();
        let error = AppConfig::load_or_recover(&path).unwrap_err();
        assert!(!format!("{error} {error:?}").contains(secret));
        config.save_atomic(&path).unwrap();
        assert!(!sidecar(&path, ".bak").exists());
        assert!(!fs::read_to_string(path).unwrap().contains(secret));
    }

    #[test]
    fn json_state_uses_same_recovery() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        save_state(&path, &42u32).unwrap();
        save_state(&path, &123u32).unwrap();
        fs::write(&path, b"{").unwrap();
        assert!(matches!(
            load_state::<u32>(&path).unwrap(),
            Some(LoadOutcome::RecoveredFromBackup { config: 42, .. })
        ));
    }

    #[test]
    fn clarity_autorun_defaults_false_for_legacy_configs_and_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let paths = AppPaths::from_roots(root, root, root, root).unwrap();
        let path = paths.config_file();
        let mut config = AppConfig::new(&paths).unwrap();
        let mut legacy = toml::to_string_pretty(&config)
            .unwrap()
            .lines()
            .filter(|line| {
                !line.starts_with("clarity_autorun")
                    && !line.starts_with("show_banners")
                    && !line.starts_with("ui_theme")
                    && !line.starts_with("ui_frame")
                    && !line.starts_with("ui_headings")
                    && !line.starts_with("ui_pixel_font")
                    && !line.starts_with("ui_scale")
                    && !line.starts_with("show_mascot")
            })
            .collect::<Vec<_>>()
            .join("\n");
        legacy.push_str("\nshow_mascot = false\n");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, legacy).unwrap();
        let loaded = match AppConfig::load_or_recover(&path).unwrap().unwrap() {
            LoadOutcome::Loaded(c) => c,
            LoadOutcome::RecoveredFromBackup { .. } => panic!("unexpected backup recovery"),
        };
        let lp = &loaded.profiles["default"];
        assert!(!lp.clarity_autorun);
        assert!(lp.show_banners);
        assert_eq!(lp.ui_theme, UiTheme::TwilightIndigo);
        assert_eq!(lp.ui_frame, UiWindowFrame::ClassicBevel);
        assert_eq!(lp.ui_headings, UiHeadingStyle::ModernSans);
        assert!(lp.ui_pixel_font);
        assert_eq!(lp.ui_scale, UiScale::Normal);
        let default = config.profiles.get_mut("default").unwrap();
        default.clarity_autorun = true;
        default.show_banners = false;
        default.ui_theme = UiTheme::MateriaBlue;
        default.ui_frame = UiWindowFrame::Minimal;
        default.ui_headings = UiHeadingStyle::RetroMono;
        default.ui_pixel_font = false;
        default.ui_scale = UiScale::Large;
        config.save_atomic(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("show_mascot"));
        let reloaded = match AppConfig::load_or_recover(&path).unwrap().unwrap() {
            LoadOutcome::Loaded(c) => c,
            LoadOutcome::RecoveredFromBackup { .. } => panic!("unexpected backup recovery"),
        };
        let rp = &reloaded.profiles["default"];
        assert!(rp.clarity_autorun);
        assert!(!rp.show_banners);
        assert_eq!(rp.ui_theme, UiTheme::MateriaBlue);
        assert_eq!(rp.ui_frame, UiWindowFrame::Minimal);
        assert_eq!(rp.ui_headings, UiHeadingStyle::RetroMono);
        assert!(!rp.ui_pixel_font);
        assert_eq!(rp.ui_scale, UiScale::Large);
        config.profiles.get_mut("default").unwrap().ui_headings = UiHeadingStyle::DotGothic;
        config.save_atomic(&path).unwrap();
        let reloaded = match AppConfig::load_or_recover(&path).unwrap().unwrap() {
            LoadOutcome::Loaded(c) => c,
            LoadOutcome::RecoveredFromBackup { .. } => panic!("unexpected backup recovery"),
        };
        assert_eq!(
            reloaded.profiles["default"].ui_headings,
            UiHeadingStyle::DotGothic
        );
    }
}
