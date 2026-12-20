//! Download a gallery (#58): a gallery's page (Wikimedia Commons, Flickr, DeviantArt…) given to
//! Add URL opens this window instead of downloading the page as a file. gallery-dl (an optional
//! helper, installed and verified as yt-dlp is, or the person's own) checks it can read the
//! address, offline, and downloads its files into a folder of their own; at most so many files
//! when asked. Started again, it fetches only the files not there yet.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{Pos2, Ui, pos2};

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r, text};

type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

/// What Download Now or Later adds.
pub struct GalleryAdd {
    pub page: url::Url,
    /// The gallery's own folder (Save to, then its name).
    pub folder: PathBuf,
    /// Its name in the list.
    pub name: String,
    pub limit: Option<u64>,
    pub start_now: bool,
    /// gallery-dl options of its own (a profile's posts and reels, some stories).
    pub options: Vec<String>,
    /// The other downloads of the same pick (a group of highlights, some stories), each its
    /// address, folder and name; empty for one gallery.
    pub more: Vec<(url::Url, PathBuf, String, Vec<String>)>,
    /// The browser's request the page came with (its cookies, Referer, User-Agent), kept with
    /// each download in memory only; empty from Add URL.
    pub context: mdm_ipc::Command,
}

pub struct GalleryDialog {
    page: String,
    folder: String,
    limit: String,
    install: Option<Slot<mdm_tools::Installed>>,
    /// gallery-dl's answer for the address (`check`), and the address it was for.
    check: Option<Slot<bool>>,
    checked: Option<(String, bool)>,
    error: Option<String>,
    start_now: Option<bool>,
    asking: crate::dialogs::FolderGate<()>,
    helpers: Option<crate::helpers::Programs>,
    /// The helper as the shared status found it (helperstatus.rs, read beside the window); None
    /// while it is first being read, or read again after an install or Helpers.
    tool: Option<Option<mdm_tools::Installed>>,
    /// The status's ticket `tool` came from.
    tool_seen: Option<u64>,
    /// The ask a newer status must answer before it is taken (an install ended, Helpers closed).
    tool_wanted: u64,
    /// On a phone (galleryphone.rs): the dialog for how many files at most.
    phone_limit: Option<crate::phonekit::Dialog>,
    /// A profile, stories or highlights page (`mdm_tools::social`): what to download of it.
    social: Option<mdm_tools::social::Social>,
    /// Which of the picks offered (`social_scopes`) is chosen.
    scope: usize,
    /// Some stories or highlights: their ids or places, as typed; empty: all of them.
    items: String,
    context: mdm_ipc::Command,
}

// The phone's Download a gallery page, built from phonekit's parts.
#[path = "galleryphone.rs"]
mod phonepage;

impl GalleryDialog {
    pub fn new(folder: PathBuf, page: &str) -> Self {
        GalleryDialog {
            page: page.to_owned(),
            folder: folder.display().to_string(),
            limit: String::new(),
            install: None,
            check: None,
            checked: None,
            error: None,
            start_now: None,
            asking: Default::default(),
            helpers: None,
            tool: None,
            tool_seen: None,
            tool_wanted: 0,
            phone_limit: None,
            social: mdm_tools::social::classify_str(page),
            scope: 0,
            items: String::new(),
            context: mdm_ipc::Command::default(),
        }
    }

    /// The browser sent this page (its cookies and headers come with `context`).
    pub fn with_context(mut self, context: mdm_ipc::Command) -> Self {
        self.context = context;
        self
    }

    fn social_scopes(&self) -> Vec<mdm_tools::social::Scope> {
        self.social
            .as_ref()
            .map(mdm_tools::social::scopes_for)
            .unwrap_or_default()
    }

    /// Re-classify the address whenever the user edits or pastes a different URL.
    fn sync_social(&mut self) {
        let next = mdm_tools::social::classify_str(self.page.trim());
        let same = match (&self.social, &next) {
            (Some(a), Some(b)) => a.site == b.site && a.user == b.user && a.scope == b.scope,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.scope = 0;
        }
        self.social = next;
    }

    /// Extra vertical height for the social mode row (and the "Only these" row when Stories or
    /// Highlights is selected), avoiding an empty gap when Full profile is chosen.
    fn social_extra(&self) -> f32 {
        if self.social.is_none() {
            return 0.0;
        }
        let scopes = self.social_scopes();
        let chosen = scopes
            .get(self.scope)
            .copied()
            .unwrap_or(mdm_tools::social::Scope::Profile);
        if chosen == mdm_tools::social::Scope::Profile {
            31.0
        } else {
            62.0
        }
    }

