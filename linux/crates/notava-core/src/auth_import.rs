use crate::innertube::auth::compute_sapisidhash;
use crate::innertube::client::MUSIC_ORIGIN;
use anyhow::{anyhow, Context, Result};
use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::process::Command;

pub const YOUTUBE_MUSIC_LOGIN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&prompt=select_account&continue=https%3A%2F%2Fmusic.youtube.com%2F";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrowserKind {
    Firefox,
    Zen,
    LibreWolf,
    Chrome,
    Chromium,
    Brave,
    Vivaldi,
    Edge,
}

impl BrowserKind {
    pub const ALL: &'static [BrowserKind] = &[
        Self::Firefox,
        Self::Zen,
        Self::LibreWolf,
        Self::Chrome,
        Self::Chromium,
        Self::Brave,
        Self::Vivaldi,
        Self::Edge,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Firefox => "Firefox",
            Self::Zen => "Zen Browser",
            Self::LibreWolf => "LibreWolf",
            Self::Chrome => "Google Chrome",
            Self::Chromium => "Chromium",
            Self::Brave => "Brave",
            Self::Vivaldi => "Vivaldi",
            Self::Edge => "Microsoft Edge",
        }
    }

    pub fn ytdlp_name(self) -> &'static str {
        match self {
            Self::Firefox => "firefox",
            Self::Zen => "firefox",
            Self::LibreWolf => "firefox",
            Self::Chrome => "chrome",
            Self::Chromium => "chromium",
            Self::Brave => "brave",
            Self::Vivaldi => "vivaldi",
            Self::Edge => "edge",
        }
    }

    fn is_gecko(self) -> bool {
        matches!(self, Self::Firefox | Self::Zen | Self::LibreWolf)
    }

    fn config_roots(self) -> Vec<PathBuf> {
        let Some(home) = dirs::home_dir() else {
            return Vec::new();
        };
        match self {
            Self::Firefox => vec![
                home.join(".mozilla/firefox"),
                home.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
                home.join("snap/firefox/common/.mozilla/firefox"),
            ],
            Self::Zen => vec![
                home.join(".zen"),
                home.join(".var/app/app.zen_browser.zen/.zen"),
                home.join(".var/app/io.github.zen_browser.zen/.zen"),
            ],
            Self::LibreWolf => vec![
                home.join(".librewolf"),
                home.join(".var/app/io.gitlab.librewolf-community/.librewolf"),
            ],
            Self::Chrome => vec![
                home.join(".config/google-chrome"),
                home.join(".var/app/com.google.Chrome/config/google-chrome"),
            ],
            Self::Chromium => vec![
                home.join(".config/chromium"),
                home.join(".var/app/org.chromium.Chromium/config/chromium"),
                home.join("snap/chromium/common/chromium"),
            ],
            Self::Brave => vec![
                home.join(".config/BraveSoftware/Brave-Browser"),
                home.join(".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"),
            ],
            Self::Vivaldi => vec![
                home.join(".config/vivaldi"),
                home.join(".var/app/com.vivaldi.Vivaldi/config/vivaldi"),
            ],
            Self::Edge => vec![
                home.join(".config/microsoft-edge"),
                home.join(".var/app/com.microsoft.Edge/config/microsoft-edge"),
            ],
        }
    }

    pub fn is_installed(self) -> bool {
        self.config_roots().iter().any(|p| p.is_dir())
    }
}

/// Returns browsers detected on this Linux machine.
pub fn detect_installed_browsers() -> Vec<BrowserKind> {
    BrowserKind::ALL
        .iter()
        .copied()
        .filter(|b| b.is_installed())
        .collect()
}

/// Matches an XDG `.desktop` browser ID (case-insensitive) to a supported `BrowserKind`.
pub fn parse_desktop_browser(desktop_id: &str) -> Option<BrowserKind> {
    let lower = desktop_id.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.contains("zen") {
        Some(BrowserKind::Zen)
    } else if lower.contains("librewolf") {
        Some(BrowserKind::LibreWolf)
    } else if lower.contains("firefox") {
        Some(BrowserKind::Firefox)
    } else if lower.contains("brave") {
        Some(BrowserKind::Brave)
    } else if lower.contains("vivaldi") {
        Some(BrowserKind::Vivaldi)
    } else if lower.contains("edge") || lower.contains("msedge") {
        Some(BrowserKind::Edge)
    } else if lower.contains("chromium") {
        Some(BrowserKind::Chromium)
    } else if lower.contains("google-chrome") || lower.contains("chrome") {
        Some(BrowserKind::Chrome)
    } else {
        None
    }
}

