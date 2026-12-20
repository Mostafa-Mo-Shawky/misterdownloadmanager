//! A batch of media sent by a program (grok-pilot's Point & Collect, a script, the browser
//! host): \`{"batch": {...}}\`, answered (\`mdm_ipc::batch\`). Many addresses with one quality,
//! format, codec, save folder and optional subfolder; a YouTube playlist is listed and its
//! videos added as one group; a profile, its stories or highlights go to gallery-dl as the
//! gallery window would add them. The browser's cookies and headers that came with the batch
//! stay with each download in memory only, as for the browser's button.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mdm_ipc::batch::{self, BatchAsk, BatchEntry};
use mdm_tools::prefs::{self, Codec, Format, Prefs, Quality};
use mdm_tools::video::{Container, Subs};

use crate::app::App;
use crate::model::Category;

/// A playlist of a batch being listed.
struct PendingPlaylist {
    listing: mdm_tools::playlist::Listing,
    pick: Option<batch::PlaylistPick>,
    selector: String,
    container: Container,
    audio_only: bool,
    folder: PathBuf,
    context: mdm_ipc::Command,
    start_now: bool,
    since: Instant,
}

static PENDING: Mutex<Vec<PendingPlaylist>> = Mutex::new(Vec::new());

/// How long a playlist's listing may take before what was listed is added.
const LIST_WAIT: Duration = Duration::from_secs(600);

fn quality(s: Option<&str>) -> Result<Option<Quality>, String> {
    match s.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Quality::parse(s)
            .map(Some)
            .ok_or_else(|| format!("unknown quality: {s}")),
        None => Ok(None),
    }
}

fn codec(s: Option<&str>) -> Result<Option<Codec>, String> {
    match s.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Codec::parse(s)
            .map(Some)
            .ok_or_else(|| format!("unknown codec: {s}")),
        None => Ok(None),
    }
}

fn format(s: Option<&str>) -> Result<Option<Format>, String> {
    match s.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Format::parse(s)
            .map(Some)
            .ok_or_else(|| format!("unknown format: {s}")),
        None => Ok(None),
    }
}

/// The folder a batch saves in: \`save_path\` (an existing folder, no \`..\` in it) or the Video
/// category's, then its subfolder.
fn batch_folder(app: &App, ask: &BatchAsk) -> Result<PathBuf, String> {
    let mut dir = match ask.save_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => {
            let path = PathBuf::from(p);
            if !path.is_absolute()
                || path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(format!("not a full folder path: {p}"));
            }
            if path.exists() && !path.is_dir() {
                return Err(format!("not a folder: {p}"));
            }
            if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(format!("a link, not a folder: {p}"));
            }
            path
        }
        None => app
            .settings
            .category_dir(Category::Video, &app.downloads),
    };
    if let Some(sub) = ask.subfolder.as_deref() {
        let Some(sub) = prefs::safe_subfolder(sub) else {
            return Err(format!("not a folder name: {sub}"));
        };
        dir = dir.join(sub);
    }
    Ok(dir)
}

fn stem_of(url: &url::Url, name: Option<&str>) -> String {
    if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) {
        let clean = mdm_engine::naming::sanitize(n);
        if !clean.is_empty() {
            return clean;
        }
    }
    let last = url
        .path_segments()
        .and_then(|mut s| s.rfind(|p| !p.is_empty()))
        .unwrap_or("");
    let title = url
        .query_pairs()
        .find(|(k, _)| k == "v")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_else(|| last.to_owned());
    let clean = mdm_engine::naming::sanitize(&title);
    if clean.is_empty() {
        url.host_str().unwrap_or("video").replace('.', "_")
    } else {
        clean
    }
}

fn is_playlist(url: &str) -> bool {
    if batch::is_playlist(url) {
        return true;
    }
    // A channel's lists, or a playlist address without www.
    url::Url::parse(url).is_ok_and(|u| {
        let host = u.host_str().unwrap_or("").to_ascii_lowercase();
        host.ends_with("youtube.com") && u.path() == "/playlist"
    })
}

fn ytdlp_exe() -> Option<PathBuf> {
    let status = crate::helperstatus::latest()?;
    status
        .found
        .ytdlp_ready
        .clone()
        .or_else(|| status.found.ytdlp.clone())
        .map(|i| i.exe)
}

fn ffmpeg_there() -> bool {
    crate::helperstatus::latest().is_some_and(|s| s.found.ffmpeg.is_some())
}

