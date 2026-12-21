//! Read-only fetcher for official rotating Dragon Quest X banners from hiroba.dqx.jp.
//! Never bundles copyrighted images; fetches live at runtime only when enabled.
use std::{
    collections::HashSet,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

use reqwest::{Client, Url, redirect};

use crate::{
    CoreError, Result,
    host_env::{apply_scrubbed_env, find_in_path},
};

pub const HIROBA_TOP_URL: &str = "https://hiroba.dqx.jp/sc/";
const HIROBA_ORIGIN: &str = "https://hiroba.dqx.jp";
const MAX_HTML_BYTES: usize = 512 * 1024;
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_BANNERS: usize = 12;
const ALLOWED_LINK_HOSTS: &[&str] = &[
    "hiroba.dqx.jp",
    "support.jp.square-enix.com",
    "store.jp.square-enix.com",
];
const ALLOWED_IMAGE_HOSTS: &[&str] = &["cache.hiroba.dqx.jp", "hiroba.dqx.jp"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BannerItem {
    pub title: String,
    pub link_url: String,
    pub image_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedBanner {
    pub title: String,
    pub link_url: String,
    pub image_bytes: Vec<u8>,
}

#[derive(Clone, Copy)]
enum Policy {
    Production,
    #[cfg(test)]
    Loopback,
}

impl Policy {
    fn allows_host(self, url: &Url, allowed: &[&str]) -> bool {
        match self {
            Self::Production => {
                url.scheme() == "https"
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.port().is_none()
                    && url
                        .host_str()
                        .is_some_and(|h| allowed.iter().any(|a| h.eq_ignore_ascii_case(a)))
            }
            #[cfg(test)]
            Self::Loopback => {
                url.scheme() == "http"
                    && url.host_str() == Some("127.0.0.1")
                    && url.username().is_empty()
                    && url.password().is_none()
            }
        }
    }

    fn allows_link(self, raw: &str) -> Result<String> {
        let trimmed = raw.trim();
        let url = if trimmed.starts_with('/') && !trimmed.starts_with("//") {
            let base = Url::parse(HIROBA_ORIGIN).map_err(|_| CoreError::InvalidDownloadUrl)?;
            base.join(trimmed)
                .map_err(|_| CoreError::InvalidDownloadUrl)?
        } else {
            Url::parse(trimmed).map_err(|_| CoreError::InvalidDownloadUrl)?
        };
        if !self.allows_host(&url, ALLOWED_LINK_HOSTS) {
            return Err(CoreError::InvalidDownloadUrl);
        }
        Ok(url.into())
    }

    fn allows_image(self, raw: &str) -> Result<String> {
        let url = Url::parse(raw.trim()).map_err(|_| CoreError::InvalidDownloadUrl)?;
        if !self.allows_host(&url, ALLOWED_IMAGE_HOSTS)
            || !url.path().to_ascii_lowercase().contains("/rotationbanner/")
        {
            return Err(CoreError::InvalidDownloadUrl);
        }
        Ok(url.into())
    }
}

pub fn validate_banner_link_url(raw: &str) -> Result<String> {
    Policy::Production.allows_link(raw)
}

pub fn validate_banner_image_url(raw: &str) -> Result<String> {
    Policy::Production.allows_image(raw)
}

fn unescape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..semi];
        match entity {
            "amp" => out.push('&'),
            "quot" => out.push('"'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "#39" | "#x27" | "#X27" => out.push('\''),
            _ => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search = 0;
    while let Some(pos) = lower[search..].find(name) {
        let start = search + pos;
        let prev = lower[..start].chars().next_back();
        let after_name = start + name.len();
        if prev.is_some_and(|c| !c.is_ascii_whitespace() && c != '<') {
            search = after_name;
            continue;
        }
        let rest = tag[after_name..].trim_start();
        let Some(after_eq) = rest.strip_prefix('=') else {
            search = after_name;
            continue;
        };
        let after_eq = after_eq.trim_start();
        let quote = after_eq.chars().next()?;
        if quote == '"' || quote == '\'' {
            let value_start = &after_eq[quote.len_utf8()..];
            let end = value_start.find(quote)?;
            return Some(unescape_html(value_start[..end].trim()));
        }
        search = after_name;
    }
    None
}

fn banner_section(html: &str) -> &str {
    let lower = html.to_ascii_lowercase();
    let start = lower
        .find("id=\"topbanner\"")
        .or_else(|| lower.find("id='topbanner'"));
    let Some(idx) = start else {
        return html;
    };
    let slice = &html[idx..];
    let slice_lower = &lower[idx..];
    match slice_lower.find("</ul>") {
        Some(end) => &slice[..end],
        None => slice,
    }
}

pub fn parse_hiroba_banners(html: &str) -> Vec<BannerItem> {
    parse_hiroba_banners_with(html, Policy::Production)
}

fn parse_hiroba_banners_with(html: &str, policy: Policy) -> Vec<BannerItem> {
    let section = banner_section(html);
    let lower = section.to_ascii_lowercase();
    let mut items = Vec::new();
    let mut seen_images = HashSet::new();
    let mut cursor = 0;
    while items.len() < MAX_BANNERS {
        let Some(rel_a) = lower[cursor..].find("<a ") else {
            break;
        };
        let a_start = cursor + rel_a;
        let Some(rel_a_end) = section[a_start..].find('>') else {
            break;
        };
        let a_open = &section[a_start..a_start + rel_a_end + 1];
        let body_start = a_start + rel_a_end + 1;
        let Some(rel_close) = lower[body_start..].find("</a>") else {
            break;
        };
        let body = &section[body_start..body_start + rel_close];
        let body_lower = &lower[body_start..body_start + rel_close];
        cursor = body_start + rel_close + 4;

        let Some(img_pos) = body_lower.find("<img ") else {
            continue;
        };
        let Some(img_end) = body[img_pos..].find('>') else {
            continue;
        };
        let img_tag = &body[img_pos..img_pos + img_end + 1];
        let (Some(href), Some(src)) = (extract_attr(a_open, "href"), extract_attr(img_tag, "src"))
        else {
            continue;
        };
        let (Ok(link_url), Ok(image_url)) = (policy.allows_link(&href), policy.allows_image(&src))
        else {
            continue;
        };
        if !seen_images.insert(image_url.clone()) {
            continue;
        }
        let title = extract_attr(img_tag, "alt").unwrap_or_default();
        items.push(BannerItem {
            title,
            link_url,
            image_url,
        });
    }
    items
}

fn looks_like_supported_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

async fn read_capped(
    client: &Client,
    url: &str,
    max_bytes: usize,
    policy: Policy,
    allowed_hosts: &[&str],
) -> Result<Vec<u8>> {
    let parsed = Url::parse(url)
        .ok()
        .filter(|u| policy.allows_host(u, allowed_hosts))
        .ok_or(CoreError::InvalidDownloadUrl)?;
    let transport = |e: reqwest::Error| CoreError::Download(e.without_url());
    let mut response = client
        .get(parsed)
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
        .is_some_and(|len| len > max_bytes as u64)
    {
        return Err(CoreError::DownloadSize(max_bytes as u64));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(CoreError::DownloadSize(max_bytes as u64));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn build_client(policy: Policy, allowed_hosts: &'static [&'static str]) -> Result<Client> {
    let transport = |e: reqwest::Error| CoreError::Download(e.without_url());
    let builder = Client::builder()
        .user_agent(concat!("DQXPenguin/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(15))
        .referer(false)
        .redirect(redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() <= 5 && policy.allows_host(attempt.url(), allowed_hosts) {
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
    builder.build().map_err(transport)
}

pub async fn fetch_hiroba_banners() -> Result<Vec<LoadedBanner>> {
    fetch_hiroba_banners_with(HIROBA_TOP_URL, Policy::Production).await
}

async fn fetch_hiroba_banners_with(page_url: &str, policy: Policy) -> Result<Vec<LoadedBanner>> {
    let html_client = build_client(policy, ALLOWED_LINK_HOSTS)?;
    let html_bytes = read_capped(
        &html_client,
        page_url,
        MAX_HTML_BYTES,
        policy,
        ALLOWED_LINK_HOSTS,
    )
    .await?;
    let html = String::from_utf8_lossy(&html_bytes);
    let items = parse_hiroba_banners_with(&html, policy);
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let image_client = build_client(policy, ALLOWED_IMAGE_HOSTS)?;
    let mut loaded = Vec::with_capacity(items.len());
    for item in items {
        let Ok(bytes) = read_capped(
            &image_client,
            &item.image_url,
            MAX_IMAGE_BYTES,
            policy,
            ALLOWED_IMAGE_HOSTS,
        )
        .await
        else {
            continue;
        };
        if !looks_like_supported_image(&bytes) {
            continue;
        }
        loaded.push(LoadedBanner {
            title: item.title,
            link_url: item.link_url,
            image_bytes: bytes,
        });
    }
    Ok(loaded)
}

pub fn open_banner_url(url: &str) -> Result<()> {
    let validated = validate_banner_link_url(url)?;
    let program = find_in_path("xdg-open", &[]).unwrap_or_else(|| PathBuf::from("xdg-open"));
    let mut cmd = Command::new(&program);
    apply_scrubbed_env(&mut cmd);
    cmd.arg(&validated)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|source| CoreError::Spawn { program, source })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn parses_top_banner_slides_and_filters_unsafe_or_duplicate_entries() {
        let mut slides = String::new();
        for i in 0..14 {
            slides.push_str(&format!(
                r#"<li class="slide"><a href="https://hiroba.dqx.jp/sc/topics/detail/id{i}/"><img src="https://cache.hiroba.dqx.jp/dq_resource/rotationbanner/banner_{i}.jpg" alt="Event &amp; Sale #{i} &quot;2026&quot;" /></a></li>"#
            ));
        }
        let html = format!(
            r#"
            <div id="topBanner"><div class="slideShow"><ul class="slides">
                {slides}
                <li class="slide"><a href="/sc/topics/detail/rel/"><img src="https://cache.hiroba.dqx.jp/dq_resource/rotationbanner/banner_0.jpg" alt="dup" /></a></li>
                <li class="slide"><a href="https://evil.example/phish"><img src="https://cache.hiroba.dqx.jp/dq_resource/rotationbanner/evil.jpg" alt="evil" /></a></li>
                <li class="slide"><a href="https://hiroba.dqx.jp/sc/topics/detail/badimg/"><img src="https://cache.hiroba.dqx.jp/dq_resource/img/banner/fixationbanner/fix01.jpg" alt="not rotation" /></a></li>
            </ul></div></div>
            <a href="https://hiroba.dqx.jp/sc/topics/detail/outside/"><img src="https://cache.hiroba.dqx.jp/dq_resource/rotationbanner/outside.jpg" alt="outside" /></a>
            "#
        );
        let parsed = parse_hiroba_banners(&html);
        assert_eq!(parsed.len(), MAX_BANNERS);
        assert_eq!(parsed[0].title, "Event & Sale #0 \"2026\"");
        assert_eq!(
            parsed[0].link_url,
            "https://hiroba.dqx.jp/sc/topics/detail/id0/"
        );
        assert!(!parsed.iter().any(|b| b.image_url.contains("evil")));
        assert!(!parsed.iter().any(|b| b.image_url.contains("fix01")));
        assert!(!parsed.iter().any(|b| b.image_url.contains("outside")));
    }

    #[test]
    fn resolves_relative_links_and_rejects_unsafe_urls() {
        assert_eq!(
            validate_banner_link_url("/sc/topics/detail/abc/").unwrap(),
            "https://hiroba.dqx.jp/sc/topics/detail/abc/"
        );
        assert_eq!(
            validate_banner_link_url("https://store.jp.square-enix.com/estore/g/gSEDL-1341")
                .unwrap(),
            "https://store.jp.square-enix.com/estore/g/gSEDL-1341"
        );
        for bad in [
            "http://hiroba.dqx.jp/sc/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "//evil.example/x",
            "https://hiroba.dqx.jp:8443/sc/",
            "https://user@hiroba.dqx.jp/sc/",
            "https://hiroba.dqx.jp.evil.example/sc/",
        ] {
            assert!(validate_banner_link_url(bad).is_err(), "{bad}");
        }
        assert!(
            validate_banner_image_url(
                "https://cache.hiroba.dqx.jp/dq_resource/rotationbanner/a.jpg"
            )
            .is_ok()
        );
        for bad in [
            "http://cache.hiroba.dqx.jp/dq_resource/rotationbanner/a.jpg",
            "https://cache.hiroba.dqx.jp/dq_resource/other/a.jpg",
            "https://evil.example/rotationbanner/a.jpg",
        ] {
            assert!(validate_banner_image_url(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn loopback_fetch_skips_bad_images_and_keeps_valid_jpeg() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let html = format!(
            r#"<div id="topBanner"><ul class="slides">
                <li><a href="http://{addr}/sc/topics/1"><img src="http://{addr}/rotationbanner/ok.jpg" alt="イベント開催！" /></a></li>
                <li><a href="http://{addr}/sc/topics/2"><img src="http://{addr}/rotationbanner/bad.jpg" alt="bad" /></a></li>
                <li><a href="http://{addr}/sc/topics/3"><img src="http://{addr}/rotationbanner/big.jpg" alt="big" /></a></li>
            </ul></div>"#
        );
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10].to_vec();
        let jpeg_resp = jpeg.clone();
        std::thread::spawn(move || {
            for _ in 0..4 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req = [0u8; 2048];
                let n = stream.read(&mut req).unwrap();
                let line = String::from_utf8_lossy(&req[..n]);
                if line.starts_with("GET /sc/ ") {
                    let body = html.as_bytes();
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .unwrap();
                    stream.write_all(body).unwrap();
                } else if line.starts_with("GET /rotationbanner/ok.jpg ") {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        jpeg_resp.len()
                    )
                    .unwrap();
                    stream.write_all(&jpeg_resp).unwrap();
                } else if line.starts_with("GET /rotationbanner/bad.jpg ") {
                    let body = b"not an image";
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .unwrap();
                    stream.write_all(body).unwrap();
                } else {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        MAX_IMAGE_BYTES + 1
                    )
                    .unwrap();
                }
            }
        });
        let loaded = fetch_hiroba_banners_with(&format!("http://{addr}/sc/"), Policy::Loopback)
            .await
            .unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title, "イベント開催！");
        assert_eq!(loaded[0].image_bytes, jpeg);
    }
}
