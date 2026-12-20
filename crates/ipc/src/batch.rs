//! A batch of media a program sends (grok-pilot's Point & Collect, a script): many addresses
//! with one quality, format, codec, save folder and optional subfolder for all, and a choice of
//! its own for any one of them. A YouTube playlist is a batch of one address with `playlist`.
//!
//! Read here, checked here: addresses are http(s) only, a subfolder is one plain name, and a
//! batch holds at most [`MAX_ITEMS`] items.

use serde::{Deserialize, Serialize};

/// The most items one batch may carry.
pub const MAX_ITEMS: usize = 2000;

/// One item of a batch: an address, or an address with choices of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum BatchItem {
    Url(String),
    Detailed(BatchEntry),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BatchEntry {
    pub url: String,
    /// This item's own quality, in place of the batch's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// The file name (without its type), when the sender names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl BatchItem {
    pub fn entry(&self) -> BatchEntry {
        match self {
            BatchItem::Url(u) => BatchEntry {
                url: u.clone(),
                ..Default::default()
            },
            BatchItem::Detailed(e) => e.clone(),
        }
    }
}

/// A YouTube playlist in a batch: which of its videos.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct PlaylistPick {
    /// The videos: `3-7`, `1,4,9-11`, `8-`. None: all of them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<String>,
    /// Number the files in the playlist's order (`01 - Title`). On when not said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbered: Option<bool>,
    /// Save the subtitles too (the video's own language, or these languages).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<bool>,
}

/// A batch request (`{"batch": {...}}`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BatchAsk {
    pub items: Vec<BatchItem>,
    /// `best`, `4k`, `1440p`, `1080p`, `720p`, `audio`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    /// `mp4` or `mkv`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// `best` or `h264` (H.264 + AAC).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// The folder to save in. None: the Video category's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_path: Option<String>,
    /// A folder of its own under `save_path`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subfolder: Option<String>,
    /// Start the downloads at once (default) or add them to the list only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub later: Option<bool>,
    /// For a playlist's address among the items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlist: Option<PlaylistPick>,
    /// For a profile, its stories or highlights among the items: at most this many files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
}

/// The batch request, shared by the app, its command line and the browser host.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BatchField {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<BatchAsk>,
}

/// Why a batch is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchError {
    Empty,
    TooMany(usize),
    BadUrl(String),
    BadChoice(String),
    BadSubfolder(String),
}

impl std::fmt::Display for BatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BatchError::Empty => write!(f, "the batch has no items"),
            BatchError::TooMany(n) => write!(f, "the batch has {n} items, more than {MAX_ITEMS}"),
            BatchError::BadUrl(u) => write!(f, "not an http(s) address: {u}"),
            BatchError::BadChoice(c) => write!(f, "unknown quality, format or codec: {c}"),
            BatchError::BadSubfolder(s) => write!(f, "not a folder name: {s}"),
        }
    }
}

fn web(u: &str) -> bool {
    let u = u.trim();
    u.len() <= 8192
        && (u.starts_with("http://") || u.starts_with("https://"))
        && !u.chars().any(|c| c.is_control() || c == ' ')
        && url_host(u)
}

fn url_host(u: &str) -> bool {
    let rest = u.split_once("://").map(|(_, r)| r).unwrap_or("");
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.starts_with('-')
}

/// One plain folder name: no separators, no `..`, no control characters.
pub fn plain_folder(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && t != "."
        && t != ".."
        && !t.contains(['/', '\\'])
        && !t.chars().any(char::is_control)
        && t.len() <= 200
}

/// The batch's items, checked.
pub fn checked(ask: &BatchAsk) -> Result<Vec<BatchEntry>, BatchError> {
    if ask.items.is_empty() {
        return Err(BatchError::Empty);
    }
    if ask.items.len() > MAX_ITEMS {
        return Err(BatchError::TooMany(ask.items.len()));
    }
    if let Some(s) = ask.subfolder.as_deref()
        && !plain_folder(s)
    {
        return Err(BatchError::BadSubfolder(s.to_owned()));
    }
    let mut out = Vec::with_capacity(ask.items.len());
    for it in &ask.items {
        let mut e = it.entry();
        e.url = e.url.trim().to_owned();
        if !web(&e.url) {
            return Err(BatchError::BadUrl(e.url.chars().take(200).collect()));
        }
        out.push(e);
    }
    Ok(out)
}

/// Whether `url` is a YouTube playlist's own page (not one video inside a playlist).
pub fn is_playlist(url: &str) -> bool {
    let Some((base, query)) = url.split_once('?') else {
        return false;
    };
    let base = base.to_ascii_lowercase();
    let yt = [
        "youtube.com/playlist",
        "www.youtube.com/playlist",
        "m.youtube.com/playlist",
        "music.youtube.com/playlist",
    ]
    .iter()
    .any(|p| base.starts_with(&format!("https://{p}")) || base.starts_with(&format!("http://{p}")));
    yt && query
        .split('&')
        .any(|kv| kv.strip_prefix("list=").is_some_and(|v| !v.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_reads_plain_and_detailed_items() {
        let ask: BatchAsk = serde_json::from_str(
            r#"{"items":["https://a.test/1",{"url":"https://a.test/2","quality":"720p"}],
                "quality":"1080p","format":"mkv","codec":"h264","save_path":"/v","subfolder":"Trip"}"#,
        )
        .unwrap();
        let items = checked(&ask).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].quality.as_deref(), Some("720p"));
        assert_eq!(ask.subfolder.as_deref(), Some("Trip"));
    }

    #[test]
    fn bad_batches_are_refused() {
        let mk = |items: Vec<BatchItem>, sub: Option<&str>| BatchAsk {
            items,
            subfolder: sub.map(str::to_owned),
            ..Default::default()
        };
        assert_eq!(checked(&mk(vec![], None)), Err(BatchError::Empty));
        assert!(matches!(
            checked(&mk(vec![BatchItem::Url("file:///etc/passwd".into())], None)),
            Err(BatchError::BadUrl(_))
        ));
        assert!(matches!(
            checked(&mk(vec![BatchItem::Url("javascript:alert(1)".into())], None)),
            Err(BatchError::BadUrl(_))
        ));
        for bad in ["..", "a/b", "a\\\\b", ""] {
            assert!(matches!(
                checked(&mk(vec![BatchItem::Url("https://a.test/".into())], Some(bad))),
                Err(BatchError::BadSubfolder(_))
            ), "{bad}");
        }
    }

    #[test]
    fn playlists_are_told_from_videos() {
        assert!(is_playlist("https://www.youtube.com/playlist?list=PL123"));
        assert!(!is_playlist("https://www.youtube.com/watch?v=x&list=PL123"));
        assert!(!is_playlist("https://www.youtube.com/playlist"));
    }
}
