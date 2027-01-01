//! Small network helper used by the plugin host and catalog client.
//!
//! We use the system `curl` (or `wget`) so the toolkit does not pull a TLS
//! stack into every app. Requests are bounded by time and size, and plugin
//! requests go through a stricter policy: HTTPS only, optional per-manifest
//! host allowlist and no loopback/private addresses (SSRF protection).

use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::process::Command;

use crate::PluginError;

const DEFAULT_MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_REDIRECTS: &str = "3";

/// Text request for Lua `luna.http_get` (HTTPS only, public hosts, optional
/// `network_hosts` allowlist).
pub fn fetch_plugin_text(url: &str, hosts: &[String]) -> Result<String, PluginError> {
    let parsed = ParsedUrl::parse(url)?;
    if parsed.scheme != "https" {
        return Err(PluginError(format!(
            "plugin network requests must use https: {url}"
        )));
    }
    if parsed.port != 443 {
        return Err(PluginError(format!(
            "plugin network requests must use the default https port: {url}"
        )));
    }
    if !hosts.is_empty() && !host_allowed(&parsed.host, hosts) {
        return Err(PluginError(format!(
            "host `{}` is not allowed by network_hosts",
            parsed.host
        )));
    }
    ensure_public_host(&parsed.host, parsed.port)?;
    let limit = (1024 * 1024).min(DEFAULT_MAX_BYTES);
    let bytes = run_fetch(&parsed, limit, "=https", "=https", false)?;
    String::from_utf8(bytes).map_err(|err| PluginError(format!("invalid UTF-8 response: {err}")))
}

/// Fetch data for the catalog and plugin downloads.
pub fn fetch(url: &str, max_bytes: usize) -> Result<Vec<u8>, PluginError> {
    let parsed = ParsedUrl::parse(url)?;
    let dev = is_local_dev_host(&parsed.host);
    match parsed.scheme.as_str() {
        "https" => {}
        "http" if dev => {}
        _ => {
            return Err(PluginError(format!(
                "unsupported URL scheme (only https, or http for local development): {url}"
            )));
        }
    }
    if !dev {
        ensure_public_host(&parsed.host, parsed.port)?;
    }
    let limit = max_bytes.min(DEFAULT_MAX_BYTES);
    let (proto, proto_redir) = if parsed.scheme == "http" {
        ("=https,http", "=https,http")
    } else {
        ("=https", "=https")
    };
    run_fetch(&parsed, limit, proto, proto_redir, true)
}

fn run_fetch(
    parsed: &ParsedUrl,
    limit: usize,
    proto: &str,
    proto_redir: &str,
    allow_plain_http: bool,
) -> Result<Vec<u8>, PluginError> {
    let url = &parsed.url;
    let curl = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            proto,
            "--proto-redir",
            proto_redir,
            "--max-redirs",
            MAX_REDIRECTS,
            "--max-time",
            "20",
            "--max-filesize",
            &limit.to_string(),
            url,
        ])
        .output();
    let output = match curl {
        Ok(output) if output.status.success() => output.stdout,
        Ok(output) if output.status.code() == Some(127) => {
            return fetch_with_wget(url, limit, allow_plain_http)
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(PluginError(format!("download failed: {stderr}")));
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return fetch_with_wget(url, limit, allow_plain_http)
        }
        Err(err) => return Err(PluginError(format!("curl: {err}"))),
    };
    if output.len() > limit {
        return Err(PluginError(format!(
            "downloaded data is too large ({} bytes > {limit})",
            output.len()
        )));
    }
    Ok(output)
}

