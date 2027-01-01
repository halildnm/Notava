use anyhow::{anyhow, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_API_URL: &str = "https://api.github.com/repos/halildnm/Notava/releases?per_page=50";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxPackageKind {
    Rpm,
    ArchPkg,
    Deb,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub tag: String,
    pub version: String,
    pub release_url: String,
    pub notes: String,
    pub package_kind: LinuxPackageKind,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_size: Option<u64>,
}

fn command_exists(bin: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| dir.join(bin).is_file())
}

fn parse_os_release_tokens(os_release: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for line in os_release.lines() {
        let trimmed = line.trim();
        let val = if let Some(v) = trimmed.strip_prefix("ID=") {
            v
        } else if let Some(v) = trimmed.strip_prefix("ID_LIKE=") {
            v
        } else {
            continue;
        };
        let unquoted = val
            .trim_matches('"')
            .trim_matches('\'')
            .to_ascii_lowercase();
        for tok in unquoted.split_whitespace() {
            tokens.push(tok.to_string());
        }
    }
    tokens
}

/// Detects the native Linux package format for in-place upgrades.
pub fn detect_package_kind() -> LinuxPackageKind {
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let tokens = parse_os_release_tokens(&os_release);
    let has = |names: &[&str]| tokens.iter().any(|t| names.contains(&t.as_str()));

    if has(&["arch", "manjaro", "endeavouros", "cachyos", "garuda"]) && command_exists("pacman") {
        return LinuxPackageKind::ArchPkg;
    }
    if has(&[
        "fedora",
        "rhel",
        "centos",
        "suse",
        "opensuse",
        "nobara",
        "rocky",
        "almalinux",
    ]) && (command_exists("dnf") || command_exists("zypper") || command_exists("rpm"))
    {
        return LinuxPackageKind::Rpm;
    }
    if has(&[
        "debian",
        "ubuntu",
        "linuxmint",
        "pop",
        "elementary",
        "zorin",
    ]) && (command_exists("apt-get") || command_exists("dpkg"))
    {
        return LinuxPackageKind::Deb;
    }

    if command_exists("pacman") {
        LinuxPackageKind::ArchPkg
    } else if command_exists("dnf") || command_exists("zypper") {
        LinuxPackageKind::Rpm
    } else if command_exists("apt-get") || command_exists("dpkg") {
        LinuxPackageKind::Deb
    } else {
        LinuxPackageKind::Unknown
    }
}

fn current_arch_tokens() -> (&'static str, &'static str) {
    match std::env::consts::ARCH {
        "aarch64" => ("aarch64", "arm64"),
        _ => ("x86_64", "amd64"),
    }
}

/// Compares Linux version tags (`linux-v1.0.0-alpha.1.2`, `1.0.0~alpha.1.2`, `1.0.0`).
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    compare_versions(latest, current) == Ordering::Greater
}

fn strip_tag_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix("linux-v")
        .or_else(|| trimmed.strip_prefix('v'))
        .unwrap_or(trimmed)
}