    /// The downloads the social pick asks for: address, folder, name, options.
    fn social_targets(
        &self,
        base: &std::path::Path,
    ) -> Vec<(url::Url, PathBuf, String, Vec<String>)> {
        use mdm_tools::social as soc;
        let Some(s) = &self.social else {
            return Vec::new();
        };
        let scopes = self.social_scopes();
        let scope = scopes.get(self.scope).copied().unwrap_or(s.scope);
        let items = soc::parse_items(&self.items);
        let pick = match (scope, items.is_empty()) {
            (soc::Scope::Profile, _) => soc::Pick::Profile,
            (soc::Scope::Stories, true) => soc::Pick::Stories,
            (soc::Scope::Stories, false) => soc::Pick::SomeStories(items),
            (soc::Scope::Highlights, true) => soc::Pick::Highlights,
            (soc::Scope::Highlights, false) => soc::Pick::SomeHighlights(items),
        };
        let pick = match (&s.item, scope == s.scope, self.items.trim().is_empty()) {
            // The address names one story or highlight, and nothing else was typed.
            (Some(_), true, true) => soc::default_pick(s),
            _ => pick,
        };
        soc::targets(s, &pick)
            .into_iter()
            .filter_map(|t| {
                let url = url::Url::parse(&t.url).ok()?;
                let folder = soc::subfolder_path(base, t.subfolder.as_deref());
                let name = match &t.subfolder {
                    Some(sub) => format!("{} - {sub}", mdm_tools::gallery::name_of(&url)),
                    None => mdm_tools::gallery::name_of(&url),
                };
                Some((url, folder, name, t.options))
            })
            .collect()
    }

