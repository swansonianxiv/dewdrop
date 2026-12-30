//! Read-only fetcher for official rotating Dragon Quest X banners from hiroba.dqx.jp.
//! Never bundles copyrighted images; fetches live at runtime only when enabled.
use std::{
    collections::HashSet,
    path::Path,
    process::{Command, Stdio},
};

use reqwest::Url;

use crate::http::{Client, Size};
use crate::{
    CoreError, Result,
    host_env::{apply_scrubbed_env, resolve_program},
};

pub const HIROBA_TOP_URL: &str = "https://hiroba.dqx.jp/sc/";
const HIROBA_ORIGIN: &str = "https://hiroba.dqx.jp";
const MAX_HTML_BYTES: usize = 512 * 1024;
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_BANNERS: usize = 12;
const MAX_IMAGE_DIMENSION: u32 = 4096;
const MAX_IMAGE_PIXELS: u64 = 16_777_216;
const MAX_BANNER_TITLE_CHARS: usize = 160;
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

fn sanitize_title(raw: &str) -> String {
    let mut title = String::new();
    let mut count = 0;
    for c in raw.chars() {
        if c.is_control()
            || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        {
            continue;
        }
        if c.is_whitespace() {
            if title.is_empty() || title.ends_with(' ') {
                continue;
            }
            title.push(' ');
        } else {
            title.push(c);
        }
        count += 1;
        if count == MAX_BANNER_TITLE_CHARS {
            break;
        }
    }
    if title.ends_with(' ') {
        title.pop();
    }
    title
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
        let title = extract_attr(img_tag, "alt")
            .map(|raw| sanitize_title(&raw))
            .unwrap_or_default();
        items.push(BannerItem {
            title,
            link_url,
            image_url,
        });
    }
    items
}

fn jpeg_dimensions(mut bytes: &[u8]) -> Option<(u32, u32)> {
    loop {
        bytes = bytes.strip_prefix(&[0xff])?;
        while let Some(rest) = bytes.strip_prefix(&[0xff]) {
            bytes = rest;
        }
        let (&marker, rest) = bytes.split_first()?;
        bytes = rest;
        match marker {
            0x01 | 0xd0..=0xd8 => continue,
            0x00 | 0xd9 | 0xda => return None,
            _ => {}
        }
        // The length includes its own two bytes. Split before reading any payload.
        let len = usize::from(u16::from_be_bytes(bytes.get(..2)?.try_into().ok()?));
        if len < 2 {
            return None;
        }
        let (segment, rest) = bytes.split_at_checked(len)?;
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            let height = u16::from_be_bytes(segment.get(3..5)?.try_into().ok()?);
            let width = u16::from_be_bytes(segment.get(5..7)?.try_into().ok()?);
            return Some((width.into(), height.into()));
        }
        bytes = rest;
    }
}

fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR") {
        let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
        let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
        return Some((width, height));
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return jpeg_dimensions(&bytes[2..]);
    }
    if bytes.len() < 25 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8 " if bytes.len() >= 30 && bytes[23..26] == [0x9d, 0x01, 0x2a] => {
            let width = u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3fff;
            let height = u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3fff;
            Some((width.into(), height.into()))
        }
        b"VP8L" if bytes[20] == 0x2f => {
            let bits = u32::from_le_bytes(bytes[21..25].try_into().ok()?);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8X" if bytes.len() >= 30 => {
            let width = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]) + 1;
            let height = u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]) + 1;
            Some((width, height))
        }
        _ => None,
    }
}

fn looks_like_supported_image(bytes: &[u8]) -> bool {
    image_dimensions(bytes).is_some_and(|(width, height)| {
        (1..=MAX_IMAGE_DIMENSION).contains(&width)
            && (1..=MAX_IMAGE_DIMENSION).contains(&height)
            && u64::from(width) * u64::from(height) <= MAX_IMAGE_PIXELS
    })
}

fn build_client(policy: Policy, allowed_hosts: &'static [&'static str]) -> Result<Client> {
    Client::new(
        10,
        15,
        5,
        move |url| policy.allows_host(url, allowed_hosts),
        CoreError::Download,
    )
}

