//! Profiles, stories and highlights on Instagram, Facebook, TikTok, X and Reddit: which page an
//! address is, and what gallery-dl is asked for when the person picks the whole profile, the
//! stories (all of them, or some) or highlights (all, one, or a group of them).
//!
//! Only the address and plain gallery-dl options are made here; the browser's cookies and
//! headers go to gallery-dl the way every gallery's do (a private cookie file, never the
//! command line: [`crate::proc::FromBrowser`]). Nothing here signs in or gets past a site's own
//! limits: a private account's files come only with the cookies of a browser that may see them.

use url::Url;

/// A site whose profiles, stories or highlights can be picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Instagram,
    Facebook,
    TikTok,
    X,
    Reddit,
}

impl Site {
    pub fn name(self) -> &'static str {
        match self {
            Site::Instagram => "Instagram",
            Site::Facebook => "Facebook",
            Site::TikTok => "TikTok",
            Site::X => "X",
            Site::Reddit => "Reddit",
        }
    }

    /// The site has stories that can be picked.
    pub fn has_stories(self) -> bool {
        matches!(self, Site::Instagram | Site::Facebook | Site::TikTok)
    }

    /// The site has highlights that can be picked.
    pub fn has_highlights(self) -> bool {
        matches!(self, Site::Instagram | Site::X)
    }
}

/// What an address shows of an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The account's page: its posts, reels, pictures and videos.
    Profile,
    /// Its active stories (one of them when the address names it).
    Stories,
    /// Its highlights (one of them when the address names it).
    Highlights,
}

/// An address of a profile, its stories or its highlights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Social {
    pub site: Site,
    pub scope: Scope,
    /// The account's name, as the address gives it ("" when the address names none).
    pub user: String,
    /// One story's or one highlight's id, when the address names one.
    pub item: Option<String>,
    /// Reddit: a subreddit (`/r/…`) rather than a user.
    pub subreddit: bool,
}

/// What the person picks to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The whole profile: posts, reels, galleries.
    Profile,
    /// All active stories.
    Stories,
    /// Some of the active stories: their ids, or their places (1: the first).
    SomeStories(Vec<String>),
    /// All highlights.
    Highlights,
    /// Some highlights: one, or a group of them, by id or by place (1: the first).
    SomeHighlights(Vec<String>),
}

/// One gallery-dl download a pick turns into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub url: String,
    /// gallery-dl options of its own (`-o name=value`).
    pub options: Vec<String>,
    /// A folder under the profile's folder (a highlight's, the stories'); none: the profile's
    /// own folder.
    pub subfolder: Option<String>,
}

fn host_of(url: &Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let host = ["www.", "m.", "mobile.", "web.", "old."]
        .iter()
        .find_map(|p| host.strip_prefix(p))
        .unwrap_or(&host)
        .to_owned();
    Some(host)
}

/// A name a site gives an account or an item: letters, digits, `.`, `_`, `-`. Never a path or
/// an option.
fn plain(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !s.starts_with('-')
}

const INSTAGRAM_RESERVED: &[&str] = &[
    "p", "tv", "reel", "reels", "explore", "stories", "accounts", "direct", "about", "legal",
    "developer", "directory", "challenge", "emails", "session", "web", "graphql", "api",
];
const X_RESERVED: &[&str] = &[
    "home",
    "i",
    "search",
    "explore",
    "notifications",
    "messages",
    "settings",
    "compose",
    "login",
    "signup",
    "hashtag",
    "intent",
    "share",
];
const FACEBOOK_RESERVED: &[&str] = &[
    "watch",
    "reel",
    "share",
    "groups",
    "events",
    "marketplace",
    "gaming",
    "login",
    "pages",
    "photo",
    "photo.php",
    "permalink.php",
    "story.php",
    "stories",
    "help",
    "settings",
    "messages",
    "notifications",
    "friends",
    "bookmarks",
    "search",
    "hashtag",
    "people",
    "profile.php",
];

