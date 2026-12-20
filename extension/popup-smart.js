// The toolbar popup's smart panel: what the active tab's address is (a social profile, its
// stories or highlights; a YouTube playlist; a video page; any other web page), and the batch
// requests the panel sends MDM for it. Pure functions, no DOM: popup.js draws the panel with
// them, background.js classifies the page's quick action with them, and
// tools/extension/test.mjs tests them.
"use strict";

// A profile, its stories or its highlights (as background.js socialPage and
// mdm_tools::social::classify read it): { site, user, scope, item, url } or null.
function smartSocial(url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  if (!/^https?:$/.test(u.protocol)) return null;
  const host = u.hostname.toLowerCase().replace(/^(www|m|mobile|web|old)\./, "");
  const seg = u.pathname.split("/").filter(Boolean);
  const plain = (s) => Boolean(s) && /^[A-Za-z0-9._-]{1,200}$/.test(s) && !s.startsWith("-");
  const make = (site, scope, user, item = null) => ({ site, scope, user, item, url: u.href });
  switch (host) {
    case "instagram.com":
      if (seg[0] === "stories" && seg[1] === "highlights" && seg.length >= 3 && seg.length <= 4 && plain(seg[2]))
        return make("Instagram", "highlights", "", seg[2]);
      if (seg[0] === "stories") {
        if (seg.length < 2 || seg.length > 4 || seg[1] === "me" || !plain(seg[1])) return null;
        return make("Instagram", "stories", seg[1], seg[2] && plain(seg[2]) ? seg[2] : null);
      }
      if (["p", "tv", "reel", "explore", "accounts", "direct"].includes(seg[0])) return null;
      if (!plain(seg[0])) return null;
      if (seg.length === 1 || (seg.length === 2 && ["reels", "posts", "tagged", "channel"].includes(seg[1])))
        return make("Instagram", "profile", seg[0]);
      if (seg.length === 2 && seg[1] === "highlights") return make("Instagram", "highlights", seg[0]);
      return null;
    case "tiktok.com":
      if (!(seg.length >= 1 && seg[0].startsWith("@") && plain(seg[0].slice(1)))) return null;
      if (seg.length === 1) return make("TikTok", "profile", seg[0].slice(1));
      if (seg.length === 2 && seg[1] === "stories") return make("TikTok", "stories", seg[0].slice(1));
      return null;
    case "x.com":
    case "twitter.com":
      if (!plain(seg[0]) || ["home", "i", "search", "explore", "settings"].includes(seg[0])) return null;
      if (seg.length === 1 || (seg.length === 2 && ["media", "likes", "with_replies"].includes(seg[1]))) return make("X", "profile", seg[0]);
      if (seg.length === 2 && seg[1] === "highlights") return make("X", "highlights", seg[0]);
      return null;
    case "reddit.com":
      if (seg.length === 2 && ["user", "u"].includes(seg[0]) && plain(seg[1])) return make("Reddit", "profile", seg[1]);
      if (seg.length === 3 && ["user", "u"].includes(seg[0]) && plain(seg[1]) && ["submitted", "posts"].includes(seg[2]))
        return make("Reddit", "profile", seg[1]);
      if ((seg.length === 2 || (seg.length === 3 && ["hot", "new", "top", "rising"].includes(seg[2]))) && seg[0] === "r" && plain(seg[1]))
        return make("Reddit", "profile", `r/${seg[1]}`);
      return null;
    case "facebook.com":
      if (seg[0] === "profile.php") {
        const id = u.searchParams.get("id");
        return id && plain(id) ? make("Facebook", "profile", id) : null;
      }
      if (seg.length === 1 && plain(seg[0]) && !["watch", "reel", "share", "groups", "stories"].includes(seg[0]))
        return make("Facebook", "profile", seg[0]);
      return null;
    default:
      return null;
  }
}