fn split_core_and_pre(raw: &str) -> (&str, Option<&str>) {
    let clean = strip_tag_prefix(raw);
    if let Some((core, pre)) = clean.split_once('-') {
        (core, Some(pre))
    } else if let Some((core, pre)) = clean.split_once('~') {
        (core, Some(pre))
    } else {
        (clean, None)
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let ap: Vec<&str> = a.split('.').collect();
    let bp: Vec<&str> = b.split('.').collect();
    let max_len = ap.len().max(bp.len());
    for i in 0..max_len {
        match (ap.get(i), bp.get(i)) {
            (Some(x), Some(y)) if x == y => continue,
            (Some(x), Some(y)) => match (x.parse::<u64>(), y.parse::<u64>()) {
                (Ok(nx), Ok(ny)) => return nx.cmp(&ny),
                (Ok(_), Err(_)) => return Ordering::Less,
                (Err(_), Ok(_)) => return Ordering::Greater,
                (Err(_), Err(_)) => return x.cmp(y),
            },
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => break,
        }
    }
    Ordering::Equal
}

fn compare_versions(latest: &str, current: &str) -> Ordering {
    let (lc, lp) = split_core_and_pre(latest);
    let (cc, cp) = split_core_and_pre(current);
    let lparts: Vec<u64> = lc
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect();
    let cparts: Vec<u64> = cc
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect();
    let max_len = lparts.len().max(cparts.len());
    for i in 0..max_len {
        let a = lparts.get(i).copied().unwrap_or(0);
        let b = cparts.get(i).copied().unwrap_or(0);
        match a.cmp(&b) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    match (lp, cp) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => compare_prerelease(a, b),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedAsset {
    pub name: String,
    pub url: String,
    pub sha256: Option<String>,
    pub size: Option<u64>,
}

/// Selects the matching uploaded package asset for `(kind, rpm_arch, deb_arch)`.
pub fn select_best_asset(
    release: &Value,
    kind: LinuxPackageKind,
    rpm_arch: &str,
    deb_arch: &str,
) -> Option<SelectedAsset> {
    let assets = release.get("assets")?.as_array()?;
    for asset in assets {
        if let Some(state) = asset.get("state").and_then(Value::as_str) {
            if state != "uploaded" {
                continue;
            }
        }
        let Some(name) = asset.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let matches = match kind {
            LinuxPackageKind::Rpm => {
                lower.ends_with(".rpm")
                    && !lower.contains("debuginfo")
                    && !lower.contains("debugsource")
                    && lower.contains(&rpm_arch.to_ascii_lowercase())
            }
            LinuxPackageKind::ArchPkg => {
                (lower.ends_with(".pkg.tar.zst") || lower.ends_with(".pkg.tar.xz"))
                    && !lower.contains("-debug-")
                    && lower.contains(&rpm_arch.to_ascii_lowercase())
            }
            LinuxPackageKind::Deb => {
                lower.ends_with(".deb") && lower.contains(&deb_arch.to_ascii_lowercase())
            }
            LinuxPackageKind::Unknown => false,
        };
        if !matches {
            continue;
        }
        let sha256 = asset
            .get("digest")
            .and_then(Value::as_str)
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(|h| h.to_ascii_lowercase());
        let size = asset.get("size").and_then(Value::as_u64);
        return Some(SelectedAsset {
            name: name.to_string(),
            url: url.to_string(),
            sha256,
            size,
        });
    }
    None
}

/// Parses a `SHA256SUMS.txt` body and returns the hex digest for `target_name`.
pub fn parse_sha256sums_for(contents: &str, target_name: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file) = parts.next() else {
            continue;
        };
        let normalized = file.trim_start_matches('*');
        if normalized == target_name
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn find_sha256sums_url(release: &Value) -> Option<String> {
    release.get("assets")?.as_array()?.iter().find_map(|asset| {
        let name = asset.get("name")?.as_str()?;
        if name == "SHA256SUMS.txt" {
            asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .map(str::to_string)
        } else {
            None
        }
    })
}

fn build_http_client(timeout_secs: u64) -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(format!("Notava-Linux/{CURRENT_VERSION}"))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Queries GitHub Releases for the newest non-draft `linux-v*` release newer than `CURRENT_VERSION`.
pub async fn check_for_update() -> Result<Option<UpdateInfo>> {
    let client = build_http_client(20);
    let resp = client
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("failed to reach GitHub releases API")?;
    if !resp.status().is_success() {
        return Err(anyhow!("GitHub releases returned HTTP {}", resp.status()));
    }
    let releases: Value = resp
        .json()
        .await
        .context("invalid JSON from GitHub releases API")?;
    let Some(list) = releases.as_array() else {
        return Ok(None);
    };

    let mut best: Option<&Value> = None;
    let mut best_ver = String::new();
    for rel in list {
        if rel.get("draft").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(tag) = rel.get("tag_name").and_then(Value::as_str) else {
            continue;
        };
        if !tag.starts_with("linux-v") {
            continue;
        }
        let version = strip_tag_prefix(tag).to_string();
        if !is_newer_version(&version, CURRENT_VERSION) {
            continue;
        }
        if best.is_none() || is_newer_version(&version, &best_ver) {
            best = Some(rel);
            best_ver = version;
        }
    }

    let Some(release) = best else {
        return Ok(None);
    };

    let tag = release
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let release_url = release
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/halildnm/Notava/releases")
        .to_string();
    let notes = release
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let kind = detect_package_kind();
    let (rpm_arch, deb_arch) = current_arch_tokens();
    let mut asset = select_best_asset(release, kind, rpm_arch, deb_arch);

    if let Some(ref mut a) = asset {
        if a.sha256.is_none() {
            if let Some(sums_url) = find_sha256sums_url(release) {
                if let Ok(sums_resp) = client.get(sums_url).send().await {
                    if sums_resp.status().is_success() {
                        if let Ok(body) = sums_resp.text().await {
                            a.sha256 = parse_sha256sums_for(&body, &a.name);
                        }
                    }
                }
            }
        }
    }

    let (asset_name, asset_url, asset_sha256, asset_size) = match asset {
        Some(a) => (Some(a.name), Some(a.url), a.sha256, a.size),
        None => (None, None, None, None),
    };

    Ok(Some(UpdateInfo {
        tag,
        version: best_ver,
        release_url,
        notes,
        package_kind: kind,
        asset_name,
        asset_url,
        asset_sha256,
        asset_size,
    }))
}

/// Streams the package asset to a world-readable staging directory under `/tmp`
/// (so Debian/Ubuntu's `_apt` sandbox user can read `.deb` files) and verifies size & SHA-256.
pub async fn download_and_verify_update(info: &UpdateInfo, cache_dir: &Path) -> Result<PathBuf> {
    let url = info
        .asset_url
        .as_deref()
        .ok_or_else(|| anyhow!("No downloadable package asset for this Linux distribution"))?;
    let name = info
        .asset_name
        .as_deref()
        .ok_or_else(|| anyhow!("Missing update asset filename"))?;
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(anyhow!("Refusing unsafe update asset filename: {name}"));
    }
    if info
        .asset_sha256
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        return Err(anyhow!(
            "Refusing update without verified SHA-256 checksum from release metadata"
        ));
    }

    let base_tmp = if info.package_kind == LinuxPackageKind::Deb {
        std::env::temp_dir().join(format!("notava-update-{}", std::process::id()))
    } else {
        cache_dir.join("updates")
    };
    tokio::fs::create_dir_all(&base_tmp).await?;
    #[cfg(unix)]
    if info.package_kind == LinuxPackageKind::Deb {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&base_tmp, std::fs::Permissions::from_mode(0o755));
    }
    let target = base_tmp.join(name);
    let partial = base_tmp.join(format!("{name}.part"));

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .user_agent(format!("Notava-Linux/{CURRENT_VERSION}"))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut resp = client
        .get(url)
        .send()
        .await
        .context("failed to download update package")?;
    if !resp.status().is_success() {
        return Err(anyhow!(
            "update download failed with HTTP {}",
            resp.status()
        ));
    }

    let mut file = tokio::fs::File::create(&partial).await?;
    let mut hasher = Sha256::new();
    let mut written: u64 = 0;

    while let Some(chunk) = resp.chunk().await? {
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        written += chunk.len() as u64;
    }
    file.flush().await?;
    drop(file);

    let actual_hex = format_hex_lower(&hasher.finalize());
    if let Err(e) = verify_bytes_meta(
        written,
        &actual_hex,
        info.asset_size,
        info.asset_sha256.as_deref(),
    ) {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(e);
    }

    tokio::fs::rename(&partial, &target).await?;
    #[cfg(unix)]
    if info.package_kind == LinuxPackageKind::Deb {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644));
    }
    Ok(target)
}