impl App {
    /// A batch (\`{"batch": {...}}\`): checked, added, answered with what was added.
    pub(crate) fn answer_batch(&mut self, cmd: &mdm_ipc::Command) -> String {
        use mdm_ipc::api::{ErrorAnswer, line};
        let Some(ask) = cmd.batch.as_ref() else {
            return line(&ErrorAnswer {
                error: "no batch".into(),
                code: Some("bad-request".into()),
            });
        };
        let items = match batch::checked(ask) {
            Ok(items) => items,
            Err(e) => {
                return line(&ErrorAnswer {
                    error: e.to_string(),
                    code: Some("bad-request".into()),
                });
            }
        };
        let result = (|| -> Result<(usize, usize), String> {
            let folder = batch_folder(self, ask)?;
            let base_q = quality(ask.quality.as_deref())?;
            let base_c = codec(ask.codec.as_deref())?;
            let base_f = format(ask.format.as_deref())?;
            let merge = ffmpeg_there();
            let later = ask.later.unwrap_or(false);
            let mut context = cmd.clone();
            context.batch = None;
            let mut added = 0usize;
            let mut listing = 0usize;
            for entry in &items {
                let url = url::Url::parse(&entry.url).map_err(|e| e.to_string())?;
                let q = quality(entry.quality.as_deref())?.or(base_q);
                let c = codec(entry.codec.as_deref())?.or(base_c);
                let f = format(entry.format.as_deref())?.or(base_f);
                let choice = prefs::choose(&entry.url, &Prefs::default(), q, c, f, merge);
                if is_playlist(&entry.url) {
                    self.start_batch_playlist(
                        entry,
                        ask.playlist.clone(),
                        &choice,
                        &folder,
                        &context,
                        !later,
                    )?;
                    listing += 1;
                    continue;
                }
                if mdm_tools::social::is_social_page(&url) {
                    added += self.add_batch_social(&url, &folder, &context, !later, ask.limit.filter(|n| *n > 0));
                    continue;
                }
                let container = if choice.audio_only || !merge
                {
                    Container::Mp4
                } else {
                    choice.container
                };
                let ext = if choice.audio_only {
                    "m4a"
                } else if container == Container::Mkv {
                    "mkv"
                } else {
                    "mp4"
                };
                let dest = folder.join(format!("{}.{ext}", stem_of(&url, entry.name.as_deref())));
                let mut item_context = context.clone();
                item_context.url = None;
                self.add_video(
                    crate::videodlg::VideoAdd {
                        page: url,
                        selector: choice.selector,
                        dest,
                        category: if choice.audio_only {
                            Category::Music
                        } else {
                            Category::Video
                        },
                        size: None,
                        start_now: !later,
                        context: item_context,
                        subs: Subs::default(),
                        remember: None,
                        preloaded: None,
                        named: entry.name.is_some(),
                        duration: None,
                        part: None,
                        container,
                    },
                    true,
                );
                added += 1;
            }
            Ok((added, listing))
        })();
        match result {
            Ok((added, listing)) => serde_json::json!({
                "ok": true,
                "added": added,
                "playlists_listing": listing,
            })
            .to_string(),
            Err(e) => line(&ErrorAnswer {
                error: e,
                code: Some("bad-request".into()),
            }),
        }
    }

    /// A profile, its stories or its highlights in a batch: as the gallery window adds its
    /// default pick for that address.
    fn add_batch_social(
        &mut self,
        url: &url::Url,
        base: &Path,
        context: &mdm_ipc::Command,
        start_now: bool,
        limit: Option<u64>,
    ) -> usize {
        let Some(s) = mdm_tools::social::classify(url) else {
            return 0;
        };
        let pick = mdm_tools::social::default_pick(&s);
        let profile = base.join(mdm_tools::gallery::name_of(url));
        let mut targets = mdm_tools::social::targets(&s, &pick)
            .into_iter()
            .filter_map(|t| {
                let u = url::Url::parse(&t.url).ok()?;
                let folder = mdm_tools::social::subfolder_path(&profile, t.subfolder.as_deref());
                let name = match &t.subfolder {
                    Some(sub) => format!("{} - {sub}", mdm_tools::gallery::name_of(&u)),
                    None => mdm_tools::gallery::name_of(&u),
                };
                Some((u, folder, name, t.options))
            });
        let Some((page, folder, name, options)) = targets.next() else {
            return 0;
        };
        let more: Vec<_> = targets.collect();
        let n = 1 + more.len();
        self.add_gallery(crate::gallerydlg::GalleryAdd {
            page,
            folder,
            name,
            limit,
            start_now,
            options,
            more,
            context: context.clone(),
        });
        n
    }

