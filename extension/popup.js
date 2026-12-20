// The toolbar button's popup: whether the browser reaches Mister Download Manager (and, when it
// doesn't, a link to the help page's section for why), then three tabs (#1496): Downloads (MDM's
// newest downloads, popup-downloads.js), This page (the media the tab loaded, #38, each to
// download; its images to Link grabber, #1781; leaving its site to the browser, #404) and Settings (pausing capture, the browser's
// proxy, the video button in full screen, where downloads go, #157; MDM's Options). background.js
// does the work; popup-ui.js has the shared pieces.
const ext = globalThis.browser ?? globalThis.chrome;
const HELP = "https://misterdownloadmanager.com/help/browser-help.html";
// The creator's GitHub Sponsors page (the app's Help → Support MDM): a plain link, in a new tab.
const SPONSORS = "https://github.com/sponsors/anefzaoui";
const t = (key, ...subs) => ext.i18n.getMessage(key, subs) || key;
const $ = (id) => document.getElementById(id);
const ask = (m) => ext.runtime.sendMessage(m).catch(() => ({ ok: false }));
const lang = ext.i18n.getUILanguage();
const query = new URLSearchParams(location.search);
// The tab whose video's qualities This page shows (#1735), once asked for them.
let videoTab = null;
let videoAsked = false;

document.documentElement.lang = lang;
document.documentElement.dir = t("@@bidi_dir") === "rtl" ? "rtl" : "ltr";
for (const el of document.querySelectorAll("[data-i18n]")) el.textContent = t(el.dataset.i18n);
for (const el of document.querySelectorAll("[data-i18n-placeholder]")) el.placeholder = t(el.dataset.i18nPlaceholder);
for (const el of document.querySelectorAll("[data-i18n-label]")) {
  el.setAttribute("aria-label", t(el.dataset.i18nLabel));
  if (el.tagName === "BUTTON") el.title = t(el.dataset.i18nLabel);
}
for (const el of document.querySelectorAll("[data-icon]")) el.prepend(icon(el.dataset.icon));
$("help").href = HELP;
$("support").href = SPONSORS;

// ---- its size --------------------------------------------------------------------------------

// 400 pixels wide by default (popup.css), down to the 360 or so Firefox gives a popup in its
// overflow menu, which an add-on can't tell (it then fills that width), and up to the 800 a
// browser allows. `?w=` sets it for the pictures.
if (/^\d{3}$/.test(query.get("w") || "")) {
  document.documentElement.style.setProperty("--popup-w", `${Math.min(800, Math.max(320, Number(query.get("w"))))}px`);
}
const firefox = typeof globalThis.browser === "object" && Boolean(ext.runtime.getBrowserInfo);
function fitPanel() {
  // Only where the popup's width isn't ours to choose: Firefox's fixed-width panel.
  const narrow = firefox && window.innerWidth > 0 && window.innerWidth < document.body.offsetWidth - 2;
  document.documentElement.classList.toggle("fit", narrow);
}
if (firefox) {
  window.addEventListener("resize", fitPanel);
  requestAnimationFrame(fitPanel);
}

// ---- a copy loaded by hand ---------------------------------------------------------------------

// Says so, with the store's link for this browser (#1613, popup-ui.js installNote). Safari has no
// management.getSelf, and its extension comes only inside the app: nothing there.
async function showInstall() {
  const safari = Boolean(ext.runtime.getManifest?.().browser_specific_settings?.safari);
  const self = safari || !ext.management?.getSelf ? null : await ext.management.getSelf().catch(() => null);
  const note = installNote(self, firefox);
  $("by-hand").hidden = !note;
  if (!note) return;
  $("by-hand-text").textContent = note.text;
  $("by-hand-store").textContent = note.link;
  $("by-hand-store").href = note.href;
}
showInstall();

// ---- access to web sites ---------------------------------------------------------------------

// Firefox before 127 grants a Manifest V3 add-on's host permissions only when the user allows
// them after the install (127 and later ask at the install), and any browser lets the user limit
// them: without them the add-on reads no page, cookie or download of those sites, and their
// downloads stay with the browser. The note says so, with the button that asks for them. The
// request goes out in the click itself (Firefox refuses it after an await). Safari asks site by
// site in its own settings: nothing here.
const ALL_SITES = { origins: ["<all_urls>"] };
async function showAccess() {
  const safari = Boolean(ext.runtime.getManifest?.().browser_specific_settings?.safari);
  const has = safari || !ext.permissions?.contains ? true : await ext.permissions.contains(ALL_SITES).catch(() => true);
  $("access").hidden = Boolean(has);
}
$("access-allow").addEventListener("click", () => {
  let asked;
  try {
    asked = ext.permissions.request(ALL_SITES);
  } catch {
    asked = Promise.resolve(false);
  }
  Promise.resolve(asked)
    .catch(() => false)
    .then(() => showAccess());
  // Firefox shows its permission prompt only once the add-on's popup has closed (seen in ESR 115
  // on Windows 7: the button seemed to do nothing until the popup went away). So the popup closes
  // itself right after asking; the prompt comes up at once. Not when the page is a tab (the tests
  // open it so), nor where the browser has no such list of views.
  const popups = ext.extension?.getViews?.({ type: "popup" }) ?? [];
  if (popups.includes(window)) window.close();
});
if (ext.permissions && ext.permissions.onAdded) {
  ext.permissions.onAdded.addListener(showAccess);
  ext.permissions.onRemoved.addListener(showAccess);
}
showAccess();

// ---- tabs ------------------------------------------------------------------------------------

const TABS = ["downloads", "page", "settings"];
function selectTab(name, focus = false) {
  for (const n of TABS) {
    const on = n === name;
    const tab = $(`tab-${n}`);
    tab.setAttribute("aria-selected", String(on));
    tab.tabIndex = on ? 0 : -1;
    $(`panel-${n}`).hidden = !on;
    if (on && focus) tab.focus();
  }
  document.body.dataset.tab = name;
  // This page opened: its video's qualities, looked up now (#1735).
  if (name === "page") showQualities();
}
const tabs = () => TABS.map((n) => $(`tab-${n}`));
roving(document.querySelector(".tabs"), tabs, { axis: "x", onMove: (el) => selectTab(el.id.slice(4)) });
for (const tab of tabs()) tab.addEventListener("click", () => selectTab(tab.id.slice(4)));
// The first tab: Downloads; This page when the popup is opened for a page in a tab of its own
// (`?page=`, the tests); `?tab=` for the pictures.
const firstTab = TABS.includes(query.get("tab")) ? query.get("tab") : query.has("page") ? "page" : "downloads";
selectTab(firstTab);
Downloads.start();

