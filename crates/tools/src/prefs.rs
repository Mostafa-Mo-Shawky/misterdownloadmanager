//! Preferred quality, format and codec for videos, playlists and batches: what a person sets
//! once (Best, 4K, 1440p, 1080p, 720p, audio only; MP4 or MKV; best codec or H.264 + AAC), turned
//! into yt-dlp's format selector, which picks the closest match itself (a height asked for: that
//! height or the best below it, and when the video has nothing that low, the lowest it has).
//! A choice made for one item (the window's quality list, the browser's menu) is used as it is.

use serde::{Deserialize, Serialize};

/// The preferred quality.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    Best,
    #[serde(rename = "2160p", alias = "4k")]
    Uhd,
    #[serde(rename = "1440p")]
    Qhd,
    #[serde(rename = "1080p")]
    Fhd,
    #[serde(rename = "720p")]
    Hd,
    #[serde(rename = "audio")]
    AudioOnly,
}

impl Quality {
    /// The height asked for, when one is.
    pub fn height(self) -> Option<u32> {
        match self {
            Quality::Uhd => Some(2160),
            Quality::Qhd => Some(1440),
            Quality::Fhd => Some(1080),
            Quality::Hd => Some(720),
            _ => None,
        }
    }

    /// A quality as a person or a program writes it: `best`, `4k`, `2160p`, `1440`, `1080p`,
    /// `720p`, `audio`, `audio only`. None for anything else.
    pub fn parse(s: &str) -> Option<Quality> {
        let t = s.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
        Some(match t.as_str() {
            "best" | "bestquality" | "max" => Quality::Best,
            "4k" | "2160" | "2160p" | "uhd" => Quality::Uhd,
            "1440" | "1440p" | "2k" | "qhd" => Quality::Qhd,
            "1080" | "1080p" | "fhd" | "fullhd" => Quality::Fhd,
            "720" | "720p" | "hd" => Quality::Hd,
            "audio" | "audioonly" | "sound" | "soundonly" => Quality::AudioOnly,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Quality::Best => "best",
            Quality::Uhd => "2160p",
            Quality::Qhd => "1440p",
            Quality::Fhd => "1080p",
            Quality::Hd => "720p",
            Quality::AudioOnly => "audio",
        }
    }
}

/// The preferred codec.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// The best the site has (its own ranking).
    #[default]
    Best,
    /// H.264 picture with AAC sound, picked as they are, never converted.
    #[serde(rename = "h264", alias = "compatible", alias = "h264+aac")]
    Compatible,
}

impl Codec {
    pub fn parse(s: &str) -> Option<Codec> {
        let t = s.trim().to_ascii_lowercase().replace([' ', '_'], "");
        Some(match t.as_str() {
            "best" | "any" => Codec::Best,
            "h264" | "h.264" | "avc" | "compatible" | "h264+aac" | "h.264+aac" | "mp4" => {
                Codec::Compatible
            }
            _ => return None,
        })
    }
}

/// The preferred container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Mp4,
    Mkv,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mp4" => Some(Format::Mp4),
            "mkv" => Some(Format::Mkv),
            _ => None,
        }
    }

    pub fn container(self) -> crate::video::Container {
        match self {
            Format::Mp4 => crate::video::Container::Mp4,
            Format::Mkv => crate::video::Container::Mkv,
        }
    }
}

/// The preferences together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub quality: Quality,
    pub codec: Codec,
    pub format: Format,
}

/// What one item is downloaded as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// yt-dlp's `-f`.
    pub selector: String,
    pub container: crate::video::Container,
    pub audio_only: bool,
}

/// TikTok without its watermark, when the site offers it: its watermarked copy (yt-dlp's
/// `download` / `download_addr`, noted "watermarked") is left out whenever another format is
/// there, and taken only when it is the only one.
const NO_WATERMARK: &str = "[format_note!*=watermarked]";

/// Whether `url`'s site watermarks some of its copies (TikTok).
pub fn watermarked_site(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|h| h == "tiktok.com" || h.ends_with(".tiktok.com"))
}