    /// Each frame: gallery-dl as the shared status has it now (helperstatus.rs), taken when a
    /// newer copy is in; the window's first frame asks for one when the latest is old. No file
    /// call.
    fn follow_tool(&mut self) {
        if self.tool_seen.is_none() && self.tool_wanted == 0 {
            crate::helperstatus::opened();
        }
        let Some(status) = crate::helperstatus::latest_after(self.tool_wanted) else {
            return;
        };
        if self.tool.is_none() || self.tool_seen != Some(status.ticket) {
            self.tool = Some(status.found.gallery.clone());
            self.tool_seen = Some(status.ticket);
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
    ) -> Outcome<GalleryAdd> {
        let installed = self.install.as_ref().and_then(|s| s.lock().unwrap().take());
        if let Some(res) = installed {
            self.install = None;
            self.tool = None;
            self.tool_wanted = crate::helperstatus::refresh();
            if let Err(e) = res {
                self.error = Some(crate::i18n::fmt(
                    crate::i18n::t("{what} could not be installed: {error}"),
                    &[("what", "gallery-dl"), ("error", &e)],
                ));
            }
        }
        self.follow_tool();
        let answered = self.check.as_ref().and_then(|s| s.lock().unwrap().take());
        if let Some(res) = answered {
            self.check = None;
            match res {
                Ok(ok) => self.checked = Some((self.page.trim().to_owned(), ok)),
                Err(e) => self.error = Some(e),
            }
        }
        self.sync_social();
        let out = if crate::app::phone::active(ctx) {
            self.phone_page(ctx, rt)
        } else {
            window(
                ctx,
                "gallery-page",
                // i18n: window title: download an image gallery's files (gallery-dl)
                "Download a gallery",
                [
                    500.0,
                    214.0
                        + self.social_extra()
                        + crate::app::phone::phone_buttons_extra(ctx, 3),
                ],
                false,
                winui::BG(),
                |ui, o| self.body(ui, o, rt),
            )
        };
        if let Some(h) = &mut self.helpers
            && !matches!(h.show(ctx, rt), Outcome::Open)
        {
            self.helpers = None;
            self.tool = None;
            self.tool_wanted = crate::helperstatus::refresh();
            self.checked = None;
        }
        let folder = crate::dialogs::resolve_path(&self.folder);
        match crate::dialogs::ensure_folder(ctx, &mut self.asking, out, &folder) {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => {
                let Ok(page) = url::Url::parse(self.page.trim()) else {
                    return Outcome::Closed;
                };
                let limit = self.limit.trim().parse().ok().filter(|n| *n > 0);
                if self.social.is_some() {
                    let who = self
                        .social
                        .as_ref()
                        .map(|s| {
                            if s.user.is_empty() {
                                s.site.name().to_owned()
                            } else {
                                format!("{} - {}", s.site.name(), s.user)
                            }
                        })
                        .unwrap_or_default();
                    let base = folder.join(mdm_engine::naming::sanitize(&who));
                    let mut t = self.social_targets(&base).into_iter();
                    if let Some((url, f, name, options)) = t.next() {
                        return Outcome::Done(GalleryAdd {
                            page: url,
                            folder: f,
                            name,
                            limit,
                            start_now: self.start_now.unwrap_or(true),
                            options,
                            more: t.collect(),
                            context: self.context.clone(),
                        });
                    }
                    return Outcome::Closed;
                }
                let name = mdm_tools::gallery::name_of(&page);
                Outcome::Done(GalleryAdd {
                    folder: folder.join(&name),
                    name,
                    page,
                    limit,
                    start_now: self.start_now.unwrap_or(true),
                    options: Vec::new(),
                    more: Vec::new(),
                    context: self.context.clone(),
                })
            }
        }
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2, rt: &tokio::runtime::Handle) -> Outcome<()> {
        let p = ui.painter().clone();
        // None while the helpers are being looked for (`follow_tool`).
        let checking = self.tool.is_none();
        let tool = self.tool.clone().flatten();
        text(
            &p,
            o.x + 11.0,
            o.y + 21.0,
            crate::i18n::t("Page address"),
            winui::TEXT(),
        );
        winui::edit(
            ui,
            r(o, 11.0, 28.0, 478.0, 21.0),
            &mut self.page,
            true,
            false,
        );
        let page = self.page.trim().to_owned();
        let page_ok = url::Url::parse(&page).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        // The address checked as soon as gallery-dl is there, and again when it changes.
        if let Some(t) = &tool
            && page_ok
            && self.check.is_none()
            && self.checked.as_ref().is_none_or(|(p, _)| *p != page)
        {
            let slot: Slot<bool> = Arc::new(Mutex::new(None));
            let (out, tool, url, ctx) = (slot.clone(), t.clone(), page.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let res = mdm_tools::gallery::handles(&tool, &url).map_err(|e| e.to_string());
                *out.lock().unwrap() = Some(res);
                ctx.request_repaint();
            });
            self.check = Some(slot);
            self.error = None;
        }

        // The status line: gallery-dl missing or installing / checking / what it said.
        let line_y = o.y + 70.0;
        let can_install = mdm_tools::gallery::asset().is_some();
        let readable = self
            .checked
            .as_ref()
            .is_some_and(|(p, ok)| *p == page && *ok);
        let mut status_right = 489.0;
        if self.install.is_some() {
            crate::torrentdlg::spinner(ui, pos2(o.x + 18.0, line_y - 4.0), 6.0);
            let msg = crate::i18n::t("Downloading and verifying gallery-dl...");
            text(&p, o.x + 31.0, line_y, msg, winui::TEXT());
        } else if checking {
            // Not said to be missing until it is known (helperstatus.rs).
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                crate::i18n::t("Checking helpers..."),
                winui::MUTED(),
                o.x + status_right,
                "gallery-offer",
            );
        } else if tool.is_none() {
            let msg = if can_install {
                // i18n: in Download a gallery, before gallery-dl is installed
                crate::i18n::t(
                    "Galleries use gallery-dl (about 23 MB, checked against its signature).",
                )
            } else {
                // i18n: in Download a gallery, on macOS and Linux other than x86-64 (no build to install)
                crate::i18n::t(
                    "Galleries use gallery-dl: install it with your system's packages (Homebrew, pip), then choose it in Helpers.",
                )
            };
            // The Install button, as wide as its label in this language (#192), and the line
            // up to 9 px before it.
            let install_at = can_install.then(|| {
                winui::buttons_to_right(&p, 489.0, 8.0, &[("Install gallery-dl", 90.0)], 200.0)[0]
            });
            if let Some((x, _)) = install_at {
                status_right = x - 9.0;
            }
            let rc = winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                msg,
                winui::MUTED(),
                o.x + status_right,
                "gallery-offer",
            );
            winui::readable(ui, rc, "gallery-status", msg);
            if let Some((x, w)) = install_at
                && winui::button(
                    ui,
                    r(o, x, 57.0, w, 21.0),
                    // i18n: button: download and install the gallery-dl program
                    "Install gallery-dl",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked()
                && let Some(dir) = mdm_tools::tools_dir()
            {
                let slot: Slot<mdm_tools::Installed> = Arc::new(Mutex::new(None));
                let (out, ctx) = (slot.clone(), ui.ctx().clone());
                let net = crate::settings::own_net();
                rt.spawn(async move {
                    let res = mdm_tools::gallery::install_latest(&dir, &net, None).await;
                    // What failed and what to do (#816), whole on hover where it's cut.
                    *out.lock().unwrap() =
                        Some(res.map_err(|e| crate::errors::tools_and_advice(&e, "gallery-dl")));
                    ctx.request_repaint();
                });
                self.install = Some(slot);
                self.error = None;
            }
        } else if self.check.is_some() {
            crate::torrentdlg::spinner(ui, pos2(o.x + 18.0, line_y - 4.0), 6.0);
            // i18n: in Download a gallery, while gallery-dl checks the address (offline)
            let msg = crate::i18n::t("Checking the address with gallery-dl...");
            text(&p, o.x + 31.0, line_y, msg, winui::TEXT());
        } else if let Some((_, ok)) = self.checked.as_ref().filter(|(p, _)| *p == page) {
            let (msg, color) = if *ok {
                // i18n: in Download a gallery: gallery-dl can read the address
                (
                    crate::i18n::t("gallery-dl can download this gallery's files."),
                    winui::TEXT(),
                )
            } else {
                // i18n: in Download a gallery: gallery-dl has no way to read the address
                (
                    crate::i18n::t(
                        "gallery-dl can't read this address. Add it as a file instead (Add URL).",
                    ),
                    winui::ERROR(),
                )
            };
            let x = winui::note_mark(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                crate::icons::Mark::of_ink(color),
            );
            let rc = winui::fit(
                ui,
                &p,
                x,
                line_y,
                msg,
                color,
                o.x + 489.0,
                "gallery-checked",
            );
            winui::readable(ui, rc, "gallery-status", msg);
        }
        if let Some(e) = &self.error {
            let x = winui::note_mark(
                ui,
                &p,
                o.x + 11.0,
                o.y + 88.0,
                Some(crate::icons::Mark::Fail),
            );
            let rc = winui::fit(
                ui,
                &p,
                x,
                o.y + 88.0,
                e,
                winui::ERROR(),
                o.x + 489.0,
                "gallery-error",
            );
            winui::readable(ui, rc, "gallery-error", e);
        }

