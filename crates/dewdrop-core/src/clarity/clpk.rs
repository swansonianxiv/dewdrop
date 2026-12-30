//! Read-only CLPK v1 inspection. Never unpack a language pack or follow its update URL.
use std::{
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use super::open_regular;
use crate::{CoreError, Result};

const MAX_PACK_BYTES: u64 = 256 * 1024 * 1024;
pub(crate) const MAX_CLPK_ENTRIES: usize = 8192;
const EXECUTABLE_SUFFIXES: &[&str] = &[
    ".dll", ".exe", ".bat", ".cmd", ".ps1", ".vbs", ".scr", ".msi", ".com", ".cpl", ".ocx", ".asi",
    ".sys", ".js", ".jse", ".wsf", ".wsh", ".hta", ".lnk", ".reg",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ClpkDigestStatus {
    MatchesSelfDeclaredHeader,
    MismatchWithHeader { declared: String, actual: String },
    NoHeaderDigest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClpkInspection {
    pub path: PathBuf,
    pub format_version: u8,
    pub language: Option<String>,
    pub author: Option<String>,
    pub built_at: Option<String>,
    pub download_url: Option<String>,
    pub file_size: u64,
    pub observed_file_sha256: String,
    pub observed_payload_sha256: String,
    pub digest_status: ClpkDigestStatus,
    pub entry_count: usize,
    pub executable_entries: Vec<String>,
    pub has_executable_plugins: bool,
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
struct Header {
    sha: Option<String>,
    language: Option<String>,
    author: Option<String>,
    #[serde(alias = "builtAt")]
    built_at: Option<BuildTime>,
    download_url: Option<String>,
}

// ClpkFormat.cs stores Unix seconds. Also accept textual timestamps.
#[derive(Deserialize)]
#[serde(untagged)]
enum BuildTime {
    Seconds(i64),
    Text(String),
}

pub fn inspect_clpk(path: &Path) -> Result<ClpkInspection> {
    inspect_file(path, open_regular(path)?)
}

// Both raw inspection and extraction must validate directories before skipping them.
pub(super) fn checked_file_name(
    payload: &[u8],
    offset: &mut u64,
    entry: &zip::read::ZipFile<'_, impl Read>,
) -> Result<Option<String>> {
    crate::archive::advance_zip_central_header(
        offset,
        entry.central_header_start(),
        || CoreError::InvalidClpk("duplicate ZIP entry"),
        |at, lengths| {
            let at = at as usize;
            lengths.copy_from_slice(
                payload
                    .get(at..at + 6)
                    .ok_or(CoreError::InvalidClpk("truncated ZIP header"))?,
            );
            Ok(())
        },
    )?;
    let name = entry.name()?.replace('\\', "/");
    if entry.enclosed_name().is_none()
        || name.starts_with('/')
        || name.contains(':')
        || name.split('/').any(|part| part == "..")
    {
        return Err(CoreError::InvalidClpk("unsafe ZIP entry"));
    }
    let mode = entry.unix_mode().unwrap_or(0);
    match (mode & 0o170000, entry.is_dir()) {
        (0 | 0o040000, true) if entry.size() == 0 => Ok(None),
        (0 | 0o100000, false) => Ok(Some(name)),
        _ => Err(CoreError::InvalidClpk("unsafe ZIP entry")),
    }
}

pub(super) fn inspect_file(path: &Path, file: std::fs::File) -> Result<ClpkInspection> {
    if file.metadata()?.len() > MAX_PACK_BYTES {
        return Err(CoreError::ArchiveLimitExceeded("CLPK bytes"));
    }
    let mut bytes = Vec::new();
    if file.take(MAX_PACK_BYTES + 1).read_to_end(&mut bytes)? as u64 > MAX_PACK_BYTES {
        return Err(CoreError::ArchiveLimitExceeded("CLPK bytes"));
    }
    let [b'C', b'L', b'P', b'K', version, hi, lo, body @ ..] = bytes.as_slice() else {
        return Err(CoreError::InvalidClpk("missing or invalid magic/header"));
    };
    if *version != 1 {
        return Err(CoreError::InvalidClpk("unsupported format version"));
    }
    let len = u16::from_be_bytes([*hi, *lo]) as usize;
    if len == 0 || len >= body.len() {
        return Err(CoreError::InvalidClpk(
            "empty or truncated metadata or payload",
        ));
    }
    let (metadata, payload) = body.split_at(len);
    let header: Header = serde_json::from_slice(metadata)
        .map_err(|_| CoreError::InvalidClpk("invalid JSON metadata"))?;
    let mut zip = ZipArchive::new(Cursor::new(payload))?;
    if zip.offset() != 0 {
        return Err(CoreError::InvalidClpk("unexpected data before ZIP"));
    }
    if zip.len() > MAX_CLPK_ENTRIES {
        return Err(CoreError::ArchiveLimitExceeded("CLPK entry count"));
    }
    let mut offset = zip.central_directory_start();
    let mut executable_entries = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i)?;
        let Some(name) = checked_file_name(payload, &mut offset, &entry)? else {
            continue;
        };
        let lower = name.trim_end_matches([' ', '.']).to_ascii_lowercase();
        if EXECUTABLE_SUFFIXES.iter().any(|ext| lower.ends_with(ext)) {
            executable_entries.push(entry.name()?.into_owned());
        }
    }
    let mut warnings = Vec::new();
    let has_executable_plugins = !executable_entries.is_empty();
    if has_executable_plugins {
        warnings.push(
            "This pack contains executable code. Only use packs from a trusted source.".into(),
        );
    }
    let actual = hex::encode(Sha256::digest(payload));
    let digest_status = match header.sha.filter(|s| !s.trim().is_empty()) {
        None => {
            warnings.push("No payload SHA-256 was declared.".into());
            ClpkDigestStatus::NoHeaderDigest
        }
        Some(declared) if actual.eq_ignore_ascii_case(&declared) => {
            ClpkDigestStatus::MatchesSelfDeclaredHeader
        }
        Some(declared) => {
            warnings.push(
                "The ZIP payload SHA-256 differs from the header. Do not use this pack.".into(),
            );
            ClpkDigestStatus::MismatchWithHeader {
                declared,
                actual: actual.clone(),
            }
        }
    };
    Ok(ClpkInspection {
        path: path.into(),
        format_version: *version,
        language: header.language,
        author: header.author,
        built_at: header.built_at.map(|t| match t {
            BuildTime::Seconds(n) => n.to_string(),
            BuildTime::Text(s) => s,
        }),
        download_url: header.download_url,
        file_size: bytes.len() as u64,
        observed_file_sha256: hex::encode(Sha256::digest(&bytes)),
        observed_payload_sha256: actual,
        digest_status,
        entry_count: zip.len(),
        executable_entries,
        has_executable_plugins,
        warnings,
    })
}

#[cfg(test)]
pub(super) mod fixtures {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    pub(crate) fn files(names: &[&str]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in names {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"dummy").unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    pub(crate) fn directories(count: usize) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..count {
            zip.add_directory(format!("dir{i}/"), SimpleFileOptions::default())
                .unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    pub(crate) fn first_header(payload: &mut [u8]) -> &mut [u8] {
        let start = payload.windows(4).position(|p| p == b"PK\x01\x02").unwrap();
        &mut payload[start..start + 46]
    }

    pub(crate) fn special_file(mode: u16) -> Vec<u8> {
        let mut payload = files(&["special"]);
        first_header(&mut payload)[40..42].copy_from_slice(&mode.to_le_bytes());
        payload
    }
}

#[cfg(test)]
mod tests {
    use super::{fixtures::*, *};
    use std::{fs, os::unix::fs::symlink};

    fn pack(names: &[&str], sha: Option<&str>) -> Vec<u8> {
        wrap_payload(files(names), sha)
    }

    fn wrap_payload(payload: Vec<u8>, sha: Option<&str>) -> Vec<u8> {
        let mut header = serde_json::json!({"language":"English","builtAt":1234,"unknown":[1,2]});
        if let Some(sha) = sha {
            header["sha"] = if sha == "match" {
                hex::encode(Sha256::digest(&payload))
            } else {
                sha.to_owned()
            }
            .into();
        }
        let header = header.to_string();
        [
            b"CLPK\x01",
            (header.len() as u16).to_be_bytes().as_slice(),
            header.as_bytes(),
            &payload,
        ]
        .concat()
    }

    #[test]
    fn rejects_duplicate_central_entries_and_special_modes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.clpk");
        let mut payload = files(&["one", "two"]);
        for i in 0..payload.len() - 2 {
            if &payload[i..i + 3] == b"two" {
                payload[i..i + 3].copy_from_slice(b"one");
            }
        }
        fs::write(&path, wrap_payload(payload, None)).unwrap();
        assert!(matches!(
            inspect_clpk(&path),
            Err(CoreError::InvalidClpk("duplicate ZIP entry"))
        ));
        for mode in [0o010000, 0o020000, 0o040000, 0o060000, 0o120000, 0o140000] {
            fs::write(&path, wrap_payload(special_file(mode), None)).unwrap();
            assert!(matches!(
                inspect_clpk(&path),
                Err(CoreError::InvalidClpk("unsafe ZIP entry"))
            ));
        }
    }

    #[test]
    fn counts_directories_toward_the_entry_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dirs.clpk");
        fs::write(&path, wrap_payload(directories(MAX_CLPK_ENTRIES), None)).unwrap();
        assert_eq!(inspect_clpk(&path).unwrap().entry_count, MAX_CLPK_ENTRIES);
        fs::write(&path, wrap_payload(directories(MAX_CLPK_ENTRIES + 1), None)).unwrap();
        assert!(matches!(
            inspect_clpk(&path),
            Err(CoreError::ArchiveLimitExceeded("CLPK entry count"))
        ));
    }

    #[test]
    fn flags_executable_plugins_scripts_and_shortcuts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugins.clpk");
        let names = [
            "tool.com",
            "panel.cpl",
            "control.ocx",
            "plugin.asi",
            "driver.sys",
            "test.js",
            "test.jse",
            "test.wsf",
            "test.wsh",
            "app.hta",
            "shortcut.lnk",
            "keys.REG. ",
        ];
        fs::write(&path, pack(&names, None)).unwrap();
        let report = inspect_clpk(&path).unwrap();
        assert!(report.has_executable_plugins);
        assert_eq!(report.executable_entries, names);
    }

    #[test]
    fn inspects_both_digests_and_plugins_without_extracting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("english.clpk");
        let names = [
            "plugins/textfix.dll",
            "plugins/textscroll.dll",
            "RUN.Ps1",
            "data.txt",
        ];
        let bytes = pack(&names, Some("match"));
        fs::write(&path, &bytes).unwrap();
        let report = inspect_clpk(&path).unwrap();
        assert_eq!(
            report.digest_status,
            ClpkDigestStatus::MatchesSelfDeclaredHeader
        );
        assert_eq!(
            report.observed_file_sha256,
            hex::encode(Sha256::digest(&bytes))
        );
        assert_eq!(report.built_at.as_deref(), Some("1234"));
        assert_eq!(report.entry_count, 4);
        assert!(report.has_executable_plugins && !report.warnings.is_empty());
        assert_eq!(report.executable_entries, names[..3]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        for sha in [None, Some("wrong")] {
            fs::write(&path, pack(&["data"], sha)).unwrap();
            let report = inspect_clpk(&path).unwrap();
            assert!(!report.has_executable_plugins && !report.warnings.is_empty());
            match report.digest_status {
                ClpkDigestStatus::NoHeaderDigest => assert!(sha.is_none()),
                ClpkDigestStatus::MismatchWithHeader { declared, actual } => {
                    assert_eq!(declared, sha.unwrap());
                    assert_eq!(actual, report.observed_payload_sha256);
                }
                _ => panic!("unexpected match"),
            }
        }
    }

    #[test]
    fn rejects_malformed_oversize_linked_and_unsafe_packs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.clpk");
        let good = pack(&["data"], None);
        for index in [0, 4] {
            let mut bad = good.clone();
            bad[index] ^= 1;
            fs::write(&path, bad).unwrap();
            assert!(inspect_clpk(&path).is_err());
        }
        for bad in [
            &good[..6],
            &good[..10],
            &good[..good.len() - 10],
            b"CLPK\x01\0\0junk",
            &pack(&["..\\bad.dll"], None),
        ] {
            fs::write(&path, bad).unwrap();
            assert!(inspect_clpk(&path).is_err());
        }
        fs::write(&path, good).unwrap();
        let link = dir.path().join("link.clpk");
        symlink(&path, &link).unwrap();
        assert!(inspect_clpk(&link).is_err());
        fs::File::create(&path)
            .unwrap()
            .set_len(MAX_PACK_BYTES + 1)
            .unwrap();
        assert!(inspect_clpk(&path).is_err());
    }
}