/// Detects the user's default Linux web browser via `xdg-settings` / `xdg-mime`.
pub fn detect_default_browser() -> Option<BrowserKind> {
    for (bin, args) in [
        ("xdg-settings", &["get", "default-web-browser"][..]),
        (
            "xdg-mime",
            &["query", "default", "x-scheme-handler/https"][..],
        ),
    ] {
        if let Ok(out) = std::process::Command::new(bin).args(args).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(kind) = parse_desktop_browser(&text) {
                    return Some(kind);
                }
            }
        }
    }
    None
}

/// Returns installed browsers ordered with the detected default browser first (deduplicated).
pub fn ordered_browsers_for_signin() -> Vec<BrowserKind> {
    let mut ordered = Vec::new();
    let installed = detect_installed_browsers();
    if let Some(def) = detect_default_browser() {
        if installed.contains(&def) {
            ordered.push(def);
        }
    }
    for b in installed {
        if !ordered.contains(&b) {
            ordered.push(b);
        }
    }
    ordered
}

fn max_mtime_for_files(dir: &Path, names: &[&str]) -> Option<std::time::SystemTime> {
    let mut best: Option<std::time::SystemTime> = None;
    for name in names {
        let candidate = dir.join(name);
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if let Ok(mtime) = meta.modified() {
                if best.map(|t| mtime > t).unwrap_or(true) {
                    best = Some(mtime);
                }
            }
        }
    }
    best
}

fn latest_cookie_db_mtime_in_roots(
    is_gecko: bool,
    roots: &[PathBuf],
) -> Option<std::time::SystemTime> {
    let mut best: Option<std::time::SystemTime> = None;
    let update = |best: &mut Option<std::time::SystemTime>, cand: Option<std::time::SystemTime>| {
        if let Some(t) = cand {
            if best.map(|b| t > b).unwrap_or(true) {
                *best = Some(t);
            }
        }
    };
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            if is_gecko {
                update(
                    &mut best,
                    max_mtime_for_files(
                        &dir,
                        &["cookies.sqlite", "cookies.sqlite-wal", "cookies.sqlite-shm"],
                    ),
                );
            } else {
                update(
                    &mut best,
                    max_mtime_for_files(
                        &dir,
                        &[
                            "Cookies",
                            "Cookies-wal",
                            "Cookies-journal",
                            "Network/Cookies",
                            "Network/Cookies-wal",
                            "Network/Cookies-journal",
                        ],
                    ),
                );
            }
        }
    }
    best
}

/// Returns the newest modification timestamp across cookie DB files (including WAL/journal)
/// for the given browser so background login polling can detect fresh sign-ins cleanly.
pub fn latest_cookie_db_mtime(kind: BrowserKind) -> Option<std::time::SystemTime> {
    latest_cookie_db_mtime_in_roots(kind.is_gecko(), &kind.config_roots())
}

/// Finds the newest Chromium profile directory containing `Cookies` or `Network/Cookies`.
fn find_chromium_profile_dir(roots: &[PathBuf]) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let has_db = dir.join("Network/Cookies").is_file() || dir.join("Cookies").is_file();
            if !has_db {
                continue;
            }
            let mtime = max_mtime_for_files(
                &dir,
                &[
                    "Network/Cookies",
                    "Network/Cookies-wal",
                    "Cookies",
                    "Cookies-wal",
                ],
            )
            .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                best = Some((mtime, dir));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Finds the newest `cookies.sqlite` file across Gecko profile directories.
fn find_gecko_cookies_db(roots: &[PathBuf]) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let candidate = entry.path().join("cookies.sqlite");
            if candidate.is_file() {
                let mtime = std::fs::metadata(&candidate)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                    best = Some((mtime, candidate));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn read_gecko_cookies(db_path: &Path) -> Result<String> {
    let tmp = tempfile::tempdir().context("failed to create temp dir for cookie import")?;
    let copy_db = tmp.path().join("cookies.sqlite");
    std::fs::copy(db_path, &copy_db)?;
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{suffix}", db_path.display()));
        if side.is_file() {
            let _ = std::fs::copy(&side, tmp.path().join(format!("cookies.sqlite{suffix}")));
        }
    }
    let conn = Connection::open_with_flags(&copy_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = conn.prepare(
        "SELECT name, value FROM moz_cookies
         WHERE host LIKE '%youtube.com' OR host LIKE '%google.com'",
    )?;
    let mut pairs = std::collections::BTreeMap::<String, String>::new();
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows.flatten() {
        if !row.0.trim().is_empty() && !row.1.trim().is_empty() {
            pairs.insert(row.0, row.1);
        }
    }
    let header = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");
    if compute_sapisidhash(&header, MUSIC_ORIGIN, 1).is_none() {
        return Err(anyhow!(
            "No signed-in YouTube Music cookies (SAPISID) found in browser profile"
        ));
    }
    Ok(header)
}

fn parse_netscape_cookies(contents: &str) -> Option<String> {
    let mut pairs = std::collections::BTreeMap::<String, String>::new();
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() < 7 {
            continue;
        }
        let domain = cols[0].to_ascii_lowercase();
        if !domain.contains("youtube.com") && !domain.contains("google.com") {
            continue;
        }
        let name = cols[5].trim();
        let value = cols[6].trim();
        if !name.is_empty() && !value.is_empty() {
            pairs.insert(name.to_string(), value.to_string());
        }
    }
    if pairs.is_empty() {
        return None;
    }
    let header = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");
    compute_sapisidhash(&header, MUSIC_ORIGIN, 1).map(|_| header)
}

