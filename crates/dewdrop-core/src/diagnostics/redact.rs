//! Defense in depth for individual, allowlisted text fields. Never feed logs,
//! process environments, command lines or settings files to this filter.
use std::{env, net::Ipv6Addr, path::Path};

#[derive(Default)]
pub struct RedactionContext {
    terms: Vec<String>,
}

impl RedactionContext {
    pub fn for_host(prefix: &Path, game: Option<&Path>) -> Self {
        let mut context = Self::default();
        for key in ["HOME", "USER", "LOGNAME"] {
            if let Some(value) = env::var_os(key) {
                context.add_term(&value.to_string_lossy());
            }
        }
        context.add_term(&prefix.to_string_lossy());
        if let Some(path) = game {
            context.add_term(&path.to_string_lossy());
        }
        context
    }

    pub fn add_term(&mut self, term: &str) {
        if !term.trim().is_empty() {
            self.terms.push(term.to_ascii_lowercase());
        }
    }

    fn matches(&self, lower: &str) -> bool {
        self.terms.iter().any(|term| {
            if term.chars().count() == 1 {
                lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|s| s == term)
                    || lower == term
            } else {
                lower.contains(term)
            }
        })
    }
}

fn sensitive_key(key: &str) -> bool {
    matches!(
        key,
        "password"
            | "passwd"
            | "pwd"
            | "secret"
            | "token"
            | "api_key"
            | "apikey"
            | "auth"
            | "authorization"
            | "cookie"
            | "session"
            | "otp"
            | "totp"
            | "sqex"
            | "square_enix"
            | "deepl_key"
            | "openai_key"
            | "x-api-key"
            | "sqex_id"
            | "square_enix_id"
            | "username"
    ) || key
        .strip_prefix("player")
        .and_then(|s| s.split_once('_'))
        .is_some_and(|(n, field)| {
            !n.is_empty()
                && n.bytes().all(|b| b.is_ascii_digit())
                && matches!(field, "username" | "password")
        })
}

fn has_credentials(lower: &str) -> bool {
    for (pos, _) in lower.match_indices(['=', ':']) {
        let before = lower[..pos]
            .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '\\'));
        let key = before
            .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .next()
            .unwrap_or_default();
        let key = key.trim_start_matches('-');
        if sensitive_key(key) || key.rsplit(['_', '-']).next().is_some_and(sensitive_key) {
            return true;
        }
    }
    lower
        .match_indices("bearer")
        .any(|(i, _)| lower[i + 6..].starts_with(char::is_whitespace))
        || [
            "sk-",
            "aiza",
            "ghp_",
            "gho_",
            "github_pat_",
            "xoxb-",
            "xoxp-",
            ":fx",
        ]
        .iter()
        .any(|prefix| lower.contains(prefix))
        || (lower.contains("eyj") && lower.contains(".eyj"))
}

fn has_ip(text: &str) -> bool {
    // Separate punctuation, ports and scope IDs from the address. Also catch
    // IPv4 with leading zeroes, which std::net intentionally rejects.
    let ipv4 = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .any(|part| {
            let mut octets = 0;
            for value in part.split('.') {
                if value.len() <= 3 && value.parse::<u8>().is_ok() {
                    octets += 1;
                    if octets == 4 {
                        return true;
                    }
                } else {
                    octets = 0;
                }
            }
            false
        });
    ipv4 || text
        .split(|c: char| !c.is_ascii_hexdigit() && c != ':')
        .any(|s| {
            s.contains(':')
                && (s.parse::<Ipv6Addr>().is_ok()
                    || s.split_once(':')
                        .is_some_and(|(_, value)| value.parse::<Ipv6Addr>().is_ok()))
        })
}

/// Drop the entire field on a match. This avoids retaining pieces of quoted
/// passwords, paths with spaces, cookie lists, or multi-line credentials.
pub fn sanitize_text(input: &str, ctx: &RedactionContext) -> String {
    let lower = input.to_ascii_lowercase();
    let normalized = lower.replace('\\', "/");
    let bytes = normalized.as_bytes();
    if bytes
        .windows(9)
        .any(|s| s[0].is_ascii_alphabetic() && &s[1..] == b":/users/")
    {
        return "<REDACTED_WIN_PATH>".into();
    }
    if [
        "user_settings.ini",
        "dqxclarity/cache",
        "machine-id",
        "mullvad",
        "wireguard",
        "openvpn",
        "tailscale",
        "protonvpn",
        "wg0",
        "tun0",
        "://",
    ]
    .iter()
    .any(|term| normalized.contains(term))
        || has_credentials(&lower)
    {
        return "<REDACTED>".into();
    }
    if normalized.contains('@') {
        return "<REDACTED_EMAIL>".into();
    }
    if ["/home/", "/users/", "/run/media/", "/media/"]
        .iter()
        .any(|path| normalized.contains(path))
        || normalized
            .split(|c: char| c.is_whitespace() || matches!(c, '=' | '"' | '\'' | '(' | '['))
            .any(|part| part.starts_with('/') && part.len() > 1)
        || normalized.contains(":/")
    {
        return "<REDACTED_PATH>".into();
    }
    if has_ip(&lower) {
        return "<REDACTED_IP>".into();
    }
    if ctx.matches(&lower) || input.chars().any(char::is_control) {
        return "<REDACTED>".into();
    }
    input.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_terms_and_specific_placeholders() {
        let mut ctx = RedactionContext::default();
        for term in ["", " ", "z", "alice", "carol", "/srv/custom prefix"] {
            ctx.add_term(term);
        }
        assert_eq!(sanitize_text("Azalea Linux", &ctx), "Azalea Linux");
        for value in [
            "login z here",
            "Alice",
            "CAROL",
            "prefix=/srv/custom prefix",
        ] {
            assert!(sanitize_text(value, &ctx).starts_with("<REDACTED"));
        }
        for (value, expected) in [
            ("user /var/home/name", "<REDACTED_PATH>"),
            (r"D:\Users\Name\Folder", "<REDACTED_WIN_PATH>"),
            ("connected to [2001:db8::1]:8080", "<REDACTED_IP>"),
            ("host=10.23.0.1:80", "<REDACTED_IP>"),
            ("admin@example.test", "<REDACTED_EMAIL>"),
            ("AUTHORIZATION: Bearer secret", "<REDACTED>"),
        ] {
            assert_eq!(sanitize_text(value, &ctx), expected);
        }
    }
}