async fn read_capped(client: &Client, url: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let limit = max_bytes as u64;
    client
        .download_to_vec(
            client.get(url)?,
            Size::AtMost(limit, CoreError::DownloadSize(limit)),
        )
        .await
}

pub async fn fetch_hiroba_banners() -> Result<Vec<LoadedBanner>> {
    fetch_hiroba_banners_with(HIROBA_TOP_URL, Policy::Production).await
}

async fn fetch_hiroba_banners_with(page_url: &str, policy: Policy) -> Result<Vec<LoadedBanner>> {
    let html_client = build_client(policy, ALLOWED_LINK_HOSTS)?;
    let html_bytes = read_capped(&html_client, page_url, MAX_HTML_BYTES).await?;
    let html = String::from_utf8_lossy(&html_bytes);
    let items = parse_hiroba_banners_with(&html, policy);
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let image_client = build_client(policy, ALLOWED_IMAGE_HOSTS)?;
    // Parsing caps the number of slides at MAX_BANNERS.
    let mut tasks = tokio::task::JoinSet::new();
    let mut loaded = vec![None; items.len()];
    for (index, item) in items.into_iter().enumerate() {
        let client = image_client.clone();
        tasks.spawn(async move {
            let bytes = read_capped(&client, &item.image_url, MAX_IMAGE_BYTES)
                .await
                .ok()?;
            looks_like_supported_image(&bytes).then_some((
                index,
                LoadedBanner {
                    title: item.title,
                    link_url: item.link_url,
                    image_bytes: bytes,
                },
            ))
        });
    }
    while let Some(result) = tasks.join_next().await {
        if let Ok(Some((index, banner))) = result {
            loaded[index] = Some(banner);
        }
    }
    Ok(loaded.into_iter().flatten().collect())
}