/// The choice for `url` from `prefs`, with a per-item override (`quality`, `codec`, `format`,
/// each used when given) in place of the preference. `merge`: ffmpeg is there to join picture
/// and sound.
pub fn choose(
    url: &str,
    prefs: &Prefs,
    quality: Option<Quality>,
    codec: Option<Codec>,
    format: Option<Format>,
    merge: bool,
) -> Choice {
    let q = quality.unwrap_or(prefs.quality);
    let c = codec.unwrap_or(prefs.codec);
    let f = format.unwrap_or(prefs.format);
    let h = q.height();
    let mut selector = match (q, c) {
        (Quality::AudioOnly, _) => "ba/b".to_owned(),
        (_, Codec::Compatible) => crate::resolve::compatible_selector(merge, h),
        (Quality::Best, Codec::Best) => {
            if merge {
                "bv*+ba/b".to_owned()
            } else {
                "b".to_owned()
            }
        }
        (_, Codec::Best) => {
            let h = h.unwrap_or(1080);
            // That height or the best below it; nothing that low: the lowest there is.
            if merge {
                format!(
                    "bv*[height<={h}]+ba/b[height<={h}]/wv*[height<={h}]+ba/w[height<={h}]"
                )
            } else {
                format!("b[height<={h}]/w[height<={h}]")
            }
        }
    };
    if q != Quality::AudioOnly && watermarked_site(url) {
        selector = without_watermark(&selector, merge);
    }
    Choice {
        selector,
        container: if q == Quality::AudioOnly {
            crate::video::Container::Mp4
        } else {
            f.container()
        },
        audio_only: q == Quality::AudioOnly,
    }
}

/// `selector` as yt-dlp gets it for `url`: on a site that watermarks some copies (TikTok), the
/// copies without the watermark are tried first ([`without_watermark`]); elsewhere, or when the
/// selector already leaves them out, it stays as it is.
pub fn without_watermarked(url: &str, selector: &str) -> String {
    if !watermarked_site(url)
        || selector.contains(NO_WATERMARK)
        || crate::resolve::subtitles_only(selector)
        || crate::resolve::audio_conversion(selector).is_some()
    {
        return selector.to_owned();
    }
    without_watermark(selector, true)
}