/// Imports YouTube Music session cookies from a local Linux browser.
pub async fn import_cookies_from_browser(kind: BrowserKind) -> Result<String> {
    if kind.is_gecko() {
        let db = find_gecko_cookies_db(&kind.config_roots()).ok_or_else(|| {
            anyhow!(
                "Could not locate cookies.sqlite for {}",
                kind.display_name()
            )
        })?;
        return tokio::task::spawn_blocking(move || read_gecko_cookies(&db))
            .await
            .context("cookie reader task panicked")?;
    }

    let browser_spec = match find_chromium_profile_dir(&kind.config_roots()) {
        Some(dir) => {
            let s = dir.to_string_lossy();
            if s.contains("/.var/app/") || s.contains("/snap/") {
                format!("{}:{}", kind.ytdlp_name(), s)
            } else {
                kind.ytdlp_name().to_string()
            }
        }
        None => kind.ytdlp_name().to_string(),
    };

    let tmp_dir = tempfile::tempdir().context("failed to create temp cookie dir")?;
    let netscape_file = tmp_dir.path().join("cookies.txt");
    let mut cmd = Command::new("yt-dlp");
    cmd.kill_on_drop(true);
    cmd.args([
        "--cookies-from-browser",
        &browser_spec,
        "--cookies",
        &netscape_file.to_string_lossy(),
        "--skip-download",
        "--no-warnings",
        "--quiet",
        "https://music.youtube.com/",
    ]);
    let _ = tokio::time::timeout(Duration::from_secs(20), cmd.output()).await;
    if !netscape_file.is_file() {
        return Err(anyhow!(
            "Failed to export cookies from {} (is yt-dlp installed and are you signed into music.youtube.com?)",
            kind.display_name()
        ));
    }
    let text = std::fs::read_to_string(&netscape_file)?;
    parse_netscape_cookies(&text).ok_or_else(|| {
        anyhow!(
            "No signed-in YouTube Music cookies (SAPISID) found in {}",
            kind.display_name()
        )
    })
}

/// Attempts cookie import across all detected browsers (default browser first).
pub async fn import_cookies_from_any_browser() -> Result<(BrowserKind, String)> {
    let candidates = ordered_browsers_for_signin();
    let list: Vec<BrowserKind> = if candidates.is_empty() {
        BrowserKind::ALL.to_vec()
    } else {
        candidates
    };
    let mut last_err = None;
    for kind in list {
        match import_cookies_from_browser(kind).await {
            Ok(cookie) => return Ok((kind, cookie)),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow!("No signed-in YouTube Music cookies found")))
}

