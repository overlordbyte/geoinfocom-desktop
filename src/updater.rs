//! Automatic updates from GitHub releases.
//!
//! Every few hours (and once shortly after start) the app asks GitHub for the latest
//! release of this repository. If its version is newer, it downloads
//! `geoinfocom-desktop.exe`, checks it against the `.sha256` file published next to it,
//! swaps it with the running program and restarts. Without internet nothing happens.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/overlordbyte/geoinfocom-desktop/releases/latest";
const ASSET: &str = "geoinfocom-desktop.exe";
const MAX_SIZE: u64 = 64 * 1024 * 1024;

pub struct Update {
    pub version: String,
    /// The downloaded and verified program, next to the running one.
    pub file: PathBuf,
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent(format!("geoinfocom-desktop/{}", crate::VERSION))
        .build()
        .new_agent()
}

fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// Returns `Ok(None)` when the running version is the newest.
pub fn check() -> Result<Option<Update>, String> {
    let agent = agent();
    let release: serde_json::Value =
        serde_json::from_str(&get_text(&agent, LATEST)?).map_err(|e| e.to_string())?;
    if release["draft"].as_bool() == Some(true) || release["prerelease"].as_bool() == Some(true) {
        return Ok(None);
    }
    let tag = release["tag_name"].as_str().ok_or("tag_name yo'q")?;
    let latest = semver::Version::parse(tag.trim_start_matches('v')).map_err(|e| e.to_string())?;
    let current = semver::Version::parse(crate::VERSION).map_err(|e| e.to_string())?;
    if latest <= current {
        return Ok(None);
    }

    let assets = release["assets"].as_array().ok_or("assets yo'q")?;
    let url_of = |name: &str| {
        assets
            .iter()
            .find(|a| a["name"].as_str() == Some(name))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(str::to_owned)
    };
    let exe_url = url_of(ASSET).ok_or("relizda exe yo'q")?;
    let expected = match url_of(&format!("{ASSET}.sha256")) {
        Some(u) => Some(
            get_text(&agent, &u)?
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase(),
        ),
        None => None,
    };

    let mut bytes = Vec::new();
    agent
        .get(&exe_url)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .as_reader()
        .take(MAX_SIZE)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() < 512 * 1024 || &bytes[..2] != b"MZ" {
        return Err("yuklangan fayl dastur emas".into());
    }
    if let Some(expected) = expected {
        let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if got != expected {
            return Err("sha256 mos kelmadi".into());
        }
    }

    let file = current_exe()?.with_extension("new");
    std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    Ok(Some(Update { version: latest.to_string(), file }))
}

fn current_exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| e.to_string())
}

/// Puts the new program in place of the running one. Windows lets a running .exe be
/// renamed, so the old one moves aside to `.old` and is deleted by the next start.
pub fn install(new_file: &Path) -> Result<PathBuf, String> {
    let exe = current_exe()?;
    let old = exe.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(new_file, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(e.to_string());
    }
    Ok(exe)
}

/// Deletes what an earlier update left behind.
pub fn cleanup() {
    if let Ok(exe) = current_exe() {
        for ext in ["old", "new"] {
            let _ = std::fs::remove_file(exe.with_extension(ext));
        }
    }
}