// The tab it is about: the window's active tab; with `?page=ADDRESS` (this page opened in a tab of
// its own, for the tests and the pictures), the tab showing that address.
async function currentTab() {
  const page = query.get("page");
  if (page) return (await ext.tabs.query({}).catch(() => [])).find((x) => x.url === page) || null;
  const [tab] = await ext.tabs.query({ active: true, currentWindow: true }).catch(() => []);
  return tab || null;
}

// ---- the header: connected, to which MDM -----------------------------------------------------

async function show() {
  const s = await ask({ type: "state" });
  const box = $("status");
  const text = $("status-text");
  box.classList.remove("ok", "bad", "warn");
  let problem = "";
  if (s.connected && s.why === "update-app") {
    box.classList.add("warn");
    text.textContent = t("popup_conn_update");
    problem = t("status_update_app");
  } else if (s.connected && s.remote) {
    box.classList.add(s.paused ? "warn" : "ok");
    let host = s.remote;
    try {
      host = new URL(s.remote).host;
    } catch {
      // As given.
    }
    text.textContent = s.paused ? t("popup_conn_paused") : t("popup_conn_remote", host);
    box.title = s.paused ? t("status_paused") : t("status_remote", s.remote);
  } else if (s.connected) {
    box.classList.add(s.paused ? "warn" : "ok");
    text.textContent = s.paused ? t("popup_conn_paused") : s.app ? t("popup_conn", s.app) : t("popup_conn_plain");
    box.title = s.paused ? t("status_paused") : s.app ? t("status_connected_version", s.app) : t("status_connected");
  } else {
    box.classList.add("bad");
    text.textContent = t("popup_conn_off");
    problem = t(`status_${(s.why || "not_installed").replace(/-/g, "_")}`);
  }
  $("problem").hidden = !problem;
  $("problem-text").textContent = problem;
  const fix = $("fix");
  fix.hidden = s.connected && s.why !== "update-app";
  fix.href = `${HELP}#${s.why || "not-installed"}`;
  $("take").checked = !s.paused;
  showDeclined(s.connected && s.declined);
  $("take").disabled = !s.connected;
  $("open").disabled = $("options").disabled = $("gear").disabled = !s.connected || Boolean(s.remote);
  $("version").textContent = s.version ? `v${s.version}` : "";
  // Send downloads to: this computer, or another MDM (#157).
  const remotes = Array.isArray(s.remotes) ? s.remotes : [];
  renderRemotes(remotes, s.remote);
  $("to-here").checked = !s.remote && $("remote-form").hidden;
  $("to-remote").checked = (remotes.length === 0 ? Boolean(s.remote) : false) || !$("remote-form").hidden;
  const tab = await currentTab();
  let site = "";
  try {
    const u = new URL(tab && tab.url);
    if (/^https?:$/.test(u.protocol)) site = u.hostname;
  } catch {
    // Not a web page (the browser's own): nothing to leave.
  }
  $("page-none").hidden = Boolean(site);
  await showSitePause(site, s.connected && !s.paused);
  await showExcluded(site, s.connected);
  if (site) await showMedia(tab, s.connected);
  showImages(site ? tab : null, s.connected);
  videoTab = site && s.connected && !s.remote ? tab : null;
  if (document.body.dataset.tab === "page") showQualities();
}

// "Pause on <site>" (#2741), a switch at the top: on, the site's downloads stay with the browser
// until it goes off again or the browser closes; taken at once, no reload. A subdomain of a
// paused site shows its site's pause. Not shown while the whole browser is paused (Settings).
async function showSitePause(site, shown) {
  const row = $("site-pause-row");
  const sw = $("site-pause");
  row.hidden = !site || !shown;
  if (row.hidden) return;
  const said = (r) => {
    const name = (r && r.site) || site;
    $("site-pause-label").textContent = t("popup_site_pause", name);
    row.title = t("popup_site_pause", name);
    sw.checked = Boolean(r && r.paused);
    row.classList.toggle("on", sw.checked);
  };
  said(await ask({ type: "site-paused", host: site }));
  sw.onchange = async () => {
    sw.disabled = true;
    await ask({ type: "pause-site", host: site, paused: sw.checked });
    said(await ask({ type: "site-paused", host: site }));
    sw.disabled = false;
  };
}

// ---- This page --------------------------------------------------------------------------------

// "Never take downloads from <site>" (#404), a switch: on, the site's downloads stay with the
// browser (Options → File types → excluded sites), and it says so below; off again takes the
// site back off the list. A site excluded by a pattern of Options' own (`*.example.com`) is
// shown on, and can't be switched off here: Options holds it.
async function showExcluded(site, connected) {
  const box = $("site-box");
  const sw = $("exclude");
  box.hidden = !site || !connected;
  if (box.hidden) return;
  const listed = await ask({ type: "site-excluded", host: site });
  const label = t("popup_exclude_site", site);
  $("exclude-label").textContent = label;
  $("exclude-row").title = label;
  $("excluded-text").textContent = t("popup_excluded", site);
  const said = (excluded, own) => {
    sw.checked = excluded;
    sw.disabled = excluded && !own;
    $("excluded").hidden = !excluded;
    $("exclude-note").hidden = !(excluded && !own);
    $("exclude-note").textContent = excluded && !own ? t("popup_exclude_by_rule") : "";
  };
  said(Boolean(listed.excluded), Boolean(listed.undo));
  sw.onchange = async () => {
    const on = sw.checked;
    sw.disabled = true;
    const r = await ask({ type: on ? "exclude-site" : "include-site", host: site });
    sw.disabled = false;
    said(r.ok ? on : !on, true);
  };
}

// The last download left to the browser by MDM's Options, and which one (#208); a later one
// taken clears it (background.js noteLeft). A reason this version can't name says no more.
function showDeclined(d) {
  const box = $("declined");
  box.hidden = !(d && d.why);
  if (box.hidden) return;
  const what = d.name ? t("popup_declined", d.name) : t("popup_declined_unnamed");
  const key = `declined_${String(d.why).replace(/-/g, "_")}`;
  const why = t(key);
  $("declined-what").textContent = what;
  $("declined-what").title = what;
  $("declined-why").textContent = why === key ? "" : why;
}

// ---- the tab's video's qualities (#1735, #1747) ------------------------------------------------
// The video button's menu, here: the page's video.js makes every line, chip and word (one list in
// two places), and a pick here is the menu's (the button over the video shows what came of it).
// Looked up once This page is opened, as the button's arrow would: never just for opening the
// popup. A page with no video, or none worth a button, shows nothing.