/// Extracts a valid YouTube Music `Cookie` header from a pasted raw cookie string,
/// `Cookie: ...` header line, or browser DevTools `Copy as cURL` snippet.
pub fn extract_cookie_from_paste(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Try cURL `-H 'cookie: ...'` or `-b '...'` extraction first
    static CURL_HEADER_RE: OnceLock<Regex> = OnceLock::new();
    static CURL_COOKIE_FLAG_RE: OnceLock<Regex> = OnceLock::new();
    let hdr_re = CURL_HEADER_RE
        .get_or_init(|| Regex::new(r#"(?i)-H\s+['"]cookie:\s*([^'"]+)['"]"#).expect("valid regex"));
    let flag_re = CURL_COOKIE_FLAG_RE.get_or_init(|| {
        Regex::new(r#"(?i)(?:-b|--cookie)\s+['"]([^'"]+)['"]"#).expect("valid regex")
    });

    let candidate = if let Some(cap) = hdr_re.captures(trimmed) {
        cap[1].trim().to_string()
    } else if let Some(cap) = flag_re.captures(trimmed) {
        cap[1].trim().to_string()
    } else if let Some(rest) = trimmed
        .strip_prefix("Cookie:")
        .or_else(|| trimmed.strip_prefix("cookie:"))
    {
        rest.trim().to_string()
    } else {
        trimmed.lines().collect::<Vec<_>>().join("; ")
    };

    compute_sapisidhash(&candidate, MUSIC_ORIGIN, 1).map(|_| candidate)
}

/// Saves session cookies with strict `0600` Unix permissions.
pub fn save_cookie_secure(path: &Path, cookie: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, cookie.trim().as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Loads saved session cookies if present and valid.
pub fn load_cookie_secure(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim().to_string();
    compute_sapisidhash(&trimmed, MUSIC_ORIGIN, 1).map(|_| trimmed)
}

/// Deletes saved session cookies.
pub fn clear_cookie_secure(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_cookie_from_raw_header_and_curl() {
        let raw = "SAPISID=abc123; SID=xyz; __Secure-3PAPISID=def456";
        assert_eq!(extract_cookie_from_paste(raw).as_deref(), Some(raw));

        let with_prefix = "Cookie: SAPISID=abc123; SID=xyz";
        assert_eq!(
            extract_cookie_from_paste(with_prefix).as_deref(),
            Some("SAPISID=abc123; SID=xyz")
        );

        let curl = "curl 'https://music.youtube.com/' -H 'cookie: SAPISID=curl123; SID=s1'";
        assert_eq!(
            extract_cookie_from_paste(curl).as_deref(),
            Some("SAPISID=curl123; SID=s1")
        );

        let curl_b = "curl 'https://music.youtube.com/' -b 'SAPISID=bflag; HSID=h'";
        assert_eq!(
            extract_cookie_from_paste(curl_b).as_deref(),
            Some("SAPISID=bflag; HSID=h")
        );

        assert!(extract_cookie_from_paste("no sapisid here").is_none());
    }

    #[test]
    fn parses_netscape_cookie_jar() {
        let jar = "# Netscape HTTP Cookie File\n\
.youtube.com\tTRUE\t/\tTRUE\t1900000000\tSAPISID\ttestval\n\
.google.com\tTRUE\t/\tTRUE\t1900000000\tSID\tsidval\n\
.example.com\tTRUE\t/\tFALSE\t1900000000\tOTHER\tignore\n";
        let got = parse_netscape_cookies(jar).unwrap();
        assert!(got.contains("SAPISID=testval"));
        assert!(got.contains("SID=sidval"));
        assert!(!got.contains("OTHER=ignore"));
    }

    #[test]
    fn parses_xdg_desktop_browser_ids() {
        assert_eq!(
            parse_desktop_browser("org.mozilla.firefox.desktop\n"),
            Some(BrowserKind::Firefox)
        );
        assert_eq!(
            parse_desktop_browser("app.zen_browser.zen.desktop"),
            Some(BrowserKind::Zen)
        );
        assert_eq!(
            parse_desktop_browser("io.gitlab.librewolf-community.desktop"),
            Some(BrowserKind::LibreWolf)
        );
        assert_eq!(
            parse_desktop_browser("com.brave.Browser.desktop"),
            Some(BrowserKind::Brave)
        );
        assert_eq!(
            parse_desktop_browser("google-chrome.desktop"),
            Some(BrowserKind::Chrome)
        );
        assert_eq!(
            parse_desktop_browser("chromium_chromium.desktop"),
            Some(BrowserKind::Chromium)
        );
        assert_eq!(
            parse_desktop_browser("vivaldi-stable.desktop"),
            Some(BrowserKind::Vivaldi)
        );
        assert_eq!(
            parse_desktop_browser("microsoft-edge.desktop"),
            Some(BrowserKind::Edge)
        );
        assert_eq!(parse_desktop_browser("unknown-app.desktop"), None);
    }

    #[test]
    fn tracks_cookie_db_mtime_for_gecko_and_chromium() {
        let gecko_root = tempfile::tempdir().unwrap();
        let gecko_prof = gecko_root.path().join("abc.default-release");
        std::fs::create_dir_all(&gecko_prof).unwrap();
        assert!(
            latest_cookie_db_mtime_in_roots(true, &[gecko_root.path().to_path_buf()]).is_none()
        );
        let wal = gecko_prof.join("cookies.sqlite-wal");
        std::fs::write(&wal, b"wal").unwrap();
        assert!(
            latest_cookie_db_mtime_in_roots(true, &[gecko_root.path().to_path_buf()]).is_some()
        );

        let chrom_root = tempfile::tempdir().unwrap();
        let net_dir = chrom_root.path().join("Default/Network");
        std::fs::create_dir_all(&net_dir).unwrap();
        assert!(
            latest_cookie_db_mtime_in_roots(false, &[chrom_root.path().to_path_buf()]).is_none()
        );
        let cookies = net_dir.join("Cookies");
        std::fs::write(&cookies, b"db").unwrap();
        assert!(
            latest_cookie_db_mtime_in_roots(false, &[chrom_root.path().to_path_buf()]).is_some()
        );
        assert_eq!(
            find_chromium_profile_dir(&[chrom_root.path().to_path_buf()]).as_deref(),
            Some(chrom_root.path().join("Default").as_path())
        );
    }
}