/// The profile, stories or highlights `url` shows; none for any other address (a single post,
/// reel or video stays what it was: a video's page or a file).
pub fn classify(url: &Url) -> Option<Social> {
    let host = host_of(url)?;
    let segs: Vec<String> = url
        .path_segments()
        .map(|s| {
            s.filter(|p| !p.is_empty())
                .map(|p| {
                    percent_encoding::percent_decode_str(p)
                        .decode_utf8_lossy()
                        .into_owned()
                })
                .collect()
        })
        .unwrap_or_default();
    let seg: Vec<&str> = segs.iter().map(String::as_str).collect();
    let make = |site: Site, scope: Scope, user: &str, item: Option<&str>| Social {
        site,
        scope,
        user: user.to_owned(),
        item: item.map(str::to_owned),
        subreddit: false,
    };
    let ok_user = |u: &str, reserved: &[&str]| {
        plain(u) && !reserved.contains(&u.to_ascii_lowercase().as_str())
    };
    match host.as_str() {
        "instagram.com" => match seg.as_slice() {
            ["stories", "highlights", id, rest @ ..] if rest.len() <= 1 && plain(id) => {
                Some(make(Site::Instagram, Scope::Highlights, "", Some(id)))
            }
            ["stories", "me"] => Some(make(Site::Instagram, Scope::Stories, "me", None)),
            ["stories", user] if plain(user) => {
                Some(make(Site::Instagram, Scope::Stories, user, None))
            }
            ["stories", user, id] if plain(user) && plain(id) => {
                Some(make(Site::Instagram, Scope::Stories, user, Some(id)))
            }
            [user] | [user, "reels" | "posts" | "tagged" | "channel"]
                if ok_user(user, INSTAGRAM_RESERVED) =>
            {
                Some(make(Site::Instagram, Scope::Profile, user, None))
            }
            [user, "highlights"] if ok_user(user, INSTAGRAM_RESERVED) => {
                Some(make(Site::Instagram, Scope::Highlights, user, None))
            }
            _ => None,
        },
        "tiktok.com" => match seg.as_slice() {
            [user, "stories"] if user.starts_with('@') && plain(&user[1..]) => {
                Some(make(Site::TikTok, Scope::Stories, &user[1..], None))
            }
            [user] if user.starts_with('@') && plain(&user[1..]) => {
                Some(make(Site::TikTok, Scope::Profile, &user[1..], None))
            }
            _ => None,
        },
        "x.com" | "twitter.com" => match seg.as_slice() {
            [user] | [user, "media" | "with_replies" | "likes"] if ok_user(user, X_RESERVED) => {
                Some(make(Site::X, Scope::Profile, user, None))
            }
            [user, "highlights"] if ok_user(user, X_RESERVED) => {
                Some(make(Site::X, Scope::Highlights, user, None))
            }
            _ => None,
        },
        "reddit.com" => match seg.as_slice() {
            ["user" | "u", user] | ["user" | "u", user, "submitted" | "posts"] if plain(user) => {
                Some(make(Site::Reddit, Scope::Profile, user, None))
            }
            ["r", sub] | ["r", sub, "hot" | "new" | "top" | "rising"] if plain(sub) => Some(Social {
                subreddit: true,
                ..make(Site::Reddit, Scope::Profile, sub, None)
            }),
            _ => None,
        },
        "facebook.com" => {
            if seg.as_slice() == ["profile.php"] {
                let id = url
                    .query_pairs()
                    .find(|(k, _)| k == "id")
                    .map(|(_, v)| v.into_owned())?;
                return plain(&id).then(|| make(Site::Facebook, Scope::Profile, &id, None));
            }
            match seg.as_slice() {
                ["stories", id] if plain(id) => {
                    Some(make(Site::Facebook, Scope::Stories, "", Some(id)))
                }
                [user] | [user, "photos" | "photos_by" | "videos" | "reels" | "photos_albums"]
                    if ok_user(user, FACEBOOK_RESERVED) =>
                {
                    Some(make(Site::Facebook, Scope::Profile, user, None))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// [`classify`] for an address as text.
pub fn classify_str(url: &str) -> Option<Social> {
    classify(&Url::parse(url.trim()).ok()?).filter(|s| {
        // A Facebook story address names the story, not its owner: nothing to pick from.
        !(s.site == Site::Facebook && s.scope == Scope::Stories)
    })
}

/// Whether Add URL or the browser sends `url` to the profile window.
pub fn is_social_page(url: &Url) -> bool {
    classify_str(url.as_str()).is_some()
}

/// The picks `s`'s page offers, the one its address shows first.
pub fn scopes_for(s: &Social) -> Vec<Scope> {
    let mut all = vec![Scope::Profile];
    if s.site.has_stories() {
        all.push(Scope::Stories);
    }
    if s.site.has_highlights() {
        all.push(Scope::Highlights);
    }
    if let Some(i) = all.iter().position(|x| *x == s.scope) {
        all.swap(0, i);
    }
    all
}

/// Ids or places typed in a list: separated by commas, spaces or line breaks; each plain, and
/// a highlight's `highlight:` prefix kept.
pub fn parse_items(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let p = part.trim();
        let body = p.strip_prefix("highlight:").unwrap_or(p);
        if plain(body) && !out.iter().any(|o| o == p) {
            out.push(p.to_owned());
        }
    }
    out
}

fn profile_url(s: &Social) -> String {
    match s.site {
        Site::Instagram => format!("https://www.instagram.com/{}/", s.user),
        Site::TikTok => format!("https://www.tiktok.com/@{}", s.user),
        Site::X => format!("https://x.com/{}/media", s.user),
        Site::Reddit if s.subreddit => format!("https://www.reddit.com/r/{}/", s.user),
        Site::Reddit => format!("https://www.reddit.com/user/{}/submitted/", s.user),
        Site::Facebook => {
            if s.user.chars().all(|c| c.is_ascii_digit()) {
                format!("https://www.facebook.com/profile.php?id={}", s.user)
            } else {
                format!("https://www.facebook.com/{}/", s.user)
            }
        }
    }
}

fn opt(name: &str, value: &str) -> Vec<String> {
    vec!["-o".into(), format!("{name}={value}")]
}

fn one(url: String, options: Vec<String>, subfolder: Option<String>) -> Target {
    Target {
        url,
        options,
        subfolder,
    }
}

fn long_id(id: &str) -> bool {
    id.len() >= 6 && id.chars().all(|c| c.is_ascii_digit())
}

/// The gallery-dl downloads `pick` asks for, for the account `s`. Empty when the site has no
/// such thing, or the account is unknown.
pub fn targets(s: &Social, pick: &Pick) -> Vec<Target> {
    let user = s.user.as_str();
    match pick {
        Pick::Profile => {
            if user.is_empty() {
                return Vec::new();
            }
            let options = match s.site {
                // A profile's posts and reels together (gallery-dl's user page takes posts alone
                // by default).
                Site::Instagram => opt("extractor.instagram.include", "posts,reels"),
                _ => Vec::new(),
            };
            vec![one(profile_url(s), options, None)]
        }
        Pick::Stories => {
            if !s.site.has_stories() || user.is_empty() {
                return Vec::new();
            }
            let url = match s.site {
                Site::Instagram => format!("https://www.instagram.com/stories/{user}/"),
                Site::TikTok => format!("https://www.tiktok.com/@{user}/stories"),
                // gallery-dl has no Facebook stories list: the profile's own page.
                _ => profile_url(s),
            };
            vec![one(url, Vec::new(), Some("Stories".into()))]
        }
        Pick::SomeStories(items) => {
            if items.is_empty() {
                return targets(s, &Pick::Stories);
            }
            match s.site {
                // One story by its media id: /stories/<user>/<id>/. A place (1, 2…) is a range
                // of the stories list.
                Site::Instagram if !user.is_empty() => items
                    .iter()
                    .map(|id| {
                        if long_id(id) {
                            one(
                                format!("https://www.instagram.com/stories/{user}/{id}/"),
                                Vec::new(),
                                Some(format!("Stories/{id}")),
                            )
                        } else {
                            one(
                                format!("https://www.instagram.com/stories/{user}/"),
                                opt("range", id),
                                Some(format!("Stories/{id}")),
                            )
                        }
                    })
                    .collect(),
                Site::TikTok | Site::Instagram | Site::Facebook => {
                    let mut t = targets(s, &Pick::Stories);
                    for x in &mut t {
                        x.options.extend(opt("range", &items.join(",")));
                    }
                    t
                }
                _ => Vec::new(),
            }
        }
        Pick::Highlights => {
            if !s.site.has_highlights() {
                return Vec::new();
            }
            if let (Site::Instagram, Some(id), true) = (s.site, &s.item, user.is_empty()) {
                return vec![one(
                    format!("https://www.instagram.com/stories/highlights/{id}/"),
                    Vec::new(),
                    Some(format!("Highlights/{id}")),
                )];
            }
            if user.is_empty() {
                return Vec::new();
            }
            let url = match s.site {
                Site::Instagram => format!("https://www.instagram.com/{user}/highlights/"),
                _ => format!("https://x.com/{user}/highlights"),
            };
            vec![one(url, Vec::new(), Some("Highlights".into()))]
        }
        Pick::SomeHighlights(items) => {
            if items.is_empty() {
                return targets(s, &Pick::Highlights);
            }
            match s.site {
                Site::Instagram => items
                    .iter()
                    .map(|id| {
                        let id = id.strip_prefix("highlight:").unwrap_or(id);
                        if long_id(id) {
                            one(
                                format!("https://www.instagram.com/stories/highlights/{id}/"),
                                Vec::new(),
                                Some(format!("Highlights/{id}")),
                            )
                        } else if !user.is_empty() {
                            // A place in the account's highlights (1: the first).
                            one(
                                format!("https://www.instagram.com/{user}/highlights/"),
                                opt("post-range", id),
                                Some(format!("Highlights/{id}")),
                            )
                        } else {
                            one(String::new(), Vec::new(), None)
                        }
                    })
                    .filter(|t| !t.url.is_empty())
                    .collect(),
                Site::X if !user.is_empty() => {
                    let mut t = targets(s, &Pick::Highlights);
                    for x in &mut t {
                        x.options.extend(opt("post-range", &items.join(",")));
                    }
                    t
                }
                _ => Vec::new(),
            }
        }
    }
}

/// The pick an address itself asks for (a stories page: its stories; a highlight's: that one).
pub fn default_pick(s: &Social) -> Pick {
    match (s.scope, &s.item) {
        (Scope::Profile, _) => Pick::Profile,
        (Scope::Stories, Some(id)) => Pick::SomeStories(vec![id.clone()]),
        (Scope::Stories, None) => Pick::Stories,
        (Scope::Highlights, Some(id)) => Pick::SomeHighlights(vec![id.clone()]),
        (Scope::Highlights, None) => Pick::Highlights,
    }
}

/// `base` with a target's subfolder under it, each part cleaned as a file name.
pub fn subfolder_path(base: &std::path::Path, sub: Option<&str>) -> std::path::PathBuf {
    let mut p = base.to_path_buf();
    for part in sub.unwrap_or("").split('/').filter(|s| !s.is_empty()) {
        let clean: String = part
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let clean = clean.trim_matches(['.', ' ']);
        if !clean.is_empty() {
            p.push(clean);
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(u: &str) -> Option<Social> {
        classify_str(u)
    }

    #[test]
    fn instagram_pages_are_told_apart() {
        let p = c("https://www.instagram.com/nasa/").unwrap();
        assert_eq!(
            (p.site, p.scope, p.user.as_str()),
            (Site::Instagram, Scope::Profile, "nasa")
        );
        assert_eq!(
            c("https://instagram.com/nasa/reels/").unwrap().scope,
            Scope::Profile
        );
        let s = c("https://www.instagram.com/stories/nasa/").unwrap();
        assert_eq!(
            (s.scope, s.user.as_str(), s.item.clone()),
            (Scope::Stories, "nasa", None)
        );
        let one = c("https://www.instagram.com/stories/nasa/3210987654321/").unwrap();
        assert_eq!(one.item.as_deref(), Some("3210987654321"));
        let h = c("https://www.instagram.com/stories/highlights/17900000000000001/").unwrap();
        assert_eq!(
            (h.scope, h.item.as_deref()),
            (Scope::Highlights, Some("17900000000000001"))
        );
        assert_eq!(
            c("https://www.instagram.com/nasa/highlights/")
                .unwrap()
                .scope,
            Scope::Highlights
        );
        // One post or reel is not a profile.
        assert!(c("https://www.instagram.com/p/Cabc123/").is_none());
        assert!(c("https://www.instagram.com/reel/Cabc123/").is_none());
        assert!(c("https://www.instagram.com/explore/").is_none());
    }

    #[test]
    fn other_sites_profiles() {
        assert_eq!(c("https://www.tiktok.com/@nasa").unwrap().user, "nasa");
        assert_eq!(
            c("https://www.tiktok.com/@nasa/stories").unwrap().scope,
            Scope::Stories
        );
        assert!(c("https://www.tiktok.com/@nasa/video/7300000000000000000").is_none());
        assert_eq!(c("https://x.com/NASA").unwrap().site, Site::X);
        assert_eq!(
            c("https://twitter.com/NASA/media").unwrap().scope,
            Scope::Profile
        );
        assert_eq!(
            c("https://x.com/NASA/highlights").unwrap().scope,
            Scope::Highlights
        );
        assert!(c("https://x.com/NASA/status/1").is_none());
        assert!(c("https://x.com/home").is_none());
        assert_eq!(
            c("https://www.reddit.com/user/spez/").unwrap().site,
            Site::Reddit
        );
        assert!(c("https://old.reddit.com/r/pics/").unwrap().subreddit);
        assert_eq!(
            c("https://www.facebook.com/nasa/").unwrap().site,
            Site::Facebook
        );
        assert_eq!(
            c("https://www.facebook.com/profile.php?id=100044")
                .unwrap()
                .user,
            "100044"
        );
        assert!(c("https://www.facebook.com/watch/?v=1").is_none());
        assert!(c("https://example.com/nasa/").is_none());
        assert!(c("ftp://x.com/nasa").is_none());
    }

    #[test]
    fn profile_pick_takes_posts_and_reels() {
        let s = c("https://www.instagram.com/nasa/").unwrap();
        let t = targets(&s, &Pick::Profile);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].url, "https://www.instagram.com/nasa/");
        assert_eq!(
            t[0].options,
            vec!["-o", "extractor.instagram.include=posts,reels"]
        );
        let x = c("https://x.com/NASA").unwrap();
        assert_eq!(
            targets(&x, &Pick::Profile)[0].url,
            "https://x.com/NASA/media"
        );
        let r = c("https://www.reddit.com/r/pics/").unwrap();
        assert_eq!(
            targets(&r, &Pick::Profile)[0].url,
            "https://www.reddit.com/r/pics/"
        );
    }

    #[test]
    fn stories_all_or_some() {
        let s = c("https://www.instagram.com/stories/nasa/").unwrap();
        assert_eq!(
            targets(&s, &Pick::Stories)[0].url,
            "https://www.instagram.com/stories/nasa/"
        );
        let some = targets(
            &s,
            &Pick::SomeStories(vec!["3210987654321".into(), "2".into()]),
        );
        assert_eq!(some.len(), 2);
        assert_eq!(
            some[0].url,
            "https://www.instagram.com/stories/nasa/3210987654321/"
        );
        assert_eq!(some[1].options, vec!["-o", "range=2"]);
        assert_eq!(
            default_pick(&c("https://www.instagram.com/stories/nasa/3210987654321/").unwrap()),
            Pick::SomeStories(vec!["3210987654321".into()])
        );
        // X has no stories.
        assert!(targets(&c("https://x.com/NASA").unwrap(), &Pick::Stories).is_empty());
    }

    #[test]
    fn highlights_one_or_a_group() {
        let s = c("https://www.instagram.com/nasa/").unwrap();
        assert_eq!(
            targets(&s, &Pick::Highlights)[0].url,
            "https://www.instagram.com/nasa/highlights/"
        );
        let group = targets(
            &s,
            &Pick::SomeHighlights(vec![
                "17900000000000001".into(),
                "highlight:17900000000000002".into(),
                "3".into(),
            ]),
        );
        assert_eq!(group.len(), 3);
        assert_eq!(
            group[0].url,
            "https://www.instagram.com/stories/highlights/17900000000000001/"
        );
        assert_eq!(
            group[1].url,
            "https://www.instagram.com/stories/highlights/17900000000000002/"
        );
        assert_eq!(group[2].options, vec!["-o", "post-range=3"]);
        let one = c("https://www.instagram.com/stories/highlights/17900000000000001/").unwrap();
        assert_eq!(
            targets(&one, &default_pick(&one))[0].url,
            "https://www.instagram.com/stories/highlights/17900000000000001/"
        );
    }

    #[test]
    fn typed_items_are_plain() {
        assert_eq!(
            parse_items("1, 3;5\n highlight:77"),
            vec!["1", "3", "5", "highlight:77"]
        );
        assert!(parse_items("../x --exec=y a/b").is_empty());
        assert_eq!(
            subfolder_path(std::path::Path::new("/d"), Some("Highlights/../x")),
            std::path::PathBuf::from("/d/Highlights/x")
        );
    }

    #[test]
    fn picks_offered_start_with_the_page_shown() {
        let s = c("https://www.instagram.com/stories/nasa/").unwrap();
        assert_eq!(
            scopes_for(&s),
            vec![Scope::Stories, Scope::Profile, Scope::Highlights]
        );
        let r = c("https://www.reddit.com/user/spez/").unwrap();
        assert_eq!(scopes_for(&r), vec![Scope::Profile]);
    }
}
