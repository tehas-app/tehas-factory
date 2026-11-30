//! The grants a plugin may ask for, and nothing else.
//!
//! The standard's §5 says it plainly (`tehas-standard` `v3/plugins.md:214-216`):
//! "A plugin **asks** by name in `asks`; a grant gives a value only on a
//! host. Names are `name` or `name:<value>`. A host refuses a name it does
//! not know." Its conformance rule (`:20-23`) reads a plain statement of what
//! a host does as a MUST, so refusing an unknown name is required, not
//! courteous: a manifest that asks `weather:` must fail here rather than
//! install and be granted nothing in silence.
//!
//! What a name *earns* is decided elsewhere. Nothing is granted from a
//! manifest (`docs/specs/2026-11-25-plugins-2.0.0-operator.md:841-848`): for
//! our own plugins the signed vetted entry is the grant, and for a
//! third-party plugin a person approves each destination by name. This module
//! only knows the words, so that a plugin's author learns the difference
//! before the host runs anything.
//!
//! The list is the standard's §5, common and admin-given, plus the two the
//! operator's own specs add. §5 `:228` says a host may add its own and lists
//! them in its spec; these are ours, and the provenance of every name is the
//! comment beside it. `view:<id>` and `skill:<id>` are host additions, not
//! §5 names: `docs/specs/2026-11-21-plugins-v2.md:65,68` and
//! `docs/specs/2026-11-21-plugins-v2-chats.md:49`. The standard lists
//! neither, which it is wrong about and has been told. `frame` is a host
//! addition too, as §5 and §12 let a host make: the floating spec's 6.5
//! (`docs/specs/2026-11-25-plugins-operator-floating.md`, revision 10,
//! decision 84). The manifest asks it bare; the pages are the admin's
//! `frame:<id>=<url>` words, which [`frame_page`] checks.

/// The most characters a parameterised name's value may hold.
const VALUE_MAX: usize = 64;

/// The names with no value on them, each §5's at the line noted.
const PLAIN: [&str; 19] = [
    "product",         // :217
    "history",         // :217
    "files",           // :217
    "cycles",          // :217
    "issues",          // :217
    "pages",           // :217
    "keep",            // :219, a private /state
    "model:images",    // :220-221, a name of its own, not a token count
    "feed:advisories", // :219, and named again below by its shape
    "industry:logs",   // :219
    "view",            // :221
    "menu",            // :221
    "record",          // :222
    "issue:draft",     // :222
    "issue:advisory",  // :235-239
    "net:", // :223, written so by the standard; in 2.1 only an adapter reaches the network (operator :872)
    "http", // :227, an adapter's alone; the manifest's kind decides
    "viewer:login", // :224-227
    "frame", // the host's own, floating 6.5: an outside page, which the admin names
];

/// The most pages one plugin's `frame:` words may give (floating 6.5).
const FRAME_PAGES: usize = 4;

/// The longest a `frame:` URL may be, in bytes (floating 6.5).
const FRAME_URL_MAX: usize = 512;

/// Whether `word` is a grant 2.0 knows. The reason says what a near miss
/// wanted, so `feed:` alone and `feed:mesh` do not come back the same.
pub fn check(word: &str) -> Result<(), String> {
    if PLAIN.contains(&word) {
        return Ok(());
    }
    let Some((front, value)) = word.split_once(':') else {
        return Err(not_a_grant());
    };
    if front == "frame" {
        return Err(
            "frame: a manifest asks frame bare; the pages are the admin's grant, frame:<id>=<url>"
                .to_string(),
        );
    }
    if value.is_empty() {
        return Err(format!("{front}: wants a value after the colon"));
    }
    if value.len() > VALUE_MAX {
        return Err(format!("{front}: its value is over {VALUE_MAX} characters"));
    }
    match front {
        // :220. A token budget for one run.
        "model" if is_number(value) => Ok(()),
        // :221 and 6.3, and this reader's pairing of an entry to its id.
        // `skill:` and `view:` are the host's own, from its v2 specs.
        "action" | "tool" | "view" | "skill" if super::is_action_id(value) => Ok(()),
        // :218. Which feeds exist is the host's and the vetted entry's, so
        // only that the name is a word is checked here.
        "feed" | "live" if is_value(value) => Ok(()),
        // :219.
        "industry" if is_value(value) => Ok(()),
        // :221. No interval grammar exists in either document, so the shape
        // is all the reader can ask for.
        "every" if is_value(value) => Ok(()),
        // :221-222. The one spelled example is `clock:mon-fri@06:00`, so the
        // value may hold an `@` and a `:`.
        "clock" if is_schedule(value) => Ok(()),
        // :222 and :231. The policy an admin attaches to a gate
        // (`hook:before:<event>=<policy>`) is the grant's, never a
        // manifest's, so a `=` in an ask names nothing.
        "hook" if is_hook(value) => Ok(()),
        // :233.
        "phase" if super::is_action_id(value) => Ok(()),
        // :234.
        "answer" if is_value(value) => Ok(()),
        // :648, §14.
        "device" if is_value(value) => Ok(()),
        _ => Err(not_a_grant()),
    }
}