// The tab's answer: its video's lines (video.js popupMenu), or null (no video, no script there).
async function askVideo(m) {
  if (!videoTab) return null;
  try {
    const r = await ext.tabs.sendMessage(videoTab.id, { type: "popup-video", ...m });
    return r && typeof r === "object" ? r : null;
  } catch {
    return null;
  }
}

async function showQualities() {
  if (!videoTab || videoAsked) return;
  videoAsked = true;
  let r = await askVideo({ look: true });
  renderQualities(r);
  for (let i = 0; r && r.state === "pending" && i < 4; i += 1) {
    r = await askVideo({ wait: true });
    renderQualities(r);
  }
}

// A chip or a line chosen: done in the page, then shown as it is now.
async function videoAct(act) {
  for (const b of $("vq").querySelectorAll("button")) b.disabled = true;
  const r = await askVideo({ act });
  renderQualities(r);
  return r;
}

function textEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.textContent = text || "";
  return e;
}

function renderQualities(r) {
  const box = $("vq");
  box.hidden = !r;
  if (!r) return;
  $("vq-name").textContent = r.title || "";
  $("vq-name").title = r.title || "";
  $("vq-sub").textContent = r.sub || "";
  // The filters' chips: one row per part (what it lists, its file type, its codec), text only.
  const fl = $("vq-filters");
  fl.replaceChildren();
  for (const g of Array.isArray(r.filters) ? r.filters : []) {
    const row = textEl("div", "chips vq-chips");
    row.setAttribute("role", "radiogroup");
    row.setAttribute("aria-label", g.label || "");
    if (g.named) row.append(textEl("span", "vq-fl", g.label));
    for (const c of Array.isArray(g.chips) ? g.chips : []) {
      const b = textEl("button", "chip", c.words);
      b.type = "button";
      b.setAttribute("role", "radio");
      b.setAttribute("aria-checked", String(Boolean(c.on)));
      b.dataset.filter = g.dim;
      b.dataset.value = c.value;
      b.onclick = () => videoAct({ filter: g.dim, value: c.value });
      row.append(b);
    }
    fl.append(row);
  }
  fl.hidden = !fl.childElementCount;
  // "Download best", then each kind's caption and its lines: number, name, its words, its size.
  const ul = $("vq-list");
  ul.replaceChildren();
  const line = (cls, act, parts, tip) => {
    const li = document.createElement("li");
    li.className = cls;
    const b = document.createElement("button");
    b.type = "button";
    b.className = "vq-row";
    if (tip) b.title = tip;
    b.append(...parts);
    b.onclick = () => videoAct(act);
    if (act.choice !== undefined) b.dataset.choice = String(act.choice);
    li.append(b);
    ul.append(li);
    return b;
  };
  if ((r.state === "ready" || r.state === "file") && r.top) {
    const act = r.state === "ready" && r.top.choice >= 0 ? { choice: r.top.choice, token: r.token } : { best: true };
    line("vq-top", act, [textEl("span", "vq-lead", r.lead), textEl("span", "vq-f", r.top.words), textEl("span", "vq-z", r.top.size)], r.top.tip);
  } else if (r.state === "none") {
    line("vq-top", { best: true }, [textEl("span", "vq-lead", t("video_download"))]);
  }
  for (const s of r.state === "ready" && Array.isArray(r.sections) ? r.sections : []) {
    const cap = textEl("li", "vq-cap", s.words);
    cap.dataset.kind = s.kind;
    ul.append(cap);
    for (const q of Array.isArray(s.rows) ? s.rows : []) {
      const f = textEl("span", "vq-f", q.f);
      if (q.best) f.append(textEl("span", "vq-best", r.best));
      line("vq-line", { choice: q.choice, token: r.token }, [textEl("span", "vq-n", String(q.n)), textEl("span", "vq-q", q.q), f, textEl("span", "vq-z", q.size)], q.tip);
    }
  }
  // What it is doing or came to: looking, the look-up's words, the pick's (as the button says it).
  const said = $("vq-said");
  const words = r.status && r.status.text ? r.status.text : r.state === "pending" || r.state === "say" ? r.text : "";
  said.textContent = [words, r.state === "say" ? r.detail : "", r.notice && r.notice.text].filter(Boolean).join(" · ");
  said.hidden = !said.textContent;
  said.classList.toggle("bad", Boolean(r.status && r.status.state === "err"));
}

// ---- the media the tab loaded ------------------------------------------------------------------

const TYPES = {
  "video/mp4": "MP4",
  "audio/mp4": "M4A",
  "audio/mpeg": "MP3",
  "video/webm": "WEBM",
  "audio/webm": "WEBM",
  "audio/ogg": "OGG",
  "video/ogg": "OGV",
  "video/quicktime": "MOV",
  "video/x-matroska": "MKV",
  "audio/flac": "FLAC",
  "audio/wav": "WAV",
};

