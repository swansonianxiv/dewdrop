//! Host checks describe system Wine. Proton can supply its own media stack.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{
    host_env::find_in_path,
    runtime::{ProcessRunner, SpawnSpec},
};

pub const REQUIRED_GSTREAMER_ELEMENTS: &[&str] = &[
    "asfdemux",
    "avdec_wmv3",
    "avdec_wmav2",
    "videoconvert",
    "audioconvert",
    "audioresample",
];

const GIB: u64 = 1 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DiskSpaceStatus {
    Sufficient,
    MinimumOnly,
    Insufficient,
    Unknown,
}

pub fn classify_disk_space(bytes: Option<u64>) -> DiskSpaceStatus {
    match bytes {
        Some(n) if n >= 60 * GIB => DiskSpaceStatus::Sufficient,
        Some(n) if n >= 48 * GIB => DiskSpaceStatus::MinimumOnly,
        Some(_) => DiskSpaceStatus::Insufficient,
        None => DiskSpaceStatus::Unknown,
    }
}

pub fn available_disk_bytes(path: &Path) -> Option<u64> {
    let absolute = std::path::absolute(path).ok()?;
    for dir in absolute.ancestors() {
        match rustix::fs::statvfs(dir) {
            Ok(stats) => return stats.f_bavail.checked_mul(stats.f_frsize),
            Err(rustix::io::Errno::NOENT) => continue,
            Err(_) => return None,
        }
    }
    None
}

#[derive(Debug, Default, Serialize)]
pub struct GStreamerReport {
    pub inspector_found: bool,
    pub present: Vec<String>,
    pub missing: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct DependencyReport {
    pub ja_jp_locale: bool,
    pub gstreamer: GStreamerReport,
    pub wine_gecko_system: bool,
    pub winetricks: Option<PathBuf>,
    pub gamescope: Option<PathBuf>,
    pub available_disk_bytes: Option<u64>,
    pub disk_status: DiskSpaceStatus,
    pub gpus: Vec<String>,
    pub multi_gpu_detected: bool,
    pub warnings: Vec<String>,
}

pub fn parse_locale_list(stdout: &str) -> bool {
    stdout.lines().any(|line| {
        let line = line.trim();
        line.eq_ignore_ascii_case("ja_JP.utf8") || line.eq_ignore_ascii_case("ja_JP.UTF-8")
    })
}

pub fn parse_lspci_gpus(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| {
            let Some((_, device)) = line.split_once(char::is_whitespace) else {
                return false;
            };
            let Some((class, _)) = device.split_once(':') else {
                return false;
            };
            [
                "VGA compatible controller",
                "VGA controller",
                "3D controller",
                "Display controller",
            ]
            .iter()
            .any(|c| class.trim().eq_ignore_ascii_case(c))
        })
        .map(str::to_owned)
        .collect()
}