fn verify_bytes_meta(
    actual_size: u64,
    actual_sha256: &str,
    expected_size: Option<u64>,
    expected_sha256: Option<&str>,
) -> Result<()> {
    let Some(exp_sha) = expected_sha256.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(anyhow!("Missing expected SHA-256 checksum"));
    };
    if let Some(exp_size) = expected_size {
        if actual_size != exp_size {
            return Err(anyhow!(
                "Update size mismatch (got {actual_size} bytes, expected {exp_size})"
            ));
        }
    }
    if !actual_sha256.eq_ignore_ascii_case(exp_sha) {
        return Err(anyhow!("Update SHA-256 verification failed"));
    }
    Ok(())
}

/// Spawns a detached helper that waits for `old_pid` to exit before launching the updated binary.
/// Prevents `adw::Application` single-instance D-Bus activation from bouncing onto the dying instance.
pub fn spawn_restart_helper(old_pid: u32, bin_path: &Path) -> Result<()> {
    let bin = bin_path.to_string_lossy().into_owned();
    std::process::Command::new("sh")
        .arg("-c")
        .arg("i=0; while kill -0 \"$1\" 2>/dev/null && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done; exec \"$2\"")
        .arg("notava-restart")
        .arg(old_pid.to_string())
        .arg(bin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("failed to spawn restart helper")?;
    Ok(())
}

fn format_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Returns a copyable manual in-place upgrade command (no uninstall needed).
pub fn manual_upgrade_command(kind: LinuxPackageKind, pkg_path: &Path) -> String {
    let quoted = shell_quote(&pkg_path.to_string_lossy());
    match kind {
        LinuxPackageKind::Rpm => {
            if command_exists("dnf") {
                format!("sudo dnf upgrade -y --setopt=localpkg_gpgcheck=0 {quoted}")
            } else if command_exists("zypper") {
                format!("sudo zypper --non-interactive install --allow-unsigned-rpm {quoted}")
            } else {
                format!("sudo rpm -Uvh {quoted}")
            }
        }
        LinuxPackageKind::ArchPkg => format!("sudo pacman -U --noconfirm {quoted}"),
        LinuxPackageKind::Deb => format!("sudo apt install -y {quoted}"),
        LinuxPackageKind::Unknown => format!("echo {quoted}"),
    }
}

/// Performs an in-place package upgrade via `pkexec` (graphical polkit prompt).
pub async fn install_update_package(kind: LinuxPackageKind, pkg_path: &Path) -> Result<()> {
    if !command_exists("pkexec") {
        return Err(anyhow!("pkexec not found on PATH"));
    }
    let path_str = pkg_path.to_string_lossy().into_owned();
    let args: Vec<String> = match kind {
        LinuxPackageKind::Rpm => {
            if command_exists("dnf") {
                let already_installed = Command::new("rpm")
                    .args(["-q", "notava-linux"])
                    .output()
                    .await
                    .map(|o| o.status.success())
                    .unwrap_or(false);
                let action = if already_installed {
                    "upgrade"
                } else {
                    "install"
                };
                vec![
                    "dnf".into(),
                    action.into(),
                    "-y".into(),
                    "--setopt=localpkg_gpgcheck=0".into(),
                    path_str,
                ]
            } else if command_exists("zypper") {
                vec![
                    "zypper".into(),
                    "--non-interactive".into(),
                    "install".into(),
                    "--allow-unsigned-rpm".into(),
                    path_str,
                ]
            } else {
                vec!["rpm".into(), "-Uvh".into(), path_str]
            }
        }
        LinuxPackageKind::ArchPkg => {
            vec!["pacman".into(), "-U".into(), "--noconfirm".into(), path_str]
        }
        LinuxPackageKind::Deb => vec!["apt-get".into(), "install".into(), "-y".into(), path_str],
        LinuxPackageKind::Unknown => {
            return Err(anyhow!(
                "Unsupported Linux package manager for automatic in-place upgrade"
            ));
        }
    };

    let output = Command::new("pkexec")
        .args(&args)
        .output()
        .await
        .context("failed to run pkexec")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("exited with {}", output.status)
        };
        return Err(anyhow!("{detail}"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn semver_and_prerelease_comparison() {
        assert!(is_newer_version("1.0.0-alpha.1.2", "1.0.0-alpha.1.1"));
        assert!(is_newer_version("linux-v1.0.0-alpha.1.2", "1.0.0-alpha.1"));
        assert!(is_newer_version("1.0.0-beta.1", "1.0.0-alpha.9.9"));
        assert!(is_newer_version("1.0.0", "1.0.0-alpha.1.2"));
        assert!(is_newer_version("1.0.1", "1.0.0"));
        assert!(!is_newer_version("1.0.0-alpha.1.1", "1.0.0-alpha.1.2"));
        assert!(!is_newer_version("1.0.0-alpha.1.2", "1.0.0-alpha.1.2"));
        assert!(!is_newer_version("1.0.0-alpha.9", "1.0.0"));
    }

    #[test]
    fn selects_matching_non_debug_assets_per_distro() {
        let release = json!({
            "assets": [
                {
                    "name": "notava-linux-debuginfo-1.0.0.alpha.1.2-1.fc45.x86_64.rpm",
                    "state": "uploaded",
                    "browser_download_url": "https://example.invalid/dbg.rpm",
                    "size": 10
                },
                {
                    "name": "notava-linux-1.0.0.alpha.1.2-1.fc45.x86_64.rpm",
                    "state": "uploaded",
                    "browser_download_url": "https://example.invalid/app.rpm",
                    "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "size": 4200
                },
                {
                    "name": "notava-linux-debug-1.0.0alpha1.2-1-x86_64.pkg.tar.zst",
                    "state": "uploaded",
                    "browser_download_url": "https://example.invalid/dbg.pkg.tar.zst",
                    "size": 10
                },
                {
                    "name": "notava-linux-1.0.0alpha1.2-1-x86_64.pkg.tar.zst",
                    "state": "uploaded",
                    "browser_download_url": "https://example.invalid/app.pkg.tar.zst",
                    "size": 3100
                },
                {
                    "name": "notava-linux_1.0.0.alpha.1.2-1_amd64.deb",
                    "state": "uploaded",
                    "browser_download_url": "https://example.invalid/app.deb",
                    "size": 2900
                }
            ]
        });

        let rpm = select_best_asset(&release, LinuxPackageKind::Rpm, "x86_64", "amd64").unwrap();
        assert_eq!(rpm.name, "notava-linux-1.0.0.alpha.1.2-1.fc45.x86_64.rpm");
        assert_eq!(rpm.size, Some(4200));
        assert!(rpm.sha256.is_some());

        let arch =
            select_best_asset(&release, LinuxPackageKind::ArchPkg, "x86_64", "amd64").unwrap();
        assert_eq!(arch.name, "notava-linux-1.0.0alpha1.2-1-x86_64.pkg.tar.zst");

        let deb = select_best_asset(&release, LinuxPackageKind::Deb, "x86_64", "amd64").unwrap();
        assert_eq!(deb.name, "notava-linux_1.0.0.alpha.1.2-1_amd64.deb");

        assert!(select_best_asset(&release, LinuxPackageKind::Deb, "aarch64", "arm64").is_none());
    }

    #[test]
    fn parses_sha256sums_and_verifies_meta() {
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sums = format!(
            "{digest}  notava-linux_1.0.0.alpha.1.2-1_amd64.deb\nffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff *other.rpm\n"
        );
        assert_eq!(
            parse_sha256sums_for(&sums, "notava-linux_1.0.0.alpha.1.2-1_amd64.deb").as_deref(),
            Some(digest)
        );
        assert!(verify_bytes_meta(100, digest, Some(100), Some(digest)).is_ok());
        assert!(verify_bytes_meta(99, digest, Some(100), Some(digest)).is_err());
        assert!(verify_bytes_meta(100, "bad", Some(100), Some(digest)).is_err());
    }
}