fn fetch_with_wget(
    url: &str,
    limit: usize,
    allow_plain_http: bool,
) -> Result<Vec<u8>, PluginError> {
    let mut args: Vec<String> = vec![
        "-qO-".to_owned(),
        "--timeout=20".to_owned(),
        "--tries=1".to_owned(),
        "--max-redirect=3".to_owned(),
    ];
    if !allow_plain_http {
        args.push("--https-only".to_owned());
    }
    args.push("--".to_owned());
    args.push(url.to_owned());
    let output = Command::new("wget")
        .args(&args)
        .output()
        .map_err(|err| PluginError(format!("neither curl nor wget is available: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(PluginError(format!("download failed: {stderr}")));
    }
    if output.stdout.len() > limit {
        return Err(PluginError(format!(
            "downloaded data is too large ({} bytes > {limit})",
            output.stdout.len()
        )));
    }
    Ok(output.stdout)
}

struct ParsedUrl {
    url: String,
    scheme: String,
    /// Lowercase host without IPv6 brackets.
    host: String,
    port: u16,
}

impl ParsedUrl {
    fn parse(url: &str) -> Result<Self, PluginError> {
        let trimmed = url.trim();
        if trimmed.len() > 2048 || trimmed.chars().any(|ch| ch.is_control()) {
            return Err(PluginError("invalid URL".to_owned()));
        }
        let (scheme, rest) = trimmed
            .split_once("://")
            .ok_or_else(|| PluginError("invalid URL (missing scheme)".to_owned()))?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "https" && scheme != "http" {
            return Err(PluginError(format!(
                "unsupported URL scheme `{scheme}` (only https)"
            )));
        }
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        if authority.is_empty() {
            return Err(PluginError("invalid URL (missing host)".to_owned()));
        }
        if authority.contains('@') {
            return Err(PluginError(
                "invalid URL (credentials in URL are not allowed)".to_owned(),
            ));
        }
        let default_port = if scheme == "https" { 443 } else { 80 };
        let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
            let (host, after) = rest
                .split_once(']')
                .ok_or_else(|| PluginError("invalid IPv6 URL".to_owned()))?;
            let port = match after.strip_prefix(':') {
                Some(text) => text
                    .parse::<u16>()
                    .map_err(|_| PluginError("invalid URL port".to_owned()))?,
                None if after.is_empty() => default_port,
                None => return Err(PluginError("invalid URL authority".to_owned())),
            };
            (host.to_ascii_lowercase(), port)
        } else {
            match authority.rsplit_once(':') {
                Some((host, port)) => {
                    let port = port
                        .parse::<u16>()
                        .map_err(|_| PluginError("invalid URL port".to_owned()))?;
                    (host.to_ascii_lowercase(), port)
                }
                None => (authority.to_ascii_lowercase(), default_port),
            }
        };
        if host.is_empty()
            || host.len() > 253
            || host.starts_with('.')
            || host.ends_with('.')
            || !host
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | ':'))
        {
            return Err(PluginError(format!("invalid URL host `{host}`")));
        }
        Ok(Self {
            url: trimmed.to_owned(),
            scheme,
            host,
            port,
        })
    }
}

fn is_local_dev_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn host_allowed(host: &str, patterns: &[String]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    patterns.iter().any(|pattern| {
        let pattern = pattern.to_ascii_lowercase();
        match pattern.strip_prefix("*.") {
            Some(suffix) => {
                host.len() > suffix.len() + 1
                    && host.ends_with(suffix)
                    && host.as_bytes()[host.len() - suffix.len() - 1] == b'.'
            }
            None => host == pattern || host.ends_with(&format!(".{pattern}")),
        }
    })
}

/// Resolves `host` and rejects loopback, private, link-local, CGNAT and
/// documentation addresses so a plugin cannot probe the local machine/LAN.
fn ensure_public_host(host: &str, port: u16) -> Result<(), PluginError> {
    let literal = host.trim_matches(['[', ']']);
    if let Ok(ip) = literal.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(PluginError(format!(
                "refusing to contact non-public address `{ip}`"
            )));
        }
        return Ok(());
    }
    let addrs = (literal, port)
        .to_socket_addrs()
        .map_err(|err| PluginError(format!("cannot resolve host `{host}`: {err}")))?;
    let mut resolved = 0usize;
    for addr in addrs {
        resolved += 1;
        if !is_public_ip(addr.ip()) {
            return Err(PluginError(format!(
                "refusing to contact non-public address `{}` (host `{host}`)",
                addr.ip()
            )));
        }
    }
    if resolved == 0 {
        return Err(PluginError(format!("cannot resolve host `{host}`")));
    }
    Ok(())
}

/// Whether `ip` is a routable public address.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            let seg = v6.segments();
            // IPv4-mapped (::ffff:a.b.c.d) and IPv4-compatible addresses.
            if seg[0] == 0 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0 && seg[4] == 0 {
                if seg[5] == 0xffff || seg[5] == 0 {
                    let mapped = Ipv4Addr::new(
                        (seg[6] >> 8) as u8,
                        seg[6] as u8,
                        (seg[7] >> 8) as u8,
                        seg[7] as u8,
                    );
                    return is_public_v4(mapped);
                }
            }
            // NAT64 (64:ff9b::/96) — check embedded IPv4 too.
            if seg[0] == 0x0064
                && seg[1] == 0xff9b
                && seg[2] == 0
                && seg[3] == 0
                && seg[4] == 0
                && seg[5] == 0
            {
                let mapped = Ipv4Addr::new(
                    (seg[6] >> 8) as u8,
                    seg[6] as u8,
                    (seg[7] >> 8) as u8,
                    seg[7] as u8,
                );
                return is_public_v4(mapped);
            }
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                || (seg[0] & 0xfe00) == 0xfc00 // fc00::/7 unique local
                || (seg[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
                || (seg[0] == 0x2001 && seg[1] == 0x0db8) // documentation
                || seg[0] == 0)
        }
    }
}