pub fn collect_dependencies(
    target_disk_path: &Path,
    runner: &dyn ProcessRunner,
) -> DependencyReport {
    let probe = |program: &str, args: &[&str]| {
        let mut spec = SpawnSpec {
            program: program.into(),
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            scrub_appimage_env: true,
            ..Default::default()
        };
        spec.env.insert("LC_ALL".into(), "C".into());
        if program == "gst-inspect-1.0" {
            // Even with registry updates disabled, first use creates a registry
            // and can populate GPU caches. Force an in-memory scan on Linux.
            spec.env.insert("XDG_CACHE_HOME".into(), "/dev/null".into());
            spec.env
                .insert("GST_REGISTRY_1_0".into(), "/dev/null/registry.bin".into());
            spec.env
                .insert("MESA_SHADER_CACHE_DISABLE".into(), "true".into());
        }
        runner.run(&spec).ok()
    };
    let ja_jp_locale = probe("locale", &["-a"]).is_some_and(|out| {
        out.status_code == Some(0) && parse_locale_list(&String::from_utf8_lossy(&out.stdout))
    });
    let output = probe("gst-inspect-1.0", &[]);
    let mut gstreamer = GStreamerReport {
        inspector_found: output.is_some(),
        ..Default::default()
    };
    let listing = output
        .as_ref()
        .filter(|out| out.status_code == Some(0))
        .map(|out| String::from_utf8_lossy(&out.stdout))
        .unwrap_or_default();
    let elements: HashSet<_> = listing
        .lines()
        .filter_map(|line| line.split(':').nth(1).map(str::trim))
        .collect();
    for &element in REQUIRED_GSTREAMER_ELEMENTS {
        if elements.contains(element) {
            gstreamer.present.push(element.into());
        } else {
            gstreamer.missing.push(element.into());
        }
    }
    let gpus = probe("lspci", &[])
        .filter(|out| out.status_code == Some(0))
        .map(|out| parse_lspci_gpus(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or_default();
    let multi_gpu_detected = gpus.len() > 1;
    let wine_gecko_system = Path::new("/usr/share/wine/gecko").is_dir();
    let available_disk_bytes = available_disk_bytes(target_disk_path);
    let disk_status = classify_disk_space(available_disk_bytes);
    let mut warnings = Vec::new();
    if !ja_jp_locale {
        warnings.push(
            "Host ja_JP.UTF-8 locale not detected. Japanese text may display incorrectly.".into(),
        );
    }
    if !gstreamer.inspector_found {
        warnings
            .push("Could not run gst-inspect-1.0 to check system Wine cutscene support.".into());
    } else if !gstreamer.missing.is_empty() {
        warnings.push(format!(
            "Missing GStreamer elements for system Wine: {}",
            gstreamer.missing.join(", ")
        ));
    }
    if !wine_gecko_system {
        warnings.push("System Wine Gecko not detected. Launcher news may appear blank.".into());
    }
    if gpus.is_empty() {
        warnings.push("Could not identify a GPU with lspci.".into());
    } else if multi_gpu_detected {
        warnings.push("Multiple GPUs detected. Check which GPU the game uses.".into());
    }
    match disk_status {
        DiskSpaceStatus::Unknown => warnings.push("Could not determine free disk space.".into()),
        DiskSpaceStatus::Insufficient => {
            warnings.push("Less than the required 48 GiB available.".into())
        }
        DiskSpaceStatus::MinimumOnly => {
            warnings.push("Less than the recommended 60 GiB available.".into())
        }
        DiskSpaceStatus::Sufficient => {}
    }
    DependencyReport {
        ja_jp_locale,
        gstreamer,
        wine_gecko_system,
        winetricks: find_in_path("winetricks", &[]),
        gamescope: find_in_path("gamescope", &[]),
        available_disk_bytes,
        disk_status,
        gpus,
        multi_gpu_detected,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{FakeProcessRunner, ProcessOutput};

    #[test]
    fn locale_and_pci_classes() {
        for locale in ["ja_JP.utf8", "JA_jp.UtF-8"] {
            assert!(parse_locale_list(&format!("C\n {locale}  \n")));
        }
        assert!(!parse_locale_list("ja_JP\nja_JP.UTF-8@mod\nen_US.UTF-8"));
        let pci = "01:00.0 VGA compatible controller: AMD\n\
                   01:00.1 Audio device: Display controller audio\n\
                   02:00.0 3D controller: NVIDIA\n\
                   0000:03:00.0 Display controller: Intel  ";
        assert_eq!(
            parse_lspci_gpus(pci),
            [
                "01:00.0 VGA compatible controller: AMD",
                "02:00.0 3D controller: NVIDIA",
                "0000:03:00.0 Display controller: Intel"
            ]
        );
    }

    #[test]
    fn inspector_uses_exit_status_and_scrubbed_argv() {
        let runner = FakeProcessRunner::default();
        let output = |code, text: &str| {
            Ok(ProcessOutput {
                status_code: Some(code),
                stdout: text.as_bytes().to_vec(),
                ..Default::default()
            })
        };
        runner
            .outputs
            .borrow_mut()
            .push_back(output(0, "ja_JP.utf8"));
        runner.outputs.borrow_mut().push_back(output(0,
            "asf:  asfdemux: demux\nlibav: avdec_wmav2: audio\nvideo: videoconvert: convert\n\
             audio: audioconvert: avdec_wmv3\naudio: audioresample: resample\navdec_wmv3: other: decoder"
        ));
        runner.outputs.borrow_mut().push_back(output(
            0,
            "00:01.0 VGA compatible controller: A\n00:02.0 Display controller: B",
        ));
        let report = collect_dependencies(Path::new("/"), &runner);
        assert!(report.ja_jp_locale && report.multi_gpu_detected);
        assert!(report.gstreamer.inspector_found);
        assert_eq!(report.gstreamer.missing, ["avdec_wmv3"]);
        assert_eq!(report.gstreamer.present.len(), 5);
        let calls = runner.calls.borrow();
        assert!(calls.iter().all(|c| c.scrub_appimage_env));
        assert_eq!(calls[0].args, ["-a"]);
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[1].program, Path::new("gst-inspect-1.0"));
        assert!(calls[1].args.is_empty());
        assert_eq!(calls[1].env["XDG_CACHE_HOME"], "/dev/null");
        assert_eq!(calls.last().unwrap().program, Path::new("lspci"));
    }

    #[test]
    fn failed_inspector_discounts_partial_output() {
        let runner = FakeProcessRunner::default();
        runner.outputs.borrow_mut().extend([
            Ok(ProcessOutput::default()),
            Ok(ProcessOutput {
                status_code: Some(1),
                stdout: b"asf: asfdemux: demux".to_vec(),
                ..Default::default()
            }),
            Ok(ProcessOutput::default()),
        ]);
        let report = collect_dependencies(Path::new("/"), &runner);
        assert!(report.gstreamer.inspector_found);
        assert_eq!(report.gstreamer.missing, REQUIRED_GSTREAMER_ELEMENTS);
    }

    #[test]
    fn missing_tools_are_nonfatal() {
        let runner = FakeProcessRunner::default();
        runner
            .outputs
            .borrow_mut()
            .extend((0..3).map(|_| Err(crate::CoreError::Io(std::io::ErrorKind::NotFound.into()))));
        let report = collect_dependencies(Path::new("/"), &runner);
        assert!(!report.gstreamer.inspector_found && !report.ja_jp_locale);
        assert_eq!(report.gstreamer.missing, REQUIRED_GSTREAMER_ELEMENTS);
        assert!(report.warnings.iter().any(|w| w.contains("gst-inspect")));
    }

    #[test]
    fn disk_boundaries_and_uncreated_subdirectory() {
        use DiskSpaceStatus::*;
        assert_eq!(classify_disk_space(None), Unknown);
        assert_eq!(classify_disk_space(Some(48 * GIB - 1)), Insufficient);
        assert_eq!(classify_disk_space(Some(48 * GIB)), MinimumOnly);
        assert_eq!(classify_disk_space(Some(60 * GIB - 1)), MinimumOnly);
        assert_eq!(classify_disk_space(Some(60 * GIB)), Sufficient);
        let tmp = tempfile::tempdir().unwrap();
        assert!(available_disk_bytes(&tmp.path().join("missing/child")).is_some());
        assert!(!tmp.path().join("missing").exists());
    }
}