        // Save to, and how many files at most.
        let labels = [
            crate::i18n::t("Save to"),
            // i18n: label before the box for how many of a gallery's files to download at most
            crate::i18n::t("Files at most"),
        ];
        let widest = labels
            .iter()
            .map(|l| winui::text_width(&p, l))
            .fold(0.0, f32::max);
        let bx = (11.0 + widest + 6.0).clamp(70.0, 150.0);
        for (i, l) in labels.iter().enumerate() {
            let y = 116.0 + i as f32 * 31.0;
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + y,
                l,
                winui::TEXT(),
                o.x + bx - 5.0,
                ("gallery-label", i),
            );
        }
        winui::edit(
            ui,
            r(o, bx, 103.0, 459.0 - bx, 21.0),
            &mut self.folder,
            true,
            false,
        );
        if winui::button(
            ui,
            r(o, 467.0, 103.0, 22.0, 21.0),
            "...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            let from = self.folder.clone();
            winui::start_pick(ui.ctx(), "gallery-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        if let Some(d) = winui::picked(ui.ctx(), "gallery-folder") {
            self.folder = d.display().to_string();
        }
        self.limit.retain(|c| c.is_ascii_digit());
        winui::edit(
            ui,
            r(o, bx, 134.0, 70.0, 21.0),
            &mut self.limit,
            true,
            false,
        );
        winui::fit(
            ui,
            &p,
            o.x + bx + 78.0,
            o.y + 147.0,
            // i18n: in Download a gallery, after the "Files at most" box
            crate::i18n::t("Empty: all of them. On most sites the newest come first."),
            winui::MUTED(),
            o.x + 489.0,
            "gallery-limit-hint",
        );

        // A profile, its stories or highlights: 1-click mode buttons, and optional item filter.
        let extra = self.social_extra();
        if self.social.is_some() {
            use mdm_tools::social::Scope;
            let scopes = self.social_scopes();
            let labels: Vec<&'static str> = scopes
                .iter()
                .map(|s| match s {
                    // i18n: in Download a gallery, for a profile's page: all of the profile
                    Scope::Profile => "Full profile (posts, reels, galleries)",
                    // i18n: in Download a gallery, for a profile's page: its stories
                    Scope::Stories => "Stories",
                    // i18n: in Download a gallery, for a profile's page: its highlights
                    Scope::Highlights => "Highlights",
                })
                .collect();
            let pick_label = crate::i18n::t(
                // i18n: label before the choice of what to download of a profile
                "Download",
            );
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + 178.0,
                pick_label,
                winui::TEXT(),
                o.x + bx - 5.0,
                "gallery-pick-label",
            );
            let specs: Vec<(&str, f32)> = labels.iter().map(|&l| (l, 68.0)).collect();
            let max_w = (489.0 - bx).max(120.0);
            let placed = winui::buttons_from_left(&p, bx, 6.0, &specs, max_w);
            let active = self.scope.min(scopes.len().saturating_sub(1));
            for (i, ((x, w), &lbl)) in placed.into_iter().zip(&labels).enumerate() {
                let kind = if i == active {
                    ButtonKind::Default
                } else {
                    ButtonKind::Normal
                };
                if winui::button(ui, r(o, x, 165.0, w, 21.0), lbl, kind, false, None).clicked() {
                    self.scope = i;
                }
            }
            let chosen = scopes.get(self.scope).copied().unwrap_or(Scope::Profile);
            if chosen != Scope::Profile {
                winui::fit(
                    ui,
                    &p,
                    o.x + 11.0,
                    o.y + 209.0,
                    // i18n: label before the box naming some stories or highlights
                    crate::i18n::t("Only these"),
                    winui::TEXT(),
                    o.x + bx - 5.0,
                    "gallery-only-label",
                );
                winui::edit(
                    ui,
                    r(o, bx, 196.0, 200.0, 21.0),
                    &mut self.items,
                    true,
                    false,
                );
                winui::fit(
                    ui,
                    &p,
                    o.x + bx + 208.0,
                    o.y + 209.0,
                    // i18n: in Download a gallery, after the "Only these" box
                    crate::i18n::t("IDs or places (1, 3, 5-7). Empty: all."),
                    winui::MUTED(),
                    o.x + 489.0,
                    "gallery-only-hint",
                );
            }
        }

        // The bottom row, each button as wide as its label in this language (#192): Helpers at the
        // left, as wide as the room before Download Now allows.
        let [now_at, later_at, cancel_at] = winui::buttons_to_right(
            &p,
            489.0,
            8.0,
            &[("Download Now", 105.0), ("Later", 73.0), ("Cancel", 73.0)],
            160.0,
        )[..] else {
            unreachable!("three buttons")
        };
        let helpers_at = winui::buttons_from_left(
            &p,
            11.0,
            8.0,
            &[("Helpers...", 90.0)],
            now_at.0 - 8.0 - 11.0,
        )[0];
        // A phone: big buttons across the window, Download Now first.
        let by = 182.0 + extra;
        let [now_r, later_r, cancel_r, helpers_r] = if crate::app::phone::active(ui.ctx()) {
            let (b, _) = crate::app::phone::button_rects(o, by, 500.0, 4, true);
            [b[0], b[1], b[2], b[3]]
        } else {
            [
                r(o, now_at.0, by, now_at.1, 21.0),
                r(o, later_at.0, by, later_at.1, 21.0),
                r(o, cancel_at.0, by, cancel_at.1, 21.0),
                r(o, helpers_at.0, by, helpers_at.1, 21.0),
            ]
        };
        if winui::button(ui, helpers_r, "Helpers...", ButtonKind::Normal, false, None).clicked()
            && self.helpers.is_none()
        {
            self.helpers = Some(crate::helpers::Programs::new());
        }
        let ready = readable && self.install.is_none() && self.check.is_none();
        let kind = |default: bool| match (ready, default) {
            (false, _) => ButtonKind::Disabled,
            (true, true) => ButtonKind::Default,
            (true, false) => ButtonKind::Normal,
        };
        let now = winui::button(ui, now_r, "Download Now", kind(true), false, None).clicked()
            || (ready && winui::enter_pressed(ui));
        let later = winui::button(ui, later_r, "Later", kind(false), false, None).clicked();
        let cancel =
            winui::button(ui, cancel_r, "Cancel", ButtonKind::Normal, false, None).clicked();
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        if ready && (now || later) {
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        Outcome::Open
    }
}