/// Why a word is not a grant. The list is not shown: it is the standard's
/// §5 and the host's own, and a plugin's author reads those, not a host's
/// error text.
fn not_a_grant() -> String {
    "is not a grant 2.0 knows, of the standard's §5 and the host's own list".to_string()
}

/// A value of lower-case letters, digits and `._-`.
fn is_value(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// A token count, as `model:<tokens>` wants.
fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// A schedule: `daily@06:00`, `mon-fri@06:00`.
fn is_schedule(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"@:_-.".contains(&b))
}

/// `<when>:<event>`, as `hook:` wants. Which points exist is part 5's list
/// and the gate's knowledge, so only the shape is here.
fn is_hook(s: &str) -> bool {
    match s.split_once(':') {
        Some((when, event)) => is_value(when) && is_value(event),
        None => false,
    }
}

/// An outside page an admin grants: `frame:<id>=<url>` (floating 6.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FramePage {
    /// The menu label and the route's last part, `/_outside/<id>`.
    pub id: String,
    pub url: String,
    /// Scheme, host and port: what the wrapper's `frame-src` names.
    pub origin: String,
}

/// The `frame:` words of a grants line, each checked by [`frame_page`], at
/// most four and each id once. Other words are not this checker's.
pub fn frame_pages(words: &[&str], domain: &str) -> Result<Vec<FramePage>, String> {
    let mut out: Vec<FramePage> = Vec::new();
    for word in words.iter().filter(|w| w.starts_with("frame:")) {
        let page = frame_page(word, domain)?;
        if out.iter().any(|p| p.id == page.id) {
            return Err(format!("frame:{} is granted twice", page.id));
        }
        out.push(page);
    }
    if out.len() > FRAME_PAGES {
        return Err(format!("frame: at most {FRAME_PAGES} pages"));
    }
    Ok(out)
}

/// One admin `frame:<id>=<url>` word, by floating 6.5's rules. `domain` is
/// `TEHAS_DOMAIN`. Where 6.5 leaves a choice open this takes the narrower
/// one: printable ASCII only, lower-case `https://`, no backslash, and every name
/// under `localhost` refused with it.
pub fn frame_page(word: &str, domain: &str) -> Result<FramePage, String> {
    let Some((id, url)) = word
        .strip_prefix("frame:")
        .and_then(|rest| rest.split_once('='))
    else {
        return Err(format!("{word}: expected frame:<id>=<url>"));
    };
    if !super::is_action_id(id) {
        return Err(format!("{word}: the id is 1 to 16 characters of a-z and -"));
    }
    let origin = frame_origin(url, domain).map_err(|why| format!("frame:{id}: {why}"))?;
    Ok(FramePage {
        id: id.to_string(),
        url: url.to_string(),
        origin,
    })
}