    fn start_batch_playlist(
        &mut self,
        entry: &BatchEntry,
        pick: Option<batch::PlaylistPick>,
        choice: &prefs::Choice,
        folder: &Path,
        context: &mdm_ipc::Command,
        start_now: bool,
    ) -> Result<(), String> {
        let Some(exe) = ytdlp_exe() else {
            return Err("yt-dlp is not installed".into());
        };
        let listing = mdm_tools::playlist::Listing::start(
            &exe,
            &entry.url,
            &crate::videodlg::from_browser(context),
            1,
            None,
        )
        .map_err(|e| e.to_string())?;
        let container = if choice.audio_only || !ffmpeg_there() {
            Container::Mp4
        } else {
            choice.container
        };
        PENDING.lock().unwrap().push(PendingPlaylist {
            listing,
            pick,
            selector: choice.selector.clone(),
            container,
            audio_only: choice.audio_only,
            folder: folder.to_owned(),
            context: context.clone(),
            start_now,
            since: Instant::now(),
        });
        Ok(())
    }

    /// Playlists of batches whose listing finished: added as one group each.
    pub(crate) fn poll_batch_playlists(&mut self, ctx: &egui::Context) {
        let ready: Vec<PendingPlaylist> = {
            let mut pending = PENDING.lock().unwrap();
            if pending.is_empty() {
                return;
            }
            let mut ready = Vec::new();
            let mut keep = Vec::new();
            for p in pending.drain(..) {
                let progress = p.listing.progress();
                if progress.done || p.since.elapsed() > LIST_WAIT {
                    ready.push(p);
                } else {
                    keep.push(p);
                }
            }
            *pending = keep;
            ready
        };
        if ready.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }
        for p in ready {
            let entries = p.listing.entries_from(0);
            let total = entries.iter().map(|e| e.index).max();
            let wanted = p
                .pick
                .as_ref()
                .and_then(|k| k.items.as_deref())
                .and_then(|spec| prefs::parse_range(spec, total));
            let numbered = p.pick.as_ref().and_then(|k| k.numbered).unwrap_or(true);
            let subs = if p.pick.as_ref().and_then(|k| k.subtitles).unwrap_or(false) && !p.audio_only
            {
                self.settings.video_subs.clone().or_all()
            } else {
                Subs::default()
            };
            let title = p
                .listing
                .progress()
                .title
                .map(|t| mdm_engine::naming::sanitize(&t))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "Playlist".into());
            let width = mdm_tools::playlist::number_width(total.unwrap_or(entries.len() as u64));
            let mut list = Vec::new();
            for e in entries {
                if e.unavailable {
                    continue;
                }
                if let Some(w) = &wanted
                    && !w.contains(&e.index)
                {
                    continue;
                }
                let Ok(page) = url::Url::parse(&e.url) else {
                    continue;
                };
                let template = if numbered {
                    "{number} - {title}"
                } else {
                    "{title}"
                };
                let name = mdm_tools::playlist::fill(template, &e, width);
                list.push((page, name));
            }
            if list.is_empty() {
                tracing::info!("batch: a playlist listed no video to add");
                continue;
            }
            self.add_playlist(crate::playlistdlg::PlaylistAdd {
                entries: list,
                selector: p.selector,
                ext: if p.audio_only {
                    "m4a"
                } else if p.container == Container::Mkv {
                    "mkv"
                } else {
                    "mp4"
                },
                folder: p.folder.join(title),
                category: if p.audio_only {
                    Category::Music
                } else {
                    Category::Video
                },
                start_now: p.start_now,
                context: p.context,
                subs,
                remember: None,
                container: p.container,
            });
        }
        self.dirty = true;
    }
}

trait OrAll {
    fn or_all(self) -> Subs;
}

impl OrAll for Subs {
    /// The remembered subtitle languages, or every one the uploader gave.
    fn or_all(mut self) -> Subs {
        if self.langs.is_empty() {
            self.langs = vec![mdm_tools::video::ALL_UPLOADERS.to_owned()];
        }
        self
    }
}
