use super::{
    BackendCapabilities, BackendKind, CompatibilityBackend, LaunchRequest, OsProcessRunner,
    ProcessRunner, SpawnSpec, launch_spec,
};
use crate::{Result, host_env::find_in_path};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum WineWow64Mode {
    PureNewWow64,
    Multilib,
    Unknown,
}

pub fn classify_wine_layout(
    has_x64_unix: bool,
    has_x86_unix: bool,
    has_x86_win: bool,
) -> WineWow64Mode {
    match (has_x64_unix, has_x86_unix, has_x86_win) {
        (true, true, _) => WineWow64Mode::Multilib,
        (true, false, true) => WineWow64Mode::PureNewWow64,
        _ => WineWow64Mode::Unknown,
    }
}

pub fn recommended_winearch(mode: WineWow64Mode, wine_major: u32) -> &'static str {
    if mode == WineWow64Mode::Multilib && wine_major >= 11 {
        "wow64"
    } else {
        "win64"
    }
}

fn layout(root: &Path) -> WineWow64Mode {
    let has = |dir: &str| {
        [
            "lib/wine",
            "lib64/wine",
            "lib32/wine",
            "lib/x86_64-linux-gnu/wine",
            "lib/i386-linux-gnu/wine",
        ]
        .iter()
        .any(|base| root.join(base).join(dir).is_dir())
    };
    classify_wine_layout(has("x86_64-unix"), has("i386-unix"), has("i386-windows"))
}

fn host_layout() -> WineWow64Mode {
    layout(Path::new("/usr"))
}

fn major(version: &str) -> Option<u32> {
    version
        .strip_prefix("wine-")?
        .split('.')
        .next()?
        .parse()
        .ok()
}

pub struct SystemWineBackend {
    pub wine: PathBuf,
    pub mode: WineWow64Mode,
    pub wine_major: u32,
}

impl SystemWineBackend {
    pub fn detect(runner: &dyn ProcessRunner) -> BackendCapabilities {
        Self::probe(find_in_path("wine", &[]), host_layout(), runner)
    }

    fn probe(
        wine: Option<PathBuf>,
        mode: WineWow64Mode,
        runner: &dyn ProcessRunner,
    ) -> BackendCapabilities {
        let mut caps = BackendCapabilities::probe(BackendKind::SystemWine, wine, runner);
        caps.wow64_mode = mode;
        caps.wine_gecko = Path::new("/usr/share/wine/gecko").is_dir();
        if mode == WineWow64Mode::Unknown {
            caps.warnings.push("Unknown Wine WoW64 layout".into());
        }
        if !caps.wine_gecko {
            caps.warnings.push("System Wine Gecko not found".into());
        }
        caps
    }

    /// A configured launcher may be a wrapper without a usable version probe.
    pub fn from_executable(wine: PathBuf, runner: &dyn ProcessRunner) -> Self {
        let mode = wine
            .parent()
            .filter(|bin| bin.ends_with("bin"))
            .and_then(Path::parent)
            .map(layout)
            .filter(|mode| *mode != WineWow64Mode::Unknown)
            .unwrap_or_else(host_layout);
        let caps = Self::probe(Some(wine.clone()), mode, runner);
        let wine_major = caps.version.as_deref().and_then(major).unwrap_or_default();
        Self {
            wine,
            mode,
            wine_major,
        }
    }

    pub fn discover(runner: &dyn ProcessRunner) -> Option<Self> {
        let caps = Self::detect(runner);
        let wine_major = major(caps.version.as_deref()?)?;
        Some(Self {
            wine: caps.executable?,
            mode: caps.wow64_mode,
            wine_major,
        })
    }
}

impl CompatibilityBackend for SystemWineBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::SystemWine
    }

    fn build_launch_spec(&self, req: &LaunchRequest) -> Result<SpawnSpec> {
        let mut spec = launch_spec(&self.wine, req)?;
        spec.env.insert(
            "WINEARCH".into(),
            recommended_winearch(self.mode, self.wine_major).into(),
        );
        Ok(spec)
    }

    fn capabilities(&self) -> BackendCapabilities {
        Self::probe(Some(self.wine.clone()), self.mode, &OsProcessRunner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layouts_and_architecture() {
        use WineWow64Mode::*;
        assert_eq!(classify_wine_layout(true, false, true), PureNewWow64);
        assert_eq!(classify_wine_layout(true, true, true), Multilib);
        assert_eq!(classify_wine_layout(true, false, false), Unknown);
        assert_eq!(classify_wine_layout(false, true, true), Unknown);
        assert_eq!(recommended_winearch(PureNewWow64, 11), "win64");
        assert_eq!(recommended_winearch(Multilib, 10), "win64");
        assert_eq!(recommended_winearch(Multilib, 11), "wow64");
    }

    #[test]
    fn gamescope_and_locale_are_explicit() {
        let backend = SystemWineBackend {
            wine: "/usr/bin/wine".into(),
            mode: WineWow64Mode::Multilib,
            wine_major: 11,
        };
        let spec = backend
            .build_launch_spec(&LaunchRequest {
                prefix_dir: "/pfx".into(),
                executable: "/game/Boot.exe".into(),
                args: vec!["a b".into()],
                use_gamescope: true,
                gamescope_resolution: Some((1280, 720)),
                locale: Some("ja_JP.UTF-8".into()),
                dri_prime: Some("1".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(spec.program, Path::new("gamescope"));
        assert_eq!(
            spec.args,
            [
                "-W",
                "1280",
                "-H",
                "720",
                "--",
                "/usr/bin/wine",
                "/game/Boot.exe",
                "a b"
            ]
        );
        assert_eq!(spec.env["WINEARCH"], "wow64");
        assert_eq!(spec.env["DRI_PRIME"], "1");
        assert_eq!(spec.env["LANG"], "ja_JP.UTF-8");
        assert_eq!(spec.env["LC_ALL"], "ja_JP.UTF-8");
        assert_eq!(spec.env["LC_CTYPE"], "ja_JP.UTF-8");
        assert_eq!(spec.env["HOST_LC_ALL"], "ja_JP.UTF-8");
        assert!(!spec.env.contains_key("PROTON_VERB"));
    }
}