/// The origin of a `frame:` URL, or why the URL is refused.
fn frame_origin(url: &str, domain: &str) -> Result<String, String> {
    if url.len() > FRAME_URL_MAX {
        return Err(format!("the URL is at most {FRAME_URL_MAX} bytes"));
    }
    if !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return Err(
            "the URL is printable ASCII, with no space, control character or \\".to_string(),
        );
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Err("the URL starts https://".to_string());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err("the URL names no user or password".to_string());
    }
    if authority.starts_with('[') {
        return Err("the host is a name, not a literal IP".to_string());
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if let Some(port) = port {
        let ok =
            port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|n| n > 0);
        if !ok {
            return Err("the port is a number from 1 to 65535".to_string());
        }
    }
    if !is_a_label_name(host) {
        return Err("the host is a lower-case ASCII A-label name with no trailing dot".to_string());
    }
    if is_ip_like(host) {
        return Err("the host is a name, not a literal IP".to_string());
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return Err("the host is not localhost".to_string());
    }
    let domain = domain.to_ascii_lowercase();
    if host == domain
        || host.ends_with(&format!(".{domain}"))
        || domain.ends_with(&format!(".{host}"))
    {
        return Err(
            "the host is not TEHAS_DOMAIN, a name under it or a name it sits under".to_string(),
        );
    }
    Ok(format!("https://{authority}"))
}

