use super::{
    BackendCapabilities, BackendKind, CompatibilityBackend, LaunchRequest, OsProcessRunner,
    ProcessRunner, SpawnSpec, launch_spec, path_arg,
};
use crate::{Result, host_env::find_in_path, paths::AppPaths};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ProtonSource {
    System,
    SteamUser,
    Managed,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiscoveredProton {
    pub path: PathBuf,
    pub name: String,
    pub version: Option<String>,
    pub required_steamrt_appid: Option<u32>,
    pub source: ProtonSource,
}

fn metadata_text(path: &Path) -> Option<String> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 65536 {
        return None;
    }
    fs::read_to_string(path).ok()
}

pub(super) fn proton_metadata(root: &Path) -> (Option<String>, Option<u32>) {
    let version = metadata_text(&root.join("version")).and_then(|s| {
        s.lines()
            .next()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
    });
    let appid = metadata_text(&root.join("toolmanifest.vdf")).and_then(|vdf| {
        let mut tokens = vdf
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .flat_map(str::split_whitespace)
            .map(|s| s.trim_matches('"'));
        tokens.find(|t| *t == "require_tool_appid")?;
        tokens.next()?.parse().ok()
    });
    (version, appid)
}

pub fn discover_proton_installations(extra_roots: &[PathBuf]) -> Vec<DiscoveredProton> {
    use ProtonSource::*;
    let mut roots = vec![(
        PathBuf::from("/usr/share/steam/compatibilitytools.d"),
        System,
    )];
    if let Some(home) = dirs::home_dir() {
        for dir in [
            ".local/share/Steam/compatibilitytools.d",
            ".steam/root/compatibilitytools.d",
        ] {
            roots.push((home.join(dir), SteamUser));
        }
    }
    if let Ok(paths) = AppPaths::resolve() {
        roots.push((paths.runtimes_dir(), Managed));
    }
    roots.extend(extra_roots.iter().cloned().map(|p| (p, Managed)));
    scan(roots)
}

fn scan(roots: Vec<(PathBuf, ProtonSource)>) -> Vec<DiscoveredProton> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for (root, source) in roots {
        // Managed archives can contain one enclosing directory below provider/id.
        let max_depth = if source == ProtonSource::Managed {
            3
        } else {
            1
        };
        let mut entries = walkdir::WalkDir::new(root)
            .max_depth(max_depth)
            .sort_by_file_name()
            .into_iter();
        while let Some(item) = entries.next() {
            let Ok(entry) = item else {
                continue;
            };
            let path = entry.path();
            if entry.depth() > 0 && entry.file_name().as_encoded_bytes().starts_with(b".") {
                if entry.file_type().is_dir() {
                    entries.skip_current_dir();
                }
                continue;
            }
            if !path.join("proton").is_file() || !path.join("files/bin/wine").is_file() {
                continue;
            }
            if entry.file_type().is_dir() {
                entries.skip_current_dir();
            }
            let Ok(path) = path.canonicalize() else {
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            let (version, required_steamrt_appid) = proton_metadata(&path);
            found.push(DiscoveredProton {
                path,
                name: entry.file_name().to_string_lossy().into_owned(),
                version,
                required_steamrt_appid,
                source,
            });
        }
    }
    found
}

pub struct UmuProtonBackend {
    pub umu_run: PathBuf,
    pub proton_path: PathBuf,
}

impl UmuProtonBackend {
    pub fn detect(runner: &dyn ProcessRunner) -> BackendCapabilities {
        Self::probe(find_in_path("umu-run", &[]), runner)
    }

    fn probe(program: Option<PathBuf>, runner: &dyn ProcessRunner) -> BackendCapabilities {
        let mut caps = BackendCapabilities::probe(BackendKind::UmuProton, program, runner);
        caps.proton_builds = discover_proton_installations(&[]);
        caps.steamrt4_cached = dirs::data_dir()
            .is_some_and(|root| root.join("umu/steamrt4/_v2-entry-point").is_file());
        if !caps.steamrt4_cached {
            caps.warnings.push("Steam Runtime 4 is not cached".into());
        }
        if caps.proton_builds.is_empty() {
            caps.warnings.push("No Proton installations found".into());
        }
        caps
    }
}

impl CompatibilityBackend for UmuProtonBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::UmuProton
    }

    fn build_launch_spec(&self, req: &LaunchRequest) -> Result<SpawnSpec> {
        let mut spec = launch_spec(&self.umu_run, req)?;
        let env = &mut spec.env;
        env.insert("PROTONPATH".into(), path_arg(&self.proton_path)?);
        env.entry("GAMEID".to_owned())
            .or_insert_with(|| "umu-default".into());
        env.insert("PROTON_USE_WOW64".into(), "1".into());
        env.insert("PROTON_VERB".into(), req.proton_verb.as_str().into());
        if req.disable_xalia {
            env.insert("PROTON_USE_XALIA".into(), "0".into());
        }
        if req.use_wined3d {
            env.insert("PROTON_USE_WINED3D".into(), "1".into());
        }
        if req.enable_proton_log {
            env.insert("PROTON_LOG".into(), "1".into());
            if let Some(dir) = &req.proton_log_dir {
                env.insert("PROTON_LOG_DIR".into(), path_arg(dir)?);
            }
        }
        Ok(spec)
    }

    fn capabilities(&self) -> BackendCapabilities {
        Self::probe(Some(self.umu_run.clone()), &OsProcessRunner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{FakeProcessRunner, ProcessOutput};

    #[test]
    fn discovers_nested_runtime_once() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("provider/id/GE");
        fs::create_dir_all(path.join("files/bin")).unwrap();
        for file in ["proton", "files/bin/wine"] {
            fs::write(path.join(file), []).unwrap();
        }
        fs::write(path.join("version"), "123 GE-Proton\n").unwrap();
        fs::write(
            path.join("toolmanifest.vdf"),
            "\"require_tool_appid\" \"4183110\"",
        )
        .unwrap();
        std::os::unix::fs::symlink(&path, tmp.path().join("alias")).unwrap();
        let found = scan(vec![(tmp.path().into(), ProtonSource::Managed)]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].version.as_deref(), Some("123 GE-Proton"));
        assert_eq!(found[0].required_steamrt_appid, Some(4183110));
    }

    #[test]
    fn probe_uses_only_version() {
        let fake = FakeProcessRunner::default();
        fake.outputs.borrow_mut().push_back(Ok(ProcessOutput {
            status_code: Some(0),
            stderr: b"umu-launcher version 1.4.3\n".to_vec(),
            ..Default::default()
        }));
        let caps =
            BackendCapabilities::probe(BackendKind::UmuProton, Some("umu-run".into()), &fake);
        assert_eq!(caps.version.as_deref(), Some("umu-launcher version 1.4.3"));
        assert_eq!(fake.calls.borrow()[0].args, ["--version"]);
    }
}