// The modes a social page offers, the one its address shows first (as social::scopes_for).
function smartSocialModes(s) {
  const all = ["profile"];
  if (s.site === "Instagram" || s.site === "TikTok" || s.site === "Facebook") all.push("stories");
  if (s.site === "Instagram" || s.site === "X") all.push("highlights");
  const i = all.indexOf(s.scope);
  if (i > 0) all.unshift(...all.splice(i, 1));
  return all;
}

// The address that makes MDM's batch take `mode` of the account: a batch adds a social page's
// default pick for its address (app batchgroup.rs add_batch_social), so stories and highlights
// are asked for by their own addresses. The page itself when it already shows that mode.
function smartSocialUrl(s, mode) {
  if (mode === s.scope || !s.user) return s.url;
  const user = s.user;
  switch (s.site) {
    case "Instagram":
      if (mode === "stories") return `https://www.instagram.com/stories/${user}/`;
      if (mode === "highlights") return `https://www.instagram.com/${user}/highlights/`;
      return `https://www.instagram.com/${user}/`;
    case "TikTok":
      return mode === "stories" ? `https://www.tiktok.com/@${user}/stories` : `https://www.tiktok.com/@${user}`;
    case "X":
      return mode === "highlights" ? `https://x.com/${user}/highlights` : `https://x.com/${user}`;
    default:
      return s.url;
  }
}

// A YouTube playlist: its own page, or a video watched inside one ({ list, url, inVideo }).
function smartPlaylist(url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  if (!/^https?:$/.test(u.protocol)) return null;
  const host = u.hostname.toLowerCase().replace(/^(www|m|music)\./, "");
  if (host !== "youtube.com") return null;
  const list = u.searchParams.get("list");
  if (!list || !/^[A-Za-z0-9_-]{2,100}$/.test(list)) return null;
  if (u.pathname === "/playlist") return { list, url: `https://www.youtube.com/playlist?list=${list}`, inVideo: false };
  if (u.pathname === "/watch" && u.searchParams.get("v"))
    return { list, url: `https://www.youtube.com/playlist?list=${list}`, inVideo: true, video: u.href };
  return null;
}