fn is_public_v4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    !(v4.is_unspecified()
        || v4.is_loopback()
        || v4.is_link_local()
        || v4.is_multicast()
        || v4.is_broadcast()
        || o[0] == 0
        || o[0] == 10
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64.0.0/10 CGNAT
        || (o[0] == 169 && o[1] == 254)
        || (o[0] == 172 && (o[1] & 0xf0) == 16)
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 198 && (o[1] & 0xfe) == 18)
        || (o[0] == 192 && o[1] == 0 && o[2] == 2) // TEST-NET-1
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113)
        || o[0] >= 224)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_https_urls_and_rejects_credentials() {
        let parsed = ParsedUrl::parse("https://api.open-meteo.com/v1/forecast?x=1").unwrap();
        assert_eq!(parsed.scheme, "https");
        assert_eq!(parsed.host, "api.open-meteo.com");
        assert_eq!(parsed.port, 443);
        assert!(ParsedUrl::parse("https://user:pw@example.com/").is_err());
        assert!(ParsedUrl::parse("file:///etc/passwd").is_err());
        assert!(ParsedUrl::parse("https://example.com:8443/").unwrap().port == 8443);
        assert!(ParsedUrl::parse("https://[::1]:443/").is_ok());
    }

    #[test]
    fn blocks_private_and_loopback_addresses() {
        assert!(is_public_ip("93.184.216.34".parse().unwrap()));
        assert!(!is_public_ip("127.0.0.1".parse().unwrap()));
        assert!(!is_public_ip("10.0.0.5".parse().unwrap()));
        assert!(!is_public_ip("192.168.1.1".parse().unwrap()));
        assert!(!is_public_ip("172.16.0.1".parse().unwrap()));
        assert!(!is_public_ip("169.254.169.254".parse().unwrap()));
        assert!(!is_public_ip("100.64.0.1".parse().unwrap()));
        assert!(!is_public_ip("::1".parse().unwrap()));
        assert!(!is_public_ip("fd00::1".parse().unwrap()));
        assert!(!is_public_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(is_public_ip("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn plugin_fetch_enforces_https_and_host_allowlist() {
        let hosts = vec!["api.open-meteo.com".to_owned()];
        let err = fetch_plugin_text("http://api.open-meteo.com/", &hosts).unwrap_err();
        assert!(err.0.contains("https"), "{}", err.0);
        let err = fetch_plugin_text("https://example.com/", &hosts).unwrap_err();
        assert!(err.0.contains("network_hosts"), "{}", err.0);
        let err = fetch_plugin_text("https://api.open-meteo.com:8443/", &hosts).unwrap_err();
        assert!(err.0.contains("port"), "{}", err.0);
        let err = fetch_plugin_text("https://127.0.0.1/", &[]).unwrap_err();
        assert!(err.0.contains("non-public"), "{}", err.0);
        let err = fetch_plugin_text("https://[::1]/", &[]).unwrap_err();
        assert!(err.0.contains("non-public"), "{}", err.0);
    }

    #[test]
    fn host_patterns_match_subdomains_only_when_allowed() {
        let hosts = vec!["*.open-meteo.com".to_owned()];
        assert!(host_allowed("api.open-meteo.com", &hosts));
        assert!(!host_allowed("open-meteo.com", &hosts));
        assert!(!host_allowed("evilopen-meteo.com", &hosts));
        let hosts = vec!["api.open-meteo.com".to_owned()];
        assert!(host_allowed("api.open-meteo.com", &hosts));
        assert!(host_allowed("v1.api.open-meteo.com", &hosts));
        assert!(!host_allowed("api.open-meteo.com.evil.example", &hosts));
    }

    #[test]
    fn general_fetch_only_allows_plain_http_for_loopback_dev() {
        let err = fetch("http://example.com/x", 1024).unwrap_err();
        assert!(err.0.contains("scheme"), "{}", err.0);
        let err = fetch("https://10.0.0.1/x", 1024).unwrap_err();
        assert!(err.0.contains("non-public"), "{}", err.0);
    }
}