// Its type as a short tag: HLS, DASH, else its file's extension as it will be saved (a script's
// answer: its type's, #800), else its type's.
function tagOf(m) {
  if (m.kind === "hls") return "HLS";
  if (m.kind === "dash") return "DASH";
  const ext = typeof m.name === "string" ? m.ext : (/\.([a-z0-9]{2,4})$/i.exec(m.url.split(/[?#]/)[0]) || [])[1];
  return (ext || TYPES[m.mime] || (m.kind === "audio" ? "AUDIO" : m.kind === "sub" ? "SUB" : "VIDEO")).toUpperCase();
}

// Its name: a file's as it will be saved (#800), else the address's last part, readable.
function nameOf(m) {
  if (typeof m.name === "string" && m.name) return m.name;
  const url = m.url;
  const last = url.split(/[?#]/)[0].split("/").filter(Boolean).pop() || url;
  try {
    return decodeURIComponent(last);
  } catch {
    return last;
  }
}

// What is known of it: its qualities (or picture size), length, size; "Live" for a live stream.
function metaOf(m) {
  const parts = [];
  if (m.width && m.heights.length === 1) parts.push(`${m.width}×${m.heights[0]}`);
  else if (m.heights.length) parts.push(m.heights.map((h) => `${h}p`).join(" · "));
  if (typeof m.lang === "string" && m.lang) parts.push(m.lang.toUpperCase());
  if (m.live) parts.push(t("popup_media_live"));
  else if (m.duration > 0) parts.push(clockText(m.duration));
  if (m.size > 0) parts.push(sizeText(m.size, lang));
  return parts.join(" · ");
}

function said(text, bad) {
  const p = $("media-said");
  p.hidden = !text;
  p.textContent = text;
  p.classList.toggle("bad", Boolean(bad));
}

async function showMedia(tab, connected) {
  const r = await ask({ type: "media", tab: tab.id });
  const list = (r && r.media) || [];
  const kept = Boolean(r && r.keptOff);
  $("media").hidden = false;
  // Its count on the tab, so the list is found from Downloads.
  const pill = $("tab-media");
  pill.hidden = !list.length;
  pill.textContent = list.length ? String(list.length) : "";
  // Why there's nothing to list, honestly: this copy leaves the site alone (Help says what's left
  // to do), the player streams pieces no address names, or the page hasn't loaded any yet.
  const none = $("media-none");
  none.hidden = list.length > 0 && !kept;
  none.textContent = t(kept ? "popup_media_store" : r && r.streamed ? "popup_media_streamed" : "popup_media_none");
  $("help").href = kept ? `${HELP}#store-youtube` : HELP;
  const ul = $("media-list");
  ul.replaceChildren();
  for (const m of list) {
    const li = document.createElement("li");
    li.dataset.kind = m.kind;
    const tag = document.createElement("span");
    tag.className = "tag";
    tag.textContent = tagOf(m);
    const what = document.createElement("div");
    what.className = "what";
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = nameOf(m);
    name.title = m.url;
    const meta = document.createElement("span");
    meta.className = "meta";
    meta.textContent = metaOf(m);
    what.append(name, meta);
    li.append(tag, what);
    if (m.drm) {
      // Copy-protected: listed, never sent.
      const drm = document.createElement("span");
      drm.className = "drm";
      drm.textContent = t("popup_media_protected");
      drm.title = t("video_drm");
      li.append(drm);
    } else {
      const get = document.createElement("button");
      get.type = "button";
      get.className = "btn small";
      get.textContent = t("popup_media_download");
      get.title = t("menu");
      get.disabled = !connected;
      get.onclick = async () => {
        get.disabled = true;
        const reply = await ask({ type: "media-download", tab: tab.id, url: m.url });
        said(reply.ok ? t("video_sent") : reply.why === "drm" ? `${t("video_drm")} · ${t("video_cant_save")}` : t("video_failed"), !reply.ok);
        get.disabled = false;
      };
      li.append(get);
    }
    ul.append(li);
  }
}

// This applies to files chosen in the media list, not ordinary browser downloads or streams.
const mediaTitleName = $("media-title-name");
ext.storage.local.get({ mediaTitleName: false })
  .then((v) => (mediaTitleName.checked = Boolean(v.mediaTitleName)))
  .catch(() => {});
// The list's names follow it at once.
mediaTitleName.addEventListener("change", () =>
  ext.storage.local.set({ mediaTitleName: mediaTitleName.checked }).then(show, () => {}));

// ---- the page's images (#1781) ------------------------------------------------------------------

// Looked for only when "Find images" is clicked (background.js pageImages): the page's pictures at
// the largest size it lists. The filters keep those at least as wide and as high as typed (one
// whose size the page doesn't give is kept, and counted apart) and of the types left on; "Send to
// Link grabber" hands the kept ones to the app, where the user ticks which to download.
const IMAGE_ORDER = ["JPEG", "PNG", "WEBP", "GIF", "AVIF", "SVG", "BMP", "TIFF", "ICO", "HEIC", "JXL", "other"];
const images = { tab: null, connected: false, found: null, off: new Set() };

function imagesSaid(text, bad) {
  const p = $("images-said");
  p.hidden = !text;
  p.textContent = text || "";
  p.classList.toggle("bad", Boolean(bad));
}

// The smallest width or height typed: whole pixels, else 0 (none).
function minOf(id) {
  const n = Math.floor(Number($(id).value));
  return Number.isFinite(n) && n > 0 ? n : 0;
}

// The pictures found that the filters keep: not of a type switched off, and as big as asked
// where their size is known.
function imagesKept(found, off, w, h) {
  return found.filter((i) => !off.has(i.type) && (!i.w || i.w >= w) && (!i.h || i.h >= h));
}

// A button per type found (JPEG, PNG, ...; Other last), pressed while its pictures are kept.
function imageChips() {
  const box = $("images-types");
  box.replaceChildren();
  const counts = new Map();
  for (const i of images.found || []) counts.set(i.type, (counts.get(i.type) || 0) + 1);
  for (const type of IMAGE_ORDER.filter((x) => counts.has(x))) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "chip";
    chip.dataset.type = type;
    const name = document.createElement("span");
    name.textContent = type === "other" ? t("popup_images_other") : type;
    const n = document.createElement("span");
    n.className = "n";
    n.textContent = String(counts.get(type));
    chip.append(name, n);
    chip.addEventListener("click", () => {
      if (images.off.has(type)) images.off.delete(type);
      else images.off.add(type);
      renderImages();
    });
    box.append(chip);
  }
}

function renderImages() {
  const found = images.found || [];
  $("images-filters").hidden = $("images-send").hidden = !found.length;
  if (!found.length) return;
  const w = minOf("images-w");
  const h = minOf("images-h");
  const kept = imagesKept(found, images.off, w, h);
  for (const chip of $("images-types").children) chip.setAttribute("aria-pressed", String(!images.off.has(chip.dataset.type)));
  $("images-count").textContent = t("popup_images_count", String(kept.length), String(found.length));
  const unsized = w || h ? kept.filter((i) => (w && !i.w) || (h && !i.h)).length : 0;
  $("images-unsized").hidden = !unsized;
  $("images-unsized").textContent = unsized ? t("popup_images_unsized", String(unsized)) : "";
  $("images-send").disabled = !kept.length || !images.connected;
}

// The tab the popup is about (none: not a web page). Its pictures found on another page are
// forgotten: found again when asked.
function showImages(tab, connected) {
  $("images").hidden = !tab;
  images.connected = Boolean(connected);
  if (!tab) return;
  if (images.tab && (images.tab.id !== tab.id || images.tab.url !== tab.url)) {
    images.found = null;
    imagesSaid("");
  }
  images.tab = tab;
  renderImages();
}

$("images-find").addEventListener("click", async () => {
  const tab = images.tab;
  if (!tab) return;
  const find = $("images-find");
  find.disabled = true;
  imagesSaid("");
  const r = await ask({ type: "images", tab: tab.id });
  find.disabled = false;
  images.found = r && Array.isArray(r.images) ? r.images : [];
  images.off.clear();
  imageChips();
  renderImages();
  if (!r || !r.readable) imagesSaid(t("popup_images_unreadable"), true);
  else if (!images.found.length) imagesSaid(t("popup_images_none"));
});
for (const id of ["images-w", "images-h"]) $(id).addEventListener("input", renderImages);
$("images-send").addEventListener("click", async () => {
  const send = $("images-send");
  const kept = imagesKept(images.found || [], images.off, minOf("images-w"), minOf("images-h"));
  if (!kept.length || !images.tab) return;
  send.disabled = true;
  const r = await ask({ type: "images-send", tab: images.tab.id, links: kept.map((i) => i.url) });
  renderImages();
  if (r.ok) {
    imagesSaid(t("popup_images_sent"));
    return;
  }
  // Why, as the header says it (the help page's section opened beside, as the menu's does).
  const key = `status_${String(r.why || "host_failed").replace(/-/g, "_")}`;
  const why = t(key);
  imagesSaid(why === key ? t("status_host_failed") : why, true);
});

// ---- Settings ---------------------------------------------------------------------------------

// Hide the download button over videos while the page is in full screen (#670), on as installed.
const hideFullscreen = $("video-hide-fullscreen");
$("video-hide-fullscreen-row").title = t("popup_video_hide_fullscreen_title");
ext.storage.local.get({ hideVideoFullscreen: true })
  .then((v) => (hideFullscreen.checked = Boolean(v.hideVideoFullscreen)))
  .catch(() => {});
hideFullscreen.addEventListener("change", () =>
  ext.storage.local.set({ hideVideoFullscreen: hideFullscreen.checked }).catch(() => {}));
// Over YouTube's miniplayer (#2652): off by default; its pages already open follow at once.
const overMiniplayer = $("video-miniplayer");
ext.storage.local.get({ videoMiniplayer: false })
  .then((v) => (overMiniplayer.checked = Boolean(v.videoMiniplayer)))
  .catch(() => {});
overMiniplayer.addEventListener("change", () =>
  ext.storage.local.set({ videoMiniplayer: overMiniplayer.checked }).catch(() => {}));

// #1735: the video button back in its corner and its menu listing everything, on every site
// (video.js keeps both per site; its pages already open follow at once).
$("video-reset").addEventListener("click", () =>
  ext.storage.local.remove(["positions", "videoFilters"])
    .then(() => sayBriefly(t("popup_video_reset_done"), "ok"), () => {}));

// #42: reading the browser's proxy (a VPN or proxy extension's) is an opt-in, this switch, off as
// installed. Firefox: the optional "proxy" permission, asked for on it. Chromium can't make that
// permission optional, so the extension has it from the install, and the switch is a setting of
// its own (`proxyOn`, which background.js reads before each download).
const PROXY = { permissions: ["proxy"] };
const manifest = ext.runtime.getManifest();
if (!(manifest.optional_permissions || []).includes("proxy") && (manifest.permissions || []).includes("proxy")) {
  const row = $("proxy-row");
  const box = $("proxy");
  row.hidden = false;
  row.title = t("popup_proxy_title_chromium");
  ext.storage.local
    .get({ proxyOn: false })
    .then((v) => (box.checked = Boolean(v.proxyOn)))
    .catch(() => {});
  box.addEventListener("change", () => ext.storage.local.set({ proxyOn: box.checked }).catch(() => {}));
}
if ((manifest.optional_permissions || []).includes("proxy")) {
  const row = $("proxy-row");
  const box = $("proxy");
  row.hidden = false;
  row.title = t("popup_proxy_title");
  const sync = () =>
    ext.permissions
      .contains(PROXY)
      .catch(() => false)
      .then((on) => (box.checked = Boolean(on)));
  sync();
  box.addEventListener("change", () => {
    // Asked for in the click itself (the browser allows it from a user's action only): nothing
    // awaited before it. Refused, or taken back: the switch shows what the browser says.
    const asked = box.checked ? ext.permissions.request(PROXY) : ext.permissions.remove(PROXY);
    asked.catch(() => false).then(sync);
  });
}

$("take").addEventListener("change", async (e) => {
  await ask({ type: "pause", paused: !e.target.checked });
  show();
});
$("open").addEventListener("click", async () => {
  await ask({ type: "open-app" });
  window.close();
});
// Options in MDM: the Settings tab's button, and the header's gear.
for (const id of ["options", "gear"]) {
  $(id).addEventListener("click", async () => {
    await ask({ type: "open-options" });
    window.close();
  });
}

function renderRemotes(remotes, activeUrl) {
  const list = $("remotes-list");
  if (!list) return;
  list.textContent = "";
  for (const url of remotes) {
    const row = document.createElement("div");
    row.className = "remote-item";

    const label = document.createElement("label");
    label.className = "choice";

    const radio = document.createElement("input");
    radio.type = "radio";
    radio.name = "to";
    radio.checked = url === activeUrl && $("remote-form").hidden;
    radio.addEventListener("change", async () => {
      $("remote-form").hidden = true;
      await ask({ type: "remote-select", url });
      show();
      Downloads.ask();
    });

    const span = document.createElement("span");
    try {
      span.textContent = new URL(url).host;
    } catch {
      span.textContent = url;
    }
    span.title = url;
    span.dir = "ltr";

    label.append(radio, span);

    const forget = document.createElement("button");
    forget.type = "button";
    forget.className = "icon-btn small remote-forget";
    forget.append(icon("close", 14));
    const forgetTitle = t("popup_remote_forget");
    forget.title = forgetTitle;
    forget.setAttribute("aria-label", `${forgetTitle}: ${span.textContent}`);
    forget.addEventListener("click", async (e) => {
      e.stopPropagation();
      await ask({ type: "remote-forget", url });
      show();
      Downloads.ask();
    });

    row.append(label, forget);
    list.append(row);
  }
}

// Send downloads to (#157): another MDM is paired here with its address and a code it shows.
const openRemoteForm = () => {
  $("remote-form").hidden = false;
  $("remote-url").focus();
};
$("to-remote").addEventListener("change", openRemoteForm);
$("to-remote").addEventListener("click", openRemoteForm);
$("to-here").addEventListener("change", async () => {
  $("remote-form").hidden = true;
  await ask({ type: "remote-off" });
  show();
  Downloads.ask();
});
$("remote-open").addEventListener("click", () => {
  try {
    const u = new URL($("remote-url").value.trim());
    if (u.protocol === "https:") ext.tabs.create({ url: u.origin + "/" });
  } catch {
    $("remote-said").textContent = t("remote_address");
    $("remote-said").hidden = false;
  }
});
$("remote-pair").addEventListener("click", async () => {
  const said = $("remote-said");
  said.hidden = true;
  const r = await ask({ type: "remote-pair", url: $("remote-url").value, code: $("remote-code").value });
  if (r.ok) {
    $("remote-form").hidden = true;
    $("remote-code").value = "";
    show();
    Downloads.ask();
    return;
  }
  said.textContent = t(`remote_${String(r.why || "failed").replace(/-/g, "_")}`);
  said.hidden = false;
});

show();

// ---- the smart panel: social profiles, playlists, videos, detected streams, the batch ----------

const Smart = globalThis.MdmSmart;
const smartStore = ext.storage.session || ext.storage.local;
let smartTab = null;
let smartInfo = null;
let smartQueue = [];

function smartSay(key, bad = false) {
  const el = $("smart-said");
  el.textContent = t(key);
  el.classList.toggle("bad", bad);
  el.hidden = false;
}

async function smartSaveQueue() {
  await smartStore.set({ smartQueue }).catch(() => {});
}

function smartHost(url) {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

function smartQueueAdd(url, title, kind) {
  if (!/^https?:\/\//i.test(url || "")) return false;
  if (smartQueue.some((x) => x.url === url)) return false;
  smartQueue.push({ url, title: title || smartHost(url), kind: kind || "page" });
  smartSaveQueue();
  smartDrawQueue();
  return true;
}

function smartDrawQueue() {
  const list = $("smart-batch-list");
  list.textContent = "";
  for (const it of smartQueue) {
    const li = document.createElement("li");
    li.className = "smart-item";
    const tag = document.createElement("span");
    tag.className = "smart-tag";
    tag.textContent = it.kind === "social" ? t("popup_smart_social").split(" ")[0] : it.kind === "playlist" ? "Playlist" : it.kind === "stream" ? "Stream" : it.kind === "video" ? "Video" : smartHost(it.url);
    const name = document.createElement("span");
    name.className = "smart-item-name";
    name.dir = "auto";
    name.textContent = it.title || it.url;
    name.title = it.url;
    const rm = document.createElement("button");
    rm.type = "button";
    rm.className = "icon-btn smart-rm";
    rm.textContent = "×";
    rm.setAttribute("aria-label", `${t("popup_smart_remove")}: ${it.title || it.url}`);
    rm.addEventListener("click", () => {
      smartQueue = smartQueue.filter((x) => x.url !== it.url);
      smartSaveQueue();
      smartDrawQueue();
    });
    li.append(tag, name, rm);
    list.append(li);
  }
  const n = smartQueue.length;
  $("smart-batch").classList.toggle("is-empty", !n);
  $("smart-batch-count").textContent = n ? String(n) : "";
  $("smart-batch-count").hidden = !n;
  $("smart-batch-empty").hidden = Boolean(n);
  $("smart-batch-opts").hidden = !n;
  $("smart-batch-actions").hidden = !n;
  smartUpdateBatchSummary();
}

function smartUpdateSummary() {
  const el = $("smart-summary");
  if (!el || !smartInfo || !smartInfo.smart) return;
  const c = smartInfo.smart;
  const parts = [];
  if (c.kind === "social") {
    const lim = $("smart-limit").value.trim();
    if (lim) parts.push(`≤ ${lim}`);
  } else {
    const qSel = $("smart-quality");
    const fSel = $("smart-format");
    if (qSel && qSel.selectedOptions[0]) parts.push(qSel.selectedOptions[0].textContent.trim());
    if (fSel && fSel.selectedOptions[0]) parts.push(fSel.selectedOptions[0].textContent.trim());
    if (c.kind === "playlist") {
      const rng = $("smart-range").value.trim();
      if (rng) parts.push(`#${rng}`);
      if ($("smart-numbered").checked) parts.push("01-Title");
    }
  }
  const sub = $("smart-subfolder").value.trim();
  if (sub) parts.push(`/${sub}`);
  el.textContent = parts.join(" · ");
}

function smartUpdateBatchSummary() {
  const el = $("smart-batch-summary");
  if (!el) return;
  const parts = [];
  const qSel = $("smart-batch-quality");
  const fSel = $("smart-batch-format");
  if (qSel && qSel.selectedOptions[0]) parts.push(qSel.selectedOptions[0].textContent.trim());
  if (fSel && fSel.selectedOptions[0]) parts.push(fSel.selectedOptions[0].textContent.trim());
  const sub = $("smart-batch-subfolder").value.trim();
  if (sub) parts.push(`/${sub}`);
  el.textContent = parts.join(" · ");
}

function smartModes(c) {
  const box = $("smart-modes");
  box.textContent = "";
  const label = { profile: "popup_smart_profile", stories: "popup_smart_stories", highlights: "popup_smart_highlights" };
  for (const mode of c.modes) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "smart-seg-btn";
    b.setAttribute("role", "radio");
    b.dataset.mode = mode;
    b.setAttribute("aria-checked", String(mode === c.scope));
    b.textContent = t(label[mode]);
    b.addEventListener("click", () => {
      for (const x of box.children) x.setAttribute("aria-checked", String(x === b));
      smartDest();
    });
    box.append(b);
  }
}

function smartMode() {
  const on = $("smart-modes").querySelector('[aria-checked="true"]');
  return on ? on.dataset.mode : undefined;
}

// Where a social download lands: the subfolder, else the account's folder.
function smartDest() {
  const c = smartInfo && smartInfo.smart;
  const el = $("smart-dest");
  if (!c || c.kind !== "social") {
    el.hidden = true;
    return;
  }
  const sub = $("smart-subfolder").value.trim();
  const who = c.user ? (c.user.startsWith("r/") ? c.user : `@${c.user}`) : c.site;
  el.textContent = `→ ${sub || who}${c.site === "Instagram" && smartMode() !== "profile" && !sub ? ` / ${smartMode() === "stories" ? "Stories" : "Highlights"}` : ""}`;
  el.dir = "auto";
  el.hidden = false;
}

function smartDrawStreams() {
  const media = (smartInfo && smartInfo.media) || [];
  const list = $("smart-streams-list");
  list.textContent = "";
  for (const m of media) {
    const li = document.createElement("li");
    li.className = "smart-item smart-stream";
    const tag = document.createElement("span");
    tag.className = "smart-tag";
    tag.textContent = m.kind === "hls" ? "HLS" : m.kind === "dash" ? "DASH" : (m.kind || "file").toUpperCase();
    const name = document.createElement("span");
    name.className = "smart-item-name";
    name.dir = "auto";
    const h = m.heights && m.heights.length ? ` · ${m.heights[0]}p` : "";
    name.textContent = (m.name || smartInfo.title || m.url) + h;
    name.title = m.url;
    li.append(tag, name);
    if (m.drm) {
      const d = document.createElement("span");
      d.className = "sub";
      d.textContent = t("popup_smart_drm");
      li.append(d);
    } else {
      const mk = (key, cls, fn) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = `btn ${cls}`;
        b.textContent = t(key);
        b.addEventListener("click", fn);
        return b;
      };
      const acts = document.createElement("span");
      acts.className = "smart-row-acts";
      const addB = document.createElement("button");
      addB.type = "button";
      addB.className = "btn subtle icon-plus";
      addB.textContent = "+";
      addB.title = t("popup_smart_add_batch");
      addB.setAttribute("aria-label", `${t("popup_smart_add_batch")}: ${name.textContent}`);
      addB.addEventListener("click", () => {
        if (smartQueueAdd(m.url, name.textContent, "stream")) smartSay("popup_smart_added");
      });
      acts.append(
        addB,
        mk("popup_smart_later", "subtle", async () => {
          const r = await ask({ type: "smart-media", tab: smartTab.id, url: m.url, later: true });
          smartSay(r.ok ? "popup_smart_sent" : "popup_smart_failed", !r.ok);
        }),
        mk("popup_smart_download", "tonal", async () => {
          const r = await ask({ type: "smart-media", tab: smartTab.id, url: m.url });
          smartSay(r.ok ? "popup_smart_sent" : "popup_smart_failed", !r.ok);
        }),
      );
      li.append(acts);
    }
    list.append(li);
  }
  $("smart-streams").hidden = !media.length;
}

async function smartSend(batch) {
  if (Smart.smartFolder($("smart-subfolder").value) === null || Smart.smartFolder($("smart-batch-subfolder").value) === null) {
    smartSay("popup_smart_bad_folder", true);
    return;
  }
  const r = await ask({ type: "smart-batch", tab: smartTab && smartTab.id, batch });
  smartSay(r.ok ? "popup_smart_sent" : "popup_smart_failed", !r.ok);
  return r;
}

function smartOptions(later) {
  return { quality: $("smart-quality").value, format: $("smart-format").value, subfolder: $("smart-subfolder").value, later };
}

function smartBatchFor(later) {
  const c = smartInfo.smart;
  if (c.kind === "social") return Smart.smartSocialBatch(c, { mode: smartMode(), limit: $("smart-limit").value, subfolder: $("smart-subfolder").value, later });
  if (c.kind === "playlist") {
    const range = $("smart-range").value;
    if (Smart.smartRange(range) === null) {
      smartSay("popup_smart_bad_range", true);
      return null;
    }
    return Smart.smartPlaylistBatch(c, { ...smartOptions(later), range, numbered: $("smart-numbered").checked });
  }
  return Smart.smartVideoBatch(c.url || smartInfo.url, smartOptions(later));
}

async function smartStart() {
  if (!Smart) return;
  smartTab = await currentTab();
  const saved = await smartStore.get({ smartQueue: [] }).catch(() => ({ smartQueue: [] }));
  smartQueue = Array.isArray(saved.smartQueue) ? saved.smartQueue : [];
  smartDrawQueue();
  if (!smartTab || !/^https?:/i.test(smartTab.url || "")) {
    $("smart-batch-add").disabled = true;
    return;
  }
  smartInfo = await ask({ type: "smart-context", tab: smartTab.id });
  if (!smartInfo || !smartInfo.ok) smartInfo = { url: smartTab.url, title: smartTab.title, smart: Smart.smartClassify(smartTab.url), media: [] };
  const c = smartInfo.smart || { kind: "none" };
  $("smart-session").hidden = !smartInfo.session;
  smartDrawStreams();
  await scanRun();
  if (!["social", "playlist", "video"].includes(c.kind)) return;
  $("smart").hidden = false;
  const title = $("smart-title");
  const sub = $("smart-sub");
  const badge = $("smart-kind");
  if (c.kind === "social") {
    title.textContent = c.user ? (c.user.startsWith("r/") || c.site === "Reddit" ? c.user : `@${c.user}`) : c.site;
    sub.textContent = `${c.site} · ${smartHost(c.url)}`;
    badge.textContent = t("popup_smart_social");
    $("smart-avatar").textContent = (c.user || c.site).replace(/^r\//, "").slice(0, 1).toUpperCase();
    smartModes(c);
    $("smart-modes").hidden = c.modes.length < 2;
    $("smart-limit-row").hidden = false;
    $("smart-add").hidden = true;
    $("smart-now").textContent = t("popup_smart_now");
  } else if (c.kind === "playlist") {
    title.textContent = smartInfo.title || c.list;
    sub.textContent = c.inVideo ? t("popup_smart_in_playlist") : `YouTube · ${c.list}`;
    badge.textContent = "Playlist";
    $("smart-avatar").textContent = "≡";
    $("smart-quality-row").hidden = false;
    $("smart-playlist-row").hidden = false;
    $("smart-now").textContent = t("popup_smart_playlist_dl");
  } else {
    title.textContent = smartInfo.title || smartHost(c.url);
    sub.textContent = `${c.site} · ${smartHost(c.url)}`;
    badge.textContent = t("popup_smart_video");
    $("smart-avatar").textContent = "▶";
    $("smart-quality-row").hidden = false;
    $("smart-tiktok").hidden = !c.tiktok;
    $("smart-now").textContent = t("popup_smart_download");
  }
  smartDest();
  smartUpdateSummary();
  // In front of the user: the smart panel's tab, unless the popup was opened on a tab of its own.
  if (!query.has("tab") && !query.has("page")) selectTab("page");
}

$("smart-subfolder").addEventListener("input", () => { smartDest(); smartUpdateSummary(); });
for (const id of ["smart-quality", "smart-format", "smart-range", "smart-numbered", "smart-limit"]) {
  $(id).addEventListener("change", smartUpdateSummary);
  $(id).addEventListener("input", smartUpdateSummary);
}
for (const id of ["smart-batch-quality", "smart-batch-format", "smart-batch-subfolder"]) {
  $(id).addEventListener("change", smartUpdateBatchSummary);
  $(id).addEventListener("input", smartUpdateBatchSummary);
}
$("smart-now").addEventListener("click", () => {
  const b = smartBatchFor(false);
  if (b) smartSend(b);
});
$("smart-later").addEventListener("click", () => {
  const b = smartBatchFor(true);
  if (b) smartSend(b);
});
$("smart-add").addEventListener("click", () => {
  const c = smartInfo.smart;
  const url = c.kind === "playlist" ? c.url : smartInfo.url;
  if (smartQueueAdd(url, $("smart-title").textContent, c.kind)) smartSay("popup_smart_added");
});
$("smart-batch-add").addEventListener("click", () => {
  if (!smartInfo && smartTab) smartInfo = { url: smartTab.url, title: smartTab.title, smart: Smart.smartClassify(smartTab.url) };
  if (!smartInfo) return;
  const c = smartInfo.smart || {};
  if (smartQueueAdd(c.kind === "playlist" ? c.url : smartInfo.url, smartInfo.title, c.kind)) smartSay("popup_smart_added");
});
async function smartSendQueue(later) {
  if (Smart.smartFolder($("smart-batch-subfolder").value) === null) {
    smartSay("popup_smart_bad_folder", true);
    return;
  }
  const batch = Smart.smartQueueBatch(smartQueue, {
    quality: $("smart-batch-quality").value,
    format: $("smart-batch-format").value,
    subfolder: $("smart-batch-subfolder").value,
    later,
  });
  const r = await ask({ type: "smart-batch", tab: smartTab && smartTab.id, batch });
  smartSay(r.ok ? "popup_smart_sent" : "popup_smart_failed", !r.ok);
  if (r.ok) {
    smartQueue = [];
    await smartSaveQueue();
    smartDrawQueue();
  }
}
$("smart-batch-send").addEventListener("click", () => smartSendQueue(false));
$("smart-batch-later").addEventListener("click", () => smartSendQueue(true));
$("smart-batch-clear").addEventListener("click", () => {
  smartQueue = [];
  smartSaveQueue();
  smartDrawQueue();
});

smartStart();

// ---- the full page scan ------------------------------------------------------------------------

let scanItems = [];
let scanFilter = null;

function scanName(x) {
  if (x.name) return x.name;
  try {
    const p = new URL(x.url).pathname.split("/").filter(Boolean).pop();
    return p ? decodeURIComponent(p) : smartHost(x.url);
  } catch {
    return x.url;
  }
}

function scanTag(x) {
  if (x.kind === "stream") return x.stream === "dash" ? "DASH" : "HLS";
  return { video: "Video", audio: "Audio", embed: "Embed", link: "File", image: "Image" }[x.kind] || "File";
}

async function scanDownload(x, later) {
  let r;
  if (x.sniffed) r = await ask({ type: "smart-media", tab: smartTab.id, url: x.url, ...(later ? { later: true } : {}) });
  else if ((x.kind === "link" || x.kind === "image") && !later) r = await ask({ type: "smart-file", tab: smartTab.id, url: x.url });
  else if (x.kind === "embed") r = await ask({ type: "smart-batch", tab: smartTab.id, batch: { items: [x.url], ...(later ? { later: true } : {}) } });
  else {
    const batch = { items: [x.url], ...(later ? { later: true } : {}) };
    r = await ask({ type: "smart-batch", tab: smartTab.id, batch });
  }
  smartSay(r && r.ok ? "popup_smart_sent" : "popup_smart_failed", !(r && r.ok));
}

function scanRenderList() {
  const list = $("scan-list");
  list.textContent = "";
  const shown = scanFilter ? scanItems.filter((x) => x.kind === scanFilter) : scanItems;
  for (const x of shown) {
    const li = document.createElement("li");
    li.className = "smart-item scan-item";
    const tag = document.createElement("span");
    tag.className = "smart-tag";
    tag.textContent = scanTag(x);
    const name = document.createElement("span");
    name.className = "smart-item-name";
    name.dir = "auto";
    name.textContent = scanName(x);
    name.title = x.url;
    li.append(tag, name);
    if (x.drm) {
      const d = document.createElement("span");
      d.className = "sub";
      d.textContent = t("popup_smart_drm");
      li.append(d);
    } else {
      const acts = document.createElement("span");
      acts.className = "scan-acts";
      const addB = document.createElement("button");
      addB.type = "button";
      addB.className = "btn subtle icon-plus";
      addB.textContent = "+";
      addB.title = t("popup_smart_add_batch");
      addB.setAttribute("aria-label", `${t("popup_smart_add_batch")}: ${scanName(x)}`);
      addB.addEventListener("click", () => {
        if (smartQueueAdd(x.url, scanName(x), x.kind === "stream" ? "stream" : x.kind === "embed" || x.kind === "video" ? "video" : "page")) smartSay("popup_smart_added");
      });
      const dlB = document.createElement("button");
      dlB.type = "button";
      dlB.className = "btn tonal";
      dlB.textContent = t("popup_smart_download");
      dlB.addEventListener("click", () => scanDownload(x, false));
      acts.append(addB, dlB);
      li.append(acts);
    }
    list.append(li);
  }
  $("scan-none").hidden = Boolean(shown.length);
  $("scan-all").hidden = !shown.some((x) => !x.drm);
}

function scanDraw(res) {
  scanItems = (res && res.items) || [];
  if (scanFilter && !scanItems.some((x) => x.kind === scanFilter)) scanFilter = null;
  $("scan").hidden = false;
  $("scan-count").textContent = scanItems.length ? String(scanItems.length) : "";
  $("scan-count").hidden = !scanItems.length;
  const counts = $("scan-counts");
  counts.textContent = "";
  const label = { stream: "Streams", video: "Videos", audio: "Audio", embed: "Embeds", link: "Files", image: "Images" };
  for (const [k, n] of Object.entries((res && res.counts) || {})) {
    const c = document.createElement("button");
    c.type = "button";
    c.className = "scan-count";
    c.setAttribute("aria-pressed", String(scanFilter === k));
    c.textContent = `${label[k] || k} · ${n}`;
    c.addEventListener("click", () => {
      scanFilter = scanFilter === k ? null : k;
      for (const btn of counts.children) btn.setAttribute("aria-pressed", String(btn === c && scanFilter === k));
      scanRenderList();
    });
    counts.append(c);
  }
  scanRenderList();
}

async function scanRun() {
  if (!smartTab || !/^https?:/i.test(smartTab.url || "")) return;
  const res = await ask({ type: "smart-scan", tab: smartTab.id });
  scanDraw(res && res.ok ? res : { items: [], counts: {} });
}

$("scan-again").addEventListener("click", scanRun);
$("scan-all").addEventListener("click", () => {
  let n = 0;
  for (const x of scanItems) if (!x.drm && smartQueueAdd(x.url, scanName(x), x.kind === "stream" ? "stream" : "page")) n++;
  if (n) smartSay("popup_smart_added");
});
