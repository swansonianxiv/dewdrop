use crate::{CoreError, Result};
use reqwest::Url;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeProvider {
    ProtonCachyOsSlr,
    GeProton,
    UmuZipapp,
}

impl RuntimeProvider {
    pub(super) fn directory(self) -> &'static str {
        match self {
            Self::ProtonCachyOsSlr => "proton-cachyos",
            Self::GeProton => "ge-proton",
            Self::UmuZipapp => "umu",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum RuntimeChannelStatus {
    VerifiedRecommended,
    ApprovedTest,
    Legacy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RuntimeRelease {
    pub id: String,
    pub provider: RuntimeProvider,
    pub release_tag: String,
    pub source_commit: String,
    pub asset_name: String,
    pub download_url: String,
    pub archive_size: u64,
    pub sha256: String,
    pub sha512: Option<String>,
    pub required_steamrt_appid: Option<u32>,
    pub status: RuntimeChannelStatus,
}

#[derive(Debug, Serialize)]
pub struct RuntimeCatalog {
    pub releases: Vec<RuntimeRelease>,
}

impl RuntimeCatalog {
    pub fn get(&self, id: &str) -> Option<&RuntimeRelease> {
        self.releases.iter().find(|release| release.id == id)
    }

    // [CONFIRMED FROM SOURCE] December 2026 pins, docs/RESEARCH.md §4.1.
    pub fn builtin() -> Self {
        use RuntimeChannelStatus::*;
        use RuntimeProvider::*;
        Self {
            releases: vec![
                RuntimeRelease {
                    id: "proton-cachyos-11.0-20261204-slr".into(),
                    provider: ProtonCachyOsSlr,
                    release_tag: "cachyos-11.0-20261204-slr".into(),
                    source_commit: "e4b9e4a2085d61d6178b0e14016d758e222f70a4".into(),
                    asset_name: "proton-cachyos-11.0-20261204-slr-x86_64.tar.xz".into(),
                    download_url: "https://github.com/CachyOS/proton-cachyos/releases/download/cachyos-11.0-20261204-slr/proton-cachyos-11.0-20261204-slr-x86_64.tar.xz".into(),
                    archive_size: 349_527_564,
                    sha256: "16c7ce58c51379210e80c6ea90df688b86bcae7bfe3824acf7d558446a2b5cf9".into(),
                    sha512: Some("107a7eed1eff32bd603abc770d384a2db06299e1eeeed73d90b102c0cc294407a5dfb1ed3770a519a1dc21c5142ccf1325f3aee4904073f8e141fa2abfb9754c".into()),
                    required_steamrt_appid: Some(4183110),
                    status: VerifiedRecommended,
                },
                RuntimeRelease {
                    id: "GE-Proton11-19-x86_64".into(),
                    provider: GeProton,
                    release_tag: "GE-Proton11-19".into(),
                    source_commit: "ba902ccae8f8a56cce149154490078c8f0b780be".into(),
                    asset_name: "GE-Proton11-19-x86_64.tar.gz".into(),
                    download_url: "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/GE-Proton11-19/GE-Proton11-19-x86_64.tar.gz".into(),
                    archive_size: 599_002_993,
                    sha256: "84f8a906b3bf0597489050ddc709f205ba13668debeb412e26c921675b877f9f".into(),
                    sha512: Some("b50f3727df97500a25964e17325383498a9aab774851197cb08f78b3c4dd91a05b40b299b33816eb5dfbadabe8bb8ac988a1cd9890c9aef3c5c2eee596e71dc5".into()),
                    required_steamrt_appid: Some(4183110),
                    status: ApprovedTest,
                },
                RuntimeRelease {
                    id: "umu-launcher-1.4.4-zipapp".into(),
                    provider: UmuZipapp,
                    release_tag: "1.4.4".into(),
                    source_commit: "cf3d1b107147480c447ffbfb3f789dc74335074c".into(),
                    asset_name: "umu-launcher-1.4.4-zipapp.tar".into(),
                    download_url: "https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.4/umu-launcher-1.4.4-zipapp.tar".into(),
                    archive_size: 430_080,
                    sha256: "eb590691841f7fad3fc3ad8fd5db4ccb87849fe7948e62b28ece7a4ee48cc851".into(),
                    sha512: None,
                    required_steamrt_appid: None,
                    status: ApprovedTest,
                },
            ],
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum DownloadPolicy {
    Production,
    #[cfg(test)]
    Loopback,
}

impl DownloadPolicy {
    pub(super) fn allows(self, url: &Url) -> bool {
        if !url.username().is_empty() || url.password().is_some() {
            return false;
        }
        match self {
            Self::Production => {
                url.scheme() == "https"
                    && url.port().is_none()
                    && matches!(
                        url.host_str(),
                        Some(
                            "github.com"
                                | "objects.githubusercontent.com"
                                | "release-assets.githubusercontent.com"
                        )
                    )
            }
            #[cfg(test)]
            Self::Loopback => url.scheme() == "http" && url.host_str() == Some("127.0.0.1"),
        }
    }

    pub(super) fn parse(self, raw: &str) -> Result<Url> {
        Url::parse(raw)
            .ok()
            .filter(|url| raw.starts_with(&format!("{}://", url.scheme())) && self.allows(url))
            .ok_or(CoreError::InvalidDownloadUrl)
    }
}

pub fn validate_download_url(raw: &str) -> Result<Url> {
    DownloadPolicy::Production.parse(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_pins_and_hosts() {
        for release in RuntimeCatalog::builtin().releases {
            let url = validate_download_url(&release.download_url).unwrap();
            assert!(url.path().ends_with(&release.asset_name));
            assert_eq!(release.sha256.len(), 64);
            assert_eq!(release.source_commit.len(), 40);
            if let Some(hash) = release.sha512 {
                assert_eq!(hash.len(), 128);
            }
        }
        for raw in [
            "http://github.com",
            "http://127.0.0.1:80",
            "https://github.com.evil.example",
            "https://evil@github.com",
            "https://github.com:444",
            "https:github.com",
        ] {
            assert!(validate_download_url(raw).is_err());
        }
    }
}
