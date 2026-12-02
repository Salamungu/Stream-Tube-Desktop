//! In-app update notifications from the upstream project's GitHub releases (notifier-only).
use crate::api::http;
use crate::i18n::tf;
use crate::store;
use crate::ui::{blocking, toast};
use gpui_kit::*;
use anyhow::{Result, anyhow};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

const REPO: &str = "Avaneesh-Inamdar/Stream-Tube-Desktop";
pub const RELEASES_PAGE: &str = "https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/releases";

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub page: String,
}

#[derive(Clone, Debug, Default)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Error(String),
}

#[derive(Default)]
pub struct Updates {
    pub status: Status,
    pub dismissed: bool,
}
impl Global for Updates {}

static BUSY: AtomicBool = AtomicBool::new(false);

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// (major, minor, patch, stage, stage number). A plain release ranks above any
/// alpha / beta / rc of the same number.
fn parse_version(v: &str) -> (u64, u64, u64, u32, u64) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = v.split_once('-').unwrap_or((v, ""));
    let mut n = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let (a, b, c) = (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0));
    let pre = pre.to_ascii_lowercase();
    let stage = if pre.is_empty() {
        9
    } else if pre.starts_with("rc") {
        3
    } else if pre.starts_with("beta") {
        2
    } else if pre.starts_with("alpha") {
        1
    } else {
        0
    };
    let num = pre.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
    (a, b, c, stage, num)
}

pub fn is_newer(tag: &str, current: &str) -> bool {
    parse_version(tag) > parse_version(current)
}

pub fn release_version(rel: &Release) -> &str {
    rel.tag.trim().trim_start_matches(['v', 'V'])
}

pub fn banner_text(rel: &Release) -> String {
    format!("Update Available (v{}) — run /update-streamtube in Antigravity", release_version(rel))
}

pub fn open_release_notes(rel: &Release) {
    let url = if crate::ui::is_web_url(&rel.page) { rel.page.as_str() } else { RELEASES_PAGE };
    crate::ui::open_web(url);
}

/// SHA-256 of a file, as lowercase hex.
pub(crate) fn file_sha256(path: &std::path::Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The newest published release, if it is newer than this build.
pub fn check() -> Result<Option<Release>> {
    let v = http::get_json(&format!("https://api.github.com/repos/{REPO}/releases?per_page=15"))?;
    let list = v.as_array().ok_or_else(|| anyhow!("unexpected reply from GitHub"))?;
    let newest = list
        .iter()
        .filter(|r| !r.get("draft").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|r| Some((r.get("tag_name")?.as_str()?.to_string(), r)))
        .max_by(|a, b| parse_version(&a.0).cmp(&parse_version(&b.0)));
    let Some((tag, r)) = newest else { return Ok(None) };
    if !is_newer(&tag, current_version()) {
        return Ok(None);
    }
    let page = r.get("html_url").and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(Some(Release { tag, page }))
}

fn set_status(st: Status, cx: &mut App) {
    cx.default_global::<Updates>().status = st;
    cx.refresh_windows();
}

/// Checks GitHub. `manual` reports "up to date" and errors; the startup check stays
/// quiet unless there is something new (and not skipped).
pub fn check_now(manual: bool, cx: &mut App) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    set_status(Status::Checking, cx);
    cx.spawn(async move |cx| {
        let res = blocking(check).await;
        BUSY.store(false, Ordering::SeqCst);
        let _ = cx.update(|cx| match res {
            Ok(Some(rel)) => {
                let skipped = store::kv_get("update_skip").as_deref() == Some(rel.tag.as_str());
                let u = cx.default_global::<Updates>();
                u.status = Status::Available(rel);
                u.dismissed = !manual && skipped;
                cx.refresh_windows();
            }
            Ok(None) => {
                set_status(Status::UpToDate, cx);
                if manual {
                    toast(cx, tf!("Stream Tube {0} is the latest version", current_version()));
                }
            }
            Err(e) => {
                set_status(if manual { Status::Error(e.to_string()) } else { Status::Idle }, cx);
                if manual {
                    toast(cx, tf!("Could not check for updates: {0}", e));
                }
            }
        });
    })
    .detach();
}

/// Startup check, a few seconds after launch.
pub fn check_on_startup(cx: &mut App) {
    if !store::settings_snapshot().check_updates {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_secs(6)).await;
        let _ = cx.update(|cx| check_now(false, cx));
    })
    .detach();
}

pub fn skip(cx: &mut App) {
    if let Status::Available(r) = &cx.default_global::<Updates>().status {
        store::kv_set("update_skip", &r.tag);
    }
}

pub fn dismiss(cx: &mut App) {
    skip(cx);
    cx.default_global::<Updates>().dismissed = true;
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::{Release, banner_text, is_newer, release_version};

    #[test]
    fn versions() {
        assert!(is_newer("v0.1.0", "0.1.0-alpha"));
        assert!(is_newer("v0.1.0-beta", "0.1.0-alpha"));
        assert!(is_newer("v0.1.0-alpha.2", "0.1.0-alpha"));
        assert!(is_newer("v0.2.0-alpha", "0.1.0"));
        assert!(!is_newer("v0.1.0-alpha", "0.1.0-alpha"));
        assert!(!is_newer("v0.1.0-alpha", "0.1.0"));
    }

    #[test]
    fn banner_formats_version_without_duplicate_v() {
        let rel = Release {
            tag: "v1.2.3".into(),
            page: super::RELEASES_PAGE.into(),
        };
        assert_eq!(release_version(&rel), "1.2.3");
        assert_eq!(banner_text(&rel), "Update Available (v1.2.3) — run /update-streamtube in Antigravity");
    }
}