/// `selector` with the watermarked copies tried last: every alternative first without them,
/// then the selector as it is.
fn without_watermark(selector: &str, _merge: bool) -> String {
    let clean: Vec<String> = split_alternatives(selector)
        .into_iter()
        .map(|alt| {
            alt.split('+')
                .map(|part| match part.find('[') {
                    // A filter already there: the watermark filter after it.
                    Some(_) if part.contains("format_note") => part.to_owned(),
                    _ => format!("{part}{NO_WATERMARK}"),
                })
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect();
    format!("{}/{selector}", clean.join("/"))
}

/// A selector's alternatives (`/`), not splitting inside `[…]`.
fn split_alternatives(selector: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for ch in selector.chars() {
        match ch {
            '[' => depth += 1,
            ']' => depth -= 1,
            '/' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    out.push(cur);
    out
}

/// A playlist's videos picked: all, a range (`3-7`, `5-`, `-4`), or a list (`1,4,9-11`), as
/// 1-based places. None when `spec` can't be read. At most `total` when known.
pub fn parse_range(spec: &str, total: Option<u64>) -> Option<Vec<u64>> {
    let mut out = Vec::new();
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => {
                let a = if a.trim().is_empty() {
                    1
                } else {
                    a.trim().parse::<u64>().ok()?
                };
                let b = if b.trim().is_empty() {
                    total?
                } else {
                    b.trim().parse::<u64>().ok()?
                };
                (a, b)
            }
            None => {
                let n = part.parse::<u64>().ok()?;
                (n, n)
            }
        };
        if a == 0 || b < a {
            return None;
        }
        let b = total.map_or(b, |t| b.min(t));
        for n in a..=b {
            if !out.contains(&n) {
                out.push(n);
            }
            if out.len() > 100_000 {
                return None;
            }
        }
    }
    Some(out)
}

/// A folder name under the save folder: one plain name, never a path out of it.
pub fn safe_subfolder(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let clean = mdm_engine::naming::sanitize(t);
    let clean = clean.trim_matches(['.', ' ']).to_owned();
    (!clean.is_empty() && clean != "..").then_some(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualities_are_read_as_people_write_them() {
        assert_eq!(Quality::parse("Best"), Some(Quality::Best));
        assert_eq!(Quality::parse("4K"), Some(Quality::Uhd));
        assert_eq!(Quality::parse("2160p"), Some(Quality::Uhd));
        assert_eq!(Quality::parse("1440p"), Some(Quality::Qhd));
        assert_eq!(Quality::parse("1080"), Some(Quality::Fhd));
        assert_eq!(Quality::parse("720p"), Some(Quality::Hd));
        assert_eq!(Quality::parse("Audio only"), Some(Quality::AudioOnly));
        assert_eq!(Quality::parse("8k"), None);
        assert_eq!(Codec::parse("H.264+AAC"), Some(Codec::Compatible));
        assert_eq!(Format::parse("MKV"), Some(Format::Mkv));
    }

    #[test]
    fn selectors_take_the_closest_below() {
        let p = Prefs::default();
        let c = choose("https://youtu.be/x", &p, None, None, None, true);
        assert_eq!(c.selector, "bv*+ba/b");
        let c = choose(
            "https://youtu.be/x",
            &p,
            Some(Quality::Fhd),
            None,
            Some(Format::Mkv),
            true,
        );
        assert_eq!(
            c.selector,
            "bv*[height<=1080]+ba/b[height<=1080]/wv*[height<=1080]+ba/w[height<=1080]"
        );
        assert_eq!(c.container, crate::video::Container::Mkv);
        let c = choose("https://youtu.be/x", &p, Some(Quality::Hd), None, None, false);
        assert_eq!(c.selector, "b[height<=720]/w[height<=720]");
        let c = choose(
            "https://youtu.be/x",
            &p,
            Some(Quality::Uhd),
            Some(Codec::Compatible),
            None,
            true,
        );
        assert_eq!(
            c.selector,
            crate::resolve::compatible_selector(true, Some(2160))
        );
        let c = choose("https://youtu.be/x", &p, Some(Quality::AudioOnly), None, Some(Format::Mkv), true);
        assert!(c.audio_only);
        assert_eq!(c.selector, "ba/b");
        assert_eq!(c.container, crate::video::Container::Mp4);
    }

    #[test]
    fn a_preference_is_used_unless_the_item_overrides_it() {
        let p = Prefs {
            quality: Quality::Hd,
            codec: Codec::Best,
            format: Format::Mkv,
        };
        let c = choose("https://youtu.be/x", &p, None, None, None, true);
        assert!(c.selector.starts_with("bv*[height<=720]"));
        assert_eq!(c.container, crate::video::Container::Mkv);
        let c = choose("https://youtu.be/x", &p, Some(Quality::Best), None, Some(Format::Mp4), true);
        assert_eq!(c.selector, "bv*+ba/b");
        assert_eq!(c.container, crate::video::Container::Mp4);
    }

    #[test]
    fn tiktok_prefers_the_copy_without_a_watermark() {
        let p = Prefs::default();
        let c = choose("https://www.tiktok.com/@a/video/1", &p, None, None, None, true);
        assert_eq!(
            c.selector,
            "bv*[format_note!*=watermarked]+ba[format_note!*=watermarked]/b[format_note!*=watermarked]/bv*+ba/b"
        );
        let c = choose("https://vm.tiktok.com/abc/", &p, Some(Quality::AudioOnly), None, None, true);
        assert_eq!(c.selector, "ba/b");
        assert!(!watermarked_site("https://nottiktok.com/x"));
    }

    #[test]
    fn ranges_and_lists_of_playlist_items() {
        assert_eq!(parse_range("3-5", None), Some(vec![3, 4, 5]));
        assert_eq!(parse_range("1,4,6-7", None), Some(vec![1, 4, 6, 7]));
        assert_eq!(parse_range("8-", Some(10)), Some(vec![8, 9, 10]));
        assert_eq!(parse_range("-2", Some(10)), Some(vec![1, 2]));
        assert_eq!(parse_range("2-9", Some(3)), Some(vec![2, 3]));
        assert_eq!(parse_range("8-", None), None);
        assert_eq!(parse_range("0", None), None);
        assert_eq!(parse_range("5-3", None), None);
        assert_eq!(parse_range("a", None), None);
    }

    #[test]
    fn subfolders_stay_inside() {
        assert_eq!(safe_subfolder("My list"), Some("My list".into()));
        let s = safe_subfolder("../../etc").unwrap();
        assert!(!s.contains('/') && !s.starts_with('.'));
        assert_eq!(safe_subfolder("  "), None);
    }
}