pub fn open_banner_url(url: &str) -> Result<()> {
    let validated = validate_banner_link_url(url)?;
    let program = resolve_program(Path::new("xdg-open"))?;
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
    fn titles_strip_controls_and_directional_overrides_and_limit_unicode_length() {
        let raw = " \u{061c}A\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\0B  \u{3000}  C\u{2066}\u{2067}\u{2068}\u{2069}\n ";
        assert_eq!(sanitize_title(raw), "AB C");
        let long = "祭".repeat(MAX_BANNER_TITLE_CHARS + 10);
        let html = format!(
            r#"<a href="/sc/"><img src="https://hiroba.dqx.jp/rotationbanner/event.png" alt="{raw}{long}"></a>"#
        );
        assert_eq!(
            parse_hiroba_banners(&html)[0].title,
            format!("AB C {}", "祭".repeat(MAX_BANNER_TITLE_CHARS - 5))
        );
    }

    fn jpeg_header(width: u16, height: u16) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8];
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes.extend([1, 1, 0x11, 0, 0xff, 0xd9]);
        bytes
    }

    fn image_headers(width: u16, height: u16) -> Vec<Vec<u8>> {
        let mut png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        png.extend(u32::from(width).to_be_bytes());
        png.extend(u32::from(height).to_be_bytes());
        let mut vp8 = b"RIFF\x16\0\0\0WEBPVP8 \x0a\0\0\0\0\0\0\x9d\x01\x2a".to_vec();
        vp8.extend((width | 0xc000).to_le_bytes());
        vp8.extend((height | 0xc000).to_le_bytes());
        let mut headers = vec![png, jpeg_header(width, height), vp8];
        // Lossless and extended WebP store dimensions minus one.
        if width > 0 && height > 0 {
            let mut vp8l = b"RIFF\x12\0\0\0WEBPVP8L\x05\0\0\0\x2f".to_vec();
            let bits = u32::from(width - 1) | (u32::from(height - 1) << 14);
            vp8l.extend(bits.to_le_bytes());
            let mut vp8x = b"RIFF\x16\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
            for dimension in [width, height] {
                vp8x.extend((dimension - 1).to_le_bytes());
                vp8x.push(0);
            }
            headers.extend([vp8l, vp8x]);
        }
        headers
    }

    #[test]
    fn image_dimensions_are_bounded_for_png_jpeg_and_all_webp_headers() {
        for (width, height, allowed) in [
            (32, 16, true),
            (4096, 4096, true),
            (0, 1, false),
            (1, 0, false),
            (4097, 10, false),
            (10, 4097, false),
            (5000, 5000, false),
        ] {
            for bytes in image_headers(width, height) {
                assert_eq!(
                    image_dimensions(&bytes),
                    Some((width.into(), height.into()))
                );
                assert_eq!(looks_like_supported_image(&bytes), allowed);
            }
        }
    }

    #[test]
    fn incomplete_or_malformed_headers_are_rejected() {
        for (mut bytes, bad_offset) in image_headers(32, 16).into_iter().zip([12, 5, 23, 20, 12]) {
            let required = if bytes.starts_with(&[0xff, 0xd8]) {
                15
            } else {
                bytes.len()
            };
            for cut in 0..required {
                assert_eq!(image_dimensions(&bytes[..cut]), None);
            }
            bytes[bad_offset] = 0;
            assert_eq!(image_dimensions(&bytes), None);
        }
    }

    #[test]
    fn jpeg_scan_skips_padding_and_segments_but_stops_before_image_data() {
        let mut jpeg = vec![
            0xff, 0xd8, 0xff, 0xff, 1, 0xff, 0xd0, 0xff, 0xe0, 0, 4, 0xff, 0xc0,
        ];
        jpeg.extend([0xff, 0xc2]);
        jpeg.extend(&jpeg_header(32, 16)[4..]);
        assert_eq!(image_dimensions(&jpeg), Some((32, 16)));
        for marker in [0xda, 0xd9] {
            jpeg[3] = marker;
            assert_eq!(image_dimensions(&jpeg), None);
        }
        for len in [1, 6, 255] {
            let mut jpeg = jpeg_header(32, 16);
            jpeg[5] = len;
            assert_eq!(image_dimensions(&jpeg), None);
        }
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
                <li><a href="http://{addr}/sc/topics/4"><img src="http://{addr}/rotationbanner/last.jpg" alt="last" /></a></li>
                <li><a href="http://{addr}/sc/topics/3"><img src="http://{addr}/rotationbanner/big.jpg" alt="big" /></a></li>
            </ul></div>"#
        );
        let jpeg = jpeg_header(32, 16);
        let jpeg_resp = jpeg.clone();
        let server = std::thread::spawn(move || {
            // Hold the first slide until the later slide has been requested and served.
            let (sent, received) = std::sync::mpsc::channel();
            let mut received = Some(received);
            std::thread::scope(|scope| {
                for _ in 0..5 {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut req = [0u8; 2048];
                    let n = stream.read(&mut req).unwrap();
                    let line = String::from_utf8_lossy(&req[..n]);
                    let path = line.split_whitespace().nth(1).unwrap();
                    let body: &[u8] = match path {
                        "/sc/" => html.as_bytes(),
                        "/rotationbanner/ok.jpg" | "/rotationbanner/last.jpg" => &jpeg_resp,
                        "/rotationbanner/bad.jpg" => b"not an image",
                        _ => &[],
                    };
                    let wait = (path == "/rotationbanner/ok.jpg").then(|| received.take().unwrap());
                    let notify = (path == "/rotationbanner/last.jpg").then(|| sent.clone());
                    scope.spawn(move || {
                        if let Some(wait) = wait {
                            wait.recv_timeout(std::time::Duration::from_secs(5))
                                .unwrap();
                        }
                        let len = if body.is_empty() {
                            MAX_IMAGE_BYTES + 1
                        } else {
                            body.len()
                        };
                        write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
                        )
                        .unwrap();
                        stream.write_all(body).unwrap();
                        if let Some(notify) = notify {
                            notify.send(()).unwrap();
                        }
                    });
                }
            });
        });
        let loaded = fetch_hiroba_banners_with(&format!("http://{addr}/sc/"), Policy::Loopback)
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[1].title, "last");
        assert_eq!(loaded[0].title, "イベント開催！");
        assert_eq!(loaded[0].image_bytes, jpeg);
    }
}