/// Labels of a-z, 0-9 and `-`, 1 to 63 each and not starting or ending
/// with `-`, at most 253 in all.
fn is_a_label_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// A browser reads a host whose last label is a number as IPv4, `0x7f.1`
/// as much as `127.0.0.1`.
fn is_ip_like(host: &str) -> bool {
    let last = host.rsplit('.').next().unwrap_or_default();
    let hex = last
        .strip_prefix("0x")
        .is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
    hex || last.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::{check, frame_page, frame_pages, PLAIN};

    fn ok(word: &str) {
        assert_eq!(check(word), Ok(()), "{word}");
    }

    fn refused(word: &str) -> String {
        match check(word) {
            Ok(()) => panic!("{word} was accepted"),
            Err(why) => why,
        }
    }

    /// Every name of the list is accepted. The list is the reader's whole
    /// knowledge of what a plugin may ask, so it is checked in full rather
    /// than by samples.
    #[test]
    fn every_name_of_the_list_is_a_grant() {
        for word in PLAIN {
            ok(word);
        }
        for word in [
            "model:2000",
            "action:refresh",
            "tool:find",
            "view:energy",
            "skill:grill",
            "feed:mesh",
            "feed:host",
            "live:cycles",
            "every:1m",
            "clock:daily@06:00",
            "clock:mon-fri@06:00",
            "hook:after:change.offered",
            "hook:before:change.offered",
            "phase:review",
            "answer:review",
            "device:camera",
        ] {
            ok(word);
        }
    }

    /// A name the list does not hold is refused. `feed` with no colon and
    /// `viewer` with no `:login` are the two a plugin's author is likeliest
    /// to write, so they are named here and not left to the general case.
    #[test]
    fn a_name_the_host_does_not_know_is_refused() {
        for word in [
            "weather",
            "wheather",
            "feed",
            "viewer",
            "gate:verify",
            "needs:specs",
        ] {
            assert!(
                refused(word).starts_with("is not a grant"),
                "{word}: {}",
                refused(word)
            );
        }
    }

    /// The near miss that matters: a parameterised name with nothing on it.
    /// `feed:notes` is a grant and `feed:` is not, so a manifest cannot ask
    /// its way to every feed by naming the front alone. The counter-assertion
    /// is in the same test: the bare front is refused where the named feed is
    /// accepted.
    #[test]
    fn a_parameterised_name_needs_its_value() {
        for front in [
            "feed", "live", "every", "model", "action", "skill", "view", "clock",
        ] {
            let bare = format!("{front}:");
            assert!(
                refused(&bare).starts_with(&format!("{front}: wants a value")),
                "{bare}: {}",
                refused(&bare)
            );
        }
        ok("feed:notes");
        ok("model:1000");
        ok("skill:notes");
    }

    /// The value of each parameterised name keeps to its shape, so a stray
    /// word does not become a grant by landing after a colon.
    #[test]
    fn a_parameterised_name_wants_its_value_of_the_right_shape() {
        let not = [
            "model:many",
            "action:Refresh",
            "skill:grill/me",
            "feed:MEsh",
            "phase:1",
        ];
        for word in not {
            assert!(
                refused(word).starts_with("is not a grant"),
                "{word}: {}",
                refused(word)
            );
        }
        let long = format!("every:{}1", "1".repeat(super::VALUE_MAX));
        assert!(refused(&long).starts_with("every: its value"));
    }

    /// A gate's policy belongs to the admin's grant, not to a manifest, and a
    /// point needs both its sides.
    #[test]
    fn a_hook_names_its_point_and_not_its_policy() {
        ok("hook:before:change.offered");
        for word in [
            "hook:before:change.offered=hold",
            "hook:after",
            "hook::change.offered",
            "hook:after:",
        ] {
            assert!(
                refused(word).starts_with("is not a grant"),
                "{word}: {}",
                refused(word)
            );
        }
    }

    /// The two host additions, which the standard omits and the registry
    /// depends on: without them a skills-only plugin asks nothing the host
    /// knows, and a view of its own cannot be asked for at all.
    #[test]
    fn the_host_adds_its_own_names() {
        ok("skill:course");
        ok("skill:levels");
        ok("view:host");
        for word in ["skills:course", "views:host"] {
            assert!(refused(word).starts_with("is not a grant"), "{word}");
        }
    }

    /// `frame` is asked bare. The pages are the admin's, so a manifest that
    /// names one, or a URL, is refused with that reason (floating 6.5).
    #[test]
    fn frame_is_asked_bare() {
        ok("frame");
        for word in [
            "frame:support",
            "frame:support=https://chat.example/tehas",
            "frame:",
        ] {
            assert!(
                refused(word).starts_with("frame: a manifest asks frame bare"),
                "{word}: {}",
                refused(word)
            );
        }
        assert!(refused("frames").starts_with("is not a grant"));
    }

    const DOMAIN: &str = "tehas.example.org";

    fn page_refused(word: &str) -> String {
        match frame_page(word, DOMAIN) {
            Ok(p) => panic!("{word} was accepted as {p:?}"),
            Err(why) => why,
        }
    }

    /// The admin's word: an id and an https URL, read into its parts.
    #[test]
    fn a_frame_page_reads_its_id_and_origin() {
        let p = frame_page("frame:support=https://chat.example/tehas", DOMAIN).unwrap();
        assert_eq!(p.id, "support");
        assert_eq!(p.url, "https://chat.example/tehas");
        assert_eq!(p.origin, "https://chat.example");
        let p = frame_page("frame:help-desk=https://intra:8443/q?a=b#c", DOMAIN).unwrap();
        assert_eq!(p.origin, "https://intra:8443");
        let p = frame_page("frame:x=https://xn--bcher-kva.example", DOMAIN).unwrap();
        assert_eq!(p.origin, "https://xn--bcher-kva.example");
        // The other names of the same site are allowed; only the dashboard's
        // own name, its children and its parents are refused.
        ok_page("frame:a=https://chat.example.org/");
        ok_page("frame:a=https://tehas.example.org.evil/");
    }

    fn ok_page(word: &str) {
        if let Err(why) = frame_page(word, DOMAIN) {
            panic!("{word}: {why}");
        }
    }

    /// The id is a-z and -, 1 to 16 characters.
    #[test]
    fn a_frame_id_keeps_its_shape() {
        ok_page(&format!("frame:{}=https://chat.example/", "a".repeat(16)));
        for word in [
            "frame:=https://chat.example/",
            "frame:Support=https://chat.example/",
            "frame:chat2=https://chat.example/",
            "frame:chat_a=https://chat.example/",
            &format!("frame:{}=https://chat.example/", "a".repeat(17)),
        ] {
            assert!(page_refused(word).contains("the id is 1 to 16"), "{word}");
        }
        for word in ["frame:support", "support=https://chat.example/", "frame"] {
            assert!(page_refused(word).contains("frame:<id>=<url>"), "{word}");
        }
    }

    /// The URL is https only, at most 512 bytes, with no space, control
    /// character, user or password.
    #[test]
    fn a_frame_url_is_https_and_plain() {
        let long = format!("frame:a=https://chat.example/{}", "p".repeat(512 - 21));
        assert_eq!(long.len() - "frame:a=".len(), 512);
        ok_page(&long);
        let over = format!("{long}p");
        assert!(page_refused(&over).contains("at most 512 bytes"));
        for word in [
            "frame:a=http://chat.example/",
            "frame:a=HTTPS://chat.example/",
            "frame:a=//chat.example/",
            "frame:a=chat.example",
        ] {
            assert!(page_refused(word).contains("https://"), "{word}");
        }
        for word in [
            "frame:a=https://chat.example/a b",
            "frame:a=https://chat.example/a\tb",
            "frame:a=https://chat.example/\u{7f}",
            "frame:a=https://chat.example/\\x",
            "frame:a=https://chat.example/\u{e9}",
            // An IDN comes as punycode.
            "frame:a=https://b\u{fc}cher.example/",
        ] {
            assert!(page_refused(word).contains("printable ASCII"), "{word}");
        }
        for word in [
            "frame:a=https://me@chat.example/",
            "frame:a=https://me:pw@chat.example/",
            "frame:a=https://:pw@chat.example/",
        ] {
            assert!(page_refused(word).contains("user or password"), "{word}");
        }
    }

    /// The host is a lower-case A-label name: no IP, no localhost, no
    /// trailing dot, a port only of digits.
    #[test]
    fn a_frame_host_is_a_name() {
        for word in [
            "frame:a=https://127.0.0.1/",
            "frame:a=https://192.0.2.1:8443/",
            "frame:a=https://0x7f.1/",
            "frame:a=https://chat.1/",
            "frame:a=https://[::1]/",
            "frame:a=https://[2001:db8::1]:443/",
        ] {
            assert!(page_refused(word).contains("literal IP"), "{word}");
        }
        for word in [
            "frame:a=https://localhost/",
            "frame:a=https://localhost:3000/",
            "frame:a=https://app.localhost/",
        ] {
            assert!(page_refused(word).contains("localhost"), "{word}");
        }
        for word in [
            "frame:a=https://chat.example./",
            "frame:a=https://Chat.example/",
            "frame:a=https://chat..example/",
            "frame:a=https://-chat.example/",
            "frame:a=https://chat-.example/",
            "frame:a=https://chat_a.example/",
            "frame:a=https:///path",
            &format!("frame:a=https://{}.example/", "a".repeat(64)),
        ] {
            assert!(page_refused(word).contains("A-label"), "{word}");
        }
        for word in [
            "frame:a=https://chat.example:/",
            "frame:a=https://chat.example:0/",
            "frame:a=https://chat.example:65536/",
            "frame:a=https://chat.example:44a/",
        ] {
            assert!(page_refused(word).contains("port"), "{word}");
        }
        ok_page("frame:a=https://chat.example:65535");
        ok_page(&format!("frame:a=https://{}.example/", "a".repeat(63)));
    }

    /// The host is never the dashboard's name, a name under it or one it
    /// sits under.
    #[test]
    fn a_frame_host_is_not_the_dashboards() {
        for word in [
            "frame:a=https://tehas.example.org/",
            "frame:a=https://plugin-panels.tehas.example.org/",
            "frame:a=https://example.org/",
            "frame:a=https://org/",
        ] {
            assert!(page_refused(word).contains("TEHAS_DOMAIN"), "{word}");
        }
        // The domain is compared as a name, whatever its case.
        assert!(frame_page("frame:a=https://example.org/", "Tehas.Example.Org").is_err());
    }

    /// At most 4 pages, each id once. Words of other grants pass by.
    #[test]
    fn a_grants_line_gives_at_most_four_pages() {
        let words = [
            "menu",
            "frame:a=https://a.example/",
            "frame:b=https://b.example/",
            "frame:c=https://c.example/",
            "frame:d=https://d.example/",
        ];
        let pages = frame_pages(&words, DOMAIN).unwrap();
        assert_eq!(
            pages.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c", "d"]
        );
        let mut five = words.to_vec();
        five.push("frame:e=https://e.example/");
        assert_eq!(
            frame_pages(&five, DOMAIN).unwrap_err(),
            "frame: at most 4 pages"
        );
        let twice = ["frame:a=https://a.example/", "frame:a=https://b.example/"];
        assert_eq!(
            frame_pages(&twice, DOMAIN).unwrap_err(),
            "frame:a is granted twice"
        );
        assert!(frame_pages(&["menu", "view"], DOMAIN).unwrap().is_empty());
        assert!(frame_pages(&["frame:a=http://a.example/"], DOMAIN).is_err());
    }
}
