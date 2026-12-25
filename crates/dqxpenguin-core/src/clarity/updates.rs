//! Read-only release metadata. Asset URLs never determine download destinations.
use std::time::Duration;

use reqwest::{Client, Url, header::ACCEPT, redirect};
use serde::{Deserialize, Serialize};

use super::{ClarityStatus, ENGLISH_PACK_FILE};
use crate::{CoreError, Result};

pub const CLARITY_RELEASES_API_URL: &str =
    "https://api.github.com/repos/dqx-translation-project/dqxclarity/releases/latest";
const MAX_RELEASE_JSON_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClarityUpstreamRelease {
    pub tag_name: String,
    pub normalized_version: String,
    pub published_at: Option<String>,
    pub clarity_zip_sha256: Option<String>,
    pub english_pack_sha256: Option<String>,
    pub english_pack_updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClarityUpdateSummary {
    pub clarity_update_available: bool,
    pub english_pack_update_available: bool,
    pub installed_clarity_version: Option<String>,
    pub latest_clarity_version: String,
    pub english_pack_updated_at: Option<String>,
}

impl ClarityUpdateSummary {
    pub fn has_any_update(&self) -> bool {
        self.clarity_update_available || self.english_pack_update_available
    }
}

#[derive(Clone, Copy)]
enum Policy {
    Production,
    #[cfg(test)]
    Loopback,
}

impl Policy {
    fn allows(self, url: &Url) -> bool {
        if !url.username().is_empty() || url.password().is_some() {
            return false;
        }
        match self {
            Self::Production => {
                url.scheme() == "https"
                    && url.host_str() == Some("api.github.com")
                    && url.port().is_none()
            }
            #[cfg(test)]
            Self::Loopback => url.scheme() == "http" && url.host_str() == Some("127.0.0.1"),
        }
    }
}

pub async fn fetch_latest_clarity_release() -> Result<ClarityUpstreamRelease> {
    fetch(CLARITY_RELEASES_API_URL, Policy::Production).await
}

async fn fetch(url: &str, policy: Policy) -> Result<ClarityUpstreamRelease> {
    let url = Url::parse(url)
        .ok()
        .filter(|url| policy.allows(url))
        .ok_or(CoreError::InvalidDownloadUrl)?;
    let transport = |e: reqwest::Error| CoreError::ClarityDownload(e.without_url());
    let builder = Client::builder()
        .user_agent(concat!("DQXPenguin/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(15))
        .referer(false)
        .redirect(redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() <= 3 && policy.allows(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }));
    #[cfg(test)]
    let builder = if matches!(policy, Policy::Loopback) {
        builder.no_proxy()
    } else {
        builder
    };
    let mut response = builder
        .build()
        .map_err(transport)?
        .get(url)
        .header(ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(transport)?
        .error_for_status()
        .map_err(transport)?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(CoreError::InvalidDownloadUrl);
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_RELEASE_JSON_BYTES as u64)
    {
        return Err(CoreError::ArchiveLimitExceeded(
            "Clarity release JSON bytes",
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if chunk.len() > MAX_RELEASE_JSON_BYTES - bytes.len() {
            return Err(CoreError::ArchiveLimitExceeded(
                "Clarity release JSON bytes",
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    parse_clarity_release_json(&bytes)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    #[serde(default)]
    digest: serde_json::Value,
    updated_at: Option<String>,
}

impl Asset {
    fn sha256(&self) -> Option<String> {
        let hex = self.digest.as_str()?.strip_prefix("sha256:")?;
        (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hex.to_ascii_lowercase())
    }
}

fn normalize(version: &str) -> &str {
    version.trim().trim_start_matches(['v', 'V'])
}

pub fn parse_clarity_release_json(bytes: &[u8]) -> Result<ClarityUpstreamRelease> {
    if bytes.len() > MAX_RELEASE_JSON_BYTES {
        return Err(CoreError::ArchiveLimitExceeded(
            "Clarity release JSON bytes",
        ));
    }
    let release: Release =
        serde_json::from_slice(bytes).map_err(|_| CoreError::InvalidClarityLayout)?;
    let normalized_version = normalize(&release.tag_name).to_owned();
    if normalized_version.is_empty() || release.tag_name.chars().any(char::is_control) {
        return Err(CoreError::InvalidClarityTag);
    }
    let asset = |name: &str| release.assets.iter().find(|a| a.name == name);
    let english = asset("english.clpk");
    Ok(ClarityUpstreamRelease {
        tag_name: release.tag_name,
        normalized_version,
        published_at: release.published_at,
        clarity_zip_sha256: asset("dqxclarity.zip").and_then(Asset::sha256),
        english_pack_sha256: english.and_then(Asset::sha256),
        english_pack_updated_at: english.and_then(|a| a.updated_at.clone()),
    })
}

fn newer(latest: &str, installed: &str) -> bool {
    fn numeric(version: &str) -> Option<Vec<u64>> {
        version
            .split('.')
            .map(|s| {
                if s.bytes().all(|b| b.is_ascii_digit()) {
                    s.parse().ok()
                } else {
                    None
                }
            })
            .collect()
    }
    let installed = normalize(installed);
    match (numeric(latest), numeric(installed)) {
        (Some(mut remote), Some(mut local)) => {
            let len = remote.len().max(local.len());
            remote.resize(len, 0);
            local.resize(len, 0);
            remote > local
        }
        _ => latest != installed,
    }
}

pub fn evaluate_clarity_updates(
    status: &ClarityStatus,
    release: &ClarityUpstreamRelease,
) -> ClarityUpdateSummary {
    let english = status.language_packs.iter().find(|pack| {
        pack.path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(ENGLISH_PACK_FILE))
            || (status.language_packs.len() == 1
                && pack.language.as_deref().is_some_and(|lang| {
                    lang.eq_ignore_ascii_case("en") || lang.eq_ignore_ascii_case("English")
                }))
    });
    ClarityUpdateSummary {
        clarity_update_available: status.installed
            && status
                .version_update
                .as_deref()
                .is_none_or(|installed| newer(&release.normalized_version, installed)),
        english_pack_update_available: status.installed
            && release
                .english_pack_sha256
                .as_deref()
                .is_some_and(|remote| {
                    english
                        .is_none_or(|pack| !pack.observed_file_sha256.eq_ignore_ascii_case(remote))
                }),
        installed_clarity_version: status.version_update.clone(),
        latest_clarity_version: release.normalized_version.clone(),
        english_pack_updated_at: release.english_pack_updated_at.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clarity::{inspect_clarity_status, inspect_clpk};
    use std::{
        fs,
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    #[test]
    fn parses_release_and_compares_version_components() {
        let tmp = tempfile::tempdir().unwrap();
        let mut status = inspect_clarity_status(tmp.path()).unwrap();
        let json = serde_json::json!({
            "tag_name":"V6.10.0", "published_at":"2026-12-01",
            "assets":[
                {"name":"dqxclarity.zip","digest":format!("sha256:{}", "AB".repeat(32))},
                {"name":"english.clpk","digest":format!("sha256:{}", "cd".repeat(32)), "updated_at":"2026-12-02"}
            ]
        });
        let mut release = parse_clarity_release_json(json.to_string().as_bytes()).unwrap();
        assert_eq!(release.normalized_version, "6.10.0");
        assert_eq!(release.published_at.as_deref(), Some("2026-12-01"));
        assert_eq!(release.clarity_zip_sha256, Some("ab".repeat(32)));
        assert_eq!(release.english_pack_sha256, Some("cd".repeat(32)));
        assert_eq!(
            release.english_pack_updated_at.as_deref(),
            Some("2026-12-02")
        );
        assert!(!evaluate_clarity_updates(&status, &release).has_any_update());
        status.installed = true;
        for (local, expected) in [
            (None, true),
            (Some(""), true),
            (Some("6.9.0"), true),
            (Some("v6.10"), false),
            (Some("6.10.0"), false),
            (Some("6.10.0.1"), false),
        ] {
            status.version_update = local.map(str::to_owned);
            let result = evaluate_clarity_updates(&status, &release);
            assert_eq!(result.clarity_update_available, expected);
            assert!(result.english_pack_update_available);
        }
        status.version_update = Some("6.10.0".into());
        release = parse_clarity_release_json(br#"{"tag_name":"v6.9.0"}"#).unwrap();
        assert!(!evaluate_clarity_updates(&status, &release).has_any_update());
        release = parse_clarity_release_json(br#"{"tag_name":"vnext"}"#).unwrap();
        assert!(evaluate_clarity_updates(&status, &release).has_any_update());
        status.version_update = Some("Vnext".into());
        assert!(!evaluate_clarity_updates(&status, &release).has_any_update());
        assert!(parse_clarity_release_json(br#"{"tag_name":"v"}"#).is_err());
    }

    #[test]
    fn matches_pack_by_filename_or_unambiguous_language_and_requires_valid_digest() {
        let tmp = tempfile::tempdir().unwrap();
        let mut status = inspect_clarity_status(tmp.path()).unwrap();
        status.installed = true;
        status.version_update = Some("1".into());
        let path = tmp.path().join("other.clpk");
        let header = br#"{"language":"English"}"#;
        let empty = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()))
            .finish()
            .unwrap()
            .into_inner();
        fs::write(
            &path,
            [
                b"CLPK\x01".as_slice(),
                &(header.len() as u16).to_be_bytes(),
                header,
                &empty,
            ]
            .concat(),
        )
        .unwrap();
        let pack = inspect_clpk(&path).unwrap();
        let mut release = parse_clarity_release_json(br#"{"tag_name":"1"}"#).unwrap();
        release.english_pack_sha256 = Some(pack.observed_file_sha256.to_ascii_uppercase());
        status.language_packs.push(pack.clone());
        let update =
            |s: &ClarityStatus| evaluate_clarity_updates(s, &release).english_pack_update_available;
        assert!(!update(&status));
        status.language_packs.push(pack);
        assert!(update(&status));
        status.language_packs[0].path = "EN.ClPk".into();
        assert!(!update(&status));
        status.language_packs[0].observed_file_sha256 = "ff".repeat(32);
        assert!(update(&status));
        for asset in [
            serde_json::json!({}),
            serde_json::json!({"digest":null}),
            serde_json::json!({"digest":"sha256:short"}),
            serde_json::json!({"digest":format!("sha256:{}", "z".repeat(64))}),
            serde_json::json!({"digest":format!("sha512:{}", "a".repeat(64))}),
        ] {
            let mut json = serde_json::json!({"tag_name":"1","assets":[asset]});
            json["assets"][0]["name"] = "english.clpk".into();
            let release = parse_clarity_release_json(json.to_string().as_bytes()).unwrap();
            assert_eq!(release.english_pack_sha256, None);
            assert!(!evaluate_clarity_updates(&status, &release).has_any_update());
        }
    }

    fn serve(headers: &str, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let headers = headers.to_owned();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = BufReader::new(&stream)
                .lines()
                .map(|s| s.unwrap().to_ascii_lowercase())
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            assert!(request.contains(&format!(
                "user-agent: dqxpenguin/{}",
                env!("CARGO_PKG_VERSION")
            )));
            assert!(request.contains(&"accept: application/vnd.github+json".to_owned()));
            write!(stream, "HTTP/1.1 {headers}\r\nConnection: close\r\n\r\n").unwrap();
            let _ = stream.write_all(&body);
        });
        format!("http://{addr}/latest?token=SYNTHETIC_TOKEN")
    }

    #[tokio::test]
    async fn restricts_hosts_redirects_and_response_size_and_redacts_errors() {
        assert!(Policy::Production.allows(&Url::parse(CLARITY_RELEASES_API_URL).unwrap()));
        for url in [
            "http://api.github.com",
            "https://api.github.com:8443",
            "https://user@api.github.com",
            "https://api.github.com.invalid",
        ] {
            assert!(!Policy::Production.allows(&Url::parse(url).unwrap()));
        }
        let url = serve("200 OK", br#"{"tag_name":"v1"}"#.to_vec());
        assert_eq!(
            fetch(&url, Policy::Loopback)
                .await
                .unwrap()
                .normalized_version,
            "1"
        );
        for (headers, body) in [
            ("302 Found\r\nLocation: https://example.invalid/", vec![]),
            ("200 OK\r\nContent-Length: 262145", vec![]),
            ("200 OK", vec![b' '; MAX_RELEASE_JSON_BYTES + 1]),
            ("403 Forbidden", vec![]),
            ("200 OK\r\nContent-Length: 50", vec![]),
        ] {
            let url = serve(headers, body);
            let err = fetch(&url, Policy::Loopback).await.unwrap_err();
            let message = format!("{err} {err:?}");
            assert!(!message.contains("SYNTHETIC_TOKEN") && !message.contains("http://"));
            match headers {
                s if s.starts_with("302") => assert!(matches!(err, CoreError::InvalidDownloadUrl)),
                "200 OK" | "200 OK\r\nContent-Length: 262145" => {
                    assert!(matches!(err, CoreError::ArchiveLimitExceeded(_)))
                }
                _ => assert!(matches!(err, CoreError::ClarityDownload(_))),
            }
        }
    }
}