// A page of one video on the sites MDM's video downloads know best.
const SMART_VIDEO_SITES = [
  [/(^|\.)youtube\.com$/, (u) => (u.pathname === "/watch" && Boolean(u.searchParams.get("v"))) || /^\/(shorts|live|embed)\/[\w-]{5,}/.test(u.pathname), "YouTube"],
  [/(^|\.)youtu\.be$/, (u) => u.pathname.length > 1, "YouTube"],
  [/(^|\.)tiktok\.com$/, (u) => /^\/@[^/]+\/(video|photo)\/\d+/.test(u.pathname) || /^\/t\/\w+/.test(u.pathname), "TikTok"],
  [/(^|\.)vimeo\.com$/, (u) => /^\/(\d+|video\/\d+|channels\/[^/]+\/\d+)/.test(u.pathname), "Vimeo"],
  [/(^|\.)(twitter|x)\.com$/, (u) => /^\/[^/]+\/status\/\d+/.test(u.pathname), "X"],
  [/(^|\.)facebook\.com$/, (u) => /^\/(watch|reel\/|[^/]+\/videos\/)/.test(u.pathname), "Facebook"],
  [/(^|\.)instagram\.com$/, (u) => /^\/(p|reel|tv)\/[\w-]+/.test(u.pathname), "Instagram"],
  [/(^|\.)dailymotion\.com$/, (u) => /^\/video\//.test(u.pathname), "Dailymotion"],
  [/(^|\.)twitch\.tv$/, (u) => /^\/videos\/\d+/.test(u.pathname) || /^\/[^/]+\/clip\//.test(u.pathname), "Twitch"],
];

function smartVideo(url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  if (!/^https?:$/.test(u.protocol)) return null;
  const host = u.hostname.toLowerCase();
  for (const [re, test, site] of SMART_VIDEO_SITES) if (re.test(host) && test(u)) return { site, url: u.href, tiktok: site === "TikTok" };
  return null;
}

// The tab's address as the panel sees it: { kind: "social"|"playlist"|"video"|"page"|"none", ... }.
function smartClassify(url) {
  if (typeof url !== "string" || !/^https?:\/\//i.test(url)) return { kind: "none" };
  const social = smartSocial(url);
  if (social) return { kind: "social", ...social, modes: smartSocialModes(social) };
  const playlist = smartPlaylist(url);
  if (playlist) return { kind: "playlist", ...playlist };
  const video = smartVideo(url);
  if (video) return { kind: "video", ...video };
  return { kind: "page", url };
}

const SMART_QUALITIES = ["best", "1080p", "720p", "audio"];
const SMART_FORMATS = ["mp4", "mkv", "m4a"];

// A folder name MDM's batch accepts (ipc batch::plain_folder): one plain name, or "".
function smartFolder(s) {
  const t = String(s || "").trim();
  if (!t) return "";
  if (t === "." || t === ".." || /[/\\]/.test(t) || /[\u0000-\u001f\u007f]/.test(t) || t.length > 200) return null;
  return t;
}

// The shared choices of a request: quality, format (an audio format means audio only),
// subfolder, later.
function smartChoices(o, batch) {
  const q = SMART_QUALITIES.includes(o.quality) ? o.quality : "best";
  const f = SMART_FORMATS.includes(o.format) ? o.format : "mp4";
  if (q === "audio" || f === "m4a") batch.quality = "audio";
  else if (q !== "best") batch.quality = q;
  if (f === "mkv") batch.format = "mkv";
  else if (f === "mp4" && q !== "audio") batch.format = "mp4";
  const sub = smartFolder(o.subfolder);
  if (sub) batch.subfolder = sub;
  if (o.later) batch.later = true;
  return batch;
}

// "3-7", "5-", "1,4,9-11": a playlist's videos, or "".
function smartRange(s) {
  const t = String(s || "").replace(/\s+/g, "");
  if (!t) return "";
  return /^\d*-?\d*(,\d*-?\d*)*$/.test(t) && /\d/.test(t) ? t : null;
}

// The batch for the panel's Download on a social page.
function smartSocialBatch(s, o = {}) {
  const mode = (s.modes || smartSocialModes(s)).includes(o.mode) ? o.mode : s.scope;
  const batch = { items: [smartSocialUrl(s, mode)] };
  const limit = Number.parseInt(o.limit, 10);
  if (Number.isFinite(limit) && limit > 0) batch.limit = Math.min(limit, 100000);
  const sub = smartFolder(o.subfolder);
  if (sub) batch.subfolder = sub;
  if (o.later) batch.later = true;
  return batch;
}

// The batch for Download Playlist.
function smartPlaylistBatch(p, o = {}) {
  const batch = smartChoices(o, { items: [p.url] });
  const pick = {};
  const range = smartRange(o.range);
  if (range) pick.items = range;
  if (o.numbered === false) pick.numbered = false;
  if (Object.keys(pick).length) batch.playlist = pick;
  return batch;
}

// The batch for a video page's Download.
function smartVideoBatch(url, o = {}) {
  return smartChoices(o, { items: [url] });
}

// The batch for the collect queue: its http(s) addresses once each, with the shared choices.
function smartQueueBatch(items, o = {}) {
  const seen = new Set();
  const list = [];
  for (const it of items || []) {
    const url = typeof it === "string" ? it : it && it.url;
    if (typeof url !== "string" || !/^https?:\/\//i.test(url) || seen.has(url)) continue;
    seen.add(url);
    list.push(url);
  }
  return smartChoices(o, { items: list.slice(0, 2000) });
}

globalThis.MdmSmart = {
  smartClassify,
  smartSocial,
  smartSocialModes,
  smartSocialUrl,
  smartPlaylist,
  smartVideo,
  smartFolder,
  smartRange,
  smartSocialBatch,
  smartPlaylistBatch,
  smartVideoBatch,
  smartQueueBatch,
};
