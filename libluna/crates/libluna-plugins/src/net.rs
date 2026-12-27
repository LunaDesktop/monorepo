//! Small network helper used by the plugin host and catalog client.
//!
//! We use the system `curl` (or `wget`) so the toolkit does not pull a TLS
//! stack into every app. Requests are bounded by time and size.

use std::process::Command;

use crate::PluginError;

const DEFAULT_MAX_BYTES: usize = 8 * 1024 * 1024;

pub fn fetch_text(url: &str) -> Result<String, PluginError> {
    let bytes = fetch(url, 1024 * 1024)?;
    String::from_utf8(bytes).map_err(|err| PluginError(format!("invalid UTF-8 response: {err}")))
}

pub fn fetch(url: &str, max_bytes: usize) -> Result<Vec<u8>, PluginError> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(PluginError(format!(
            "unsupported URL scheme (only http/https): {url}"
        )));
    }
    let limit = max_bytes.min(DEFAULT_MAX_BYTES);
    let curl = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https,http",
            "--max-time",
            "20",
            "--max-filesize",
            &limit.to_string(),
            url,
        ])
        .output();
    let output = match curl {
        Ok(output) if output.status.success() => output.stdout,
        Ok(output) if output.status.code() == Some(127) => return fetch_with_wget(url, limit),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(PluginError(format!("download failed: {stderr}")));
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return fetch_with_wget(url, limit);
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

fn fetch_with_wget(url: &str, limit: usize) -> Result<Vec<u8>, PluginError> {
    let output = Command::new("wget")
        .args(["-qO-", "--timeout=20", "--tries=1", url])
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
