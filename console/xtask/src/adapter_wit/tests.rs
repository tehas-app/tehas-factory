use super::*;
use std::path::PathBuf;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A ports crate in small: a site, one handle with a supertrait, and the
/// shapes of type the ports use.
const SITE: &str = r#"
/// One realm's supplier.
pub trait Site: Send + Sync {
    /// The realms this site serves.
    fn realms(&self) -> &[Realm];
    /// A people handle.
    fn people(&self, by: &Actor, caller: Caller) -> Got<Box<dyn People + Send>>;
    /// Calls by caller.
    fn meter(&self) -> Vec<MeterRow>;
}
"#;

const PEOPLE: &str = r#"
use crate::ids::opaque;

/// What a handle met.
pub trait Reports {
    /// The reports since the last take.
    fn take_reports(&mut self) -> Got<Vec<Report>>;
}

/// People, of one realm.
pub trait People: Reports {
    /// Who this handle acts as.
    fn me(&mut self) -> Got<Person>;
    /// How many people, at most.
    fn count(&mut self, since: At) -> Got<u64>;
    /// Whether a login names a group.
    fn is_group(&mut self, name: &Login, also: &[Login]) -> Got<bool>;
    /// A secret only core holds.
    fn token(&mut self) -> Got<Token>;
}

/// A person.
#[derive(Debug)]
#[non_exhaustive]
pub struct Person {
    /// Their name, folded.
    pub login: Login,
    /// None for a deleted account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<AccountId>,
    /// The posts, at most.
    pub posts: NonZeroU32,
    /// The stars, any number.
    pub stars: NonZeroU64,
    /// Their kind.
    pub r#type: Kind,
    /// Pairs.
    pub pairs: Vec<(Login, bool)>,
}

/// What kind of account.
pub enum Kind {
    /// A person.
    Person,
    /// The site does not say.
    #[serde(other)]
    Unknown,
}

/// Which realm.
pub enum Realm {
    /// The code host's.
    CodeHost,
    /// The issues'.
    Issues,
}

/// Who a handle acts as.
pub enum Actor {
    /// The factory, narrowed.
    Ours(Kind),
    /// A person, by key.
    Person(Login),
    /// No credential.
    Anonymous,
}

/// What stopped a call.
pub enum Outcome {
    /// Not there.
    NotFound,
    /// Out of budget.
    Spent {
        /// When it has budget again.
        until: At,
    },
}

/// One kind of outcome a handle met.
pub struct Report {
    /// What stopped them.
    pub outcome: Outcome,
    /// How many calls.
    pub calls: u32,
}

/// A caller's name.
pub struct Caller(&'static str);

/// Seconds since the epoch.
pub struct At(i64);

opaque!(
    /// A name, folded.
    Login
);

checked!(
    /// The supplier's stable id.
    AccountId,
    "account id",
    is_account_id
);

/// A value, or the outcome that stopped it.
pub type Got<T> = Result<T, Outcome>;

/// A credential.
pub struct Token(String);

#[cfg(test)]
mod tests {
    /// Never in the world.
    pub struct Hidden;
}
"#;

const SMALL: World = World {
    handles: &[("People", "people")],
    site: &["realms"],
    cores: &[("People", "token")],
    later: &[],
    held_cases: &[],
    imports: &["outcome"],
};

fn small() -> String {
    render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.to_string()),
        ],
    )
    .unwrap()
}

/// The lines of `text` from the one that starts `from` to the first after
/// it that is `}` at the same indent.
fn block(text: &str, from: &str) -> String {
    let start = text
        .find(from)
        .unwrap_or_else(|| panic!("no {from:?} in:\n{text}"));
    let indent = text[..start].rsplit('\n').next().unwrap_or("").to_string();
    let rest = &text[start..];
    let end = rest
        .find(&format!("\n{indent}}}"))
        .unwrap_or_else(|| panic!("{from:?} does not close in:\n{text}"));
    rest[..end + indent.len() + 2].to_string()
}

#[test]
fn the_committed_adapter_wit_is_what_adapter_wit_writes() {
    let want = generate(&root()).unwrap();
    let have = std::fs::read_to_string(root().join(OUT)).unwrap_or_default();
    assert!(
        have == want,
        "{OUT} is not what console/ports makes: run `cargo xtask adapter-wit --root .` and commit it"
    );
}

#[test]
fn the_world_is_tehas_adapter_and_imports_its_type_owner_alone() {
    let text = small();
    assert!(
        text.contains(&format!("\npackage {};\n", package())),
        "{text}"
    );
    assert!(package().ends_with(":adapter@3.1.0"), "{}", package());
    assert_eq!(
        block(&text, "world adapter {"),
        "world adapter {\n  import outcome;\n  export site;\n  export credential;\n}"
    );
}

#[test]
fn the_world_imports_what_it_lists_in_order() {
    let text = render(
        &World {
            imports: &["outcome", "http", "log"],
            ..SMALL
        },
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.to_string()),
        ],
    )
    .expect("the small world renders");
    assert_eq!(
        block(&text, "world adapter {"),
        "world adapter {\n  import outcome;\n  import http;\n  import log;\n  export site;\n  export credential;\n}"
    );
}

#[test]
fn a_struct_is_a_record_with_its_docs_and_kebab_names() {
    let text = small();
    assert_eq!(
        block(&text, "record person {"),
        "record person {\n\
         \x20   /// Their name, folded.\n\
         \x20   login: login,\n\
         \x20   /// None for a deleted account.\n\
         \x20   id: option<account-id>,\n\
         \x20   /// The posts, at most.\n\
         \x20   posts: u32,\n\
         \x20   /// The stars, any number.\n\
         \x20   stars: string,\n\
         \x20   /// Their kind.\n\
         \x20   %type: kind,\n\
         \x20   /// Pairs.\n\
         \x20   pairs: list<tuple<login, bool>>,\n\
         \x20 }"
    );
    assert!(
        text.contains("  /// A person.\n  record person {"),
        "{text}"
    );
}

#[test]
fn a_unit_enum_is_an_enum_and_one_that_may_grow_carries_unknown() {
    let text = small();
    assert_eq!(
        block(&text, "enum kind {"),
        "enum kind {\n\
         \x20   /// A person.\n\
         \x20   person,\n\
         \x20   /// The site does not say.\n\
         \x20   unknown,\n\
         \x20 }"
    );
    assert!(text.contains("enum realm {\n    /// The code host's.\n    code-host,"));
}

#[test]
fn an_enum_with_content_is_a_variant_and_a_case_of_fields_its_own_record() {
    let text = small();
    assert_eq!(
        block(&text, "variant actor {"),
        "variant actor {\n\
         \x20   /// The factory, narrowed.\n\
         \x20   ours(kind),\n\
         \x20   /// A person, by key.\n\
         \x20   person(login),\n\
         \x20   /// No credential.\n\
         \x20   anonymous,\n\
         \x20 }"
    );
    assert!(text.contains("    spent(outcome-spent),\n"), "{text}");
    assert_eq!(
        block(&text, "record outcome-spent {"),
        "record outcome-spent {\n\
         \x20   /// When it has budget again.\n\
         \x20   until: at,\n\
         \x20 }"
    );
}

#[test]
fn an_id_and_a_newtype_are_aliases_of_what_they_hold() {
    let text = small();
    assert!(text.contains("  /// A name, folded.\n  type login = string;\n"));
    assert!(text.contains("  /// The supplier's stable id.\n  type account-id = string;\n"));
    assert!(text.contains("  /// Seconds since the epoch.\n  type at = s64;\n"));
    assert!(text.contains("  /// A caller's name.\n  type caller = string;\n"));
}

#[test]
fn no_u64_crosses_a_number_past_u32_is_its_decimal_text() {
    let text = small();
    assert!(!text.contains("u64"), "{text}");
    assert!(text.contains("count: func(since: at) -> result<string, outcome>;"));
}

#[test]
fn a_handle_is_a_resource_the_site_opens_with_its_supertraits_methods() {
    let text = small();
    assert_eq!(
        block(&text, "resource people {"),
        "resource people {\n\
         \x20   /// A people handle.\n\
         \x20   open: static func(by: actor, caller: caller) -> result<people, outcome>;\n\
         \x20   /// The reports since the last take.\n\
         \x20   take-reports: func() -> list<report>;\n\
         \x20   /// Who this handle acts as.\n\
         \x20   me: func() -> result<person, outcome>;\n\
         \x20   /// How many people, at most.\n\
         \x20   count: func(since: at) -> result<string, outcome>;\n\
         \x20   /// Whether a login names a group.\n\
         \x20   is-group: func(name: login, also: list<login>) -> result<bool, outcome>;\n\
         \x20 }"
    );
    assert!(text.contains("  /// The realms this site serves.\n  realms: func() -> list<realm>;\n"));
}

/// A site with a second handle, whose trait stands on the first's: the
/// write handle beside its read handle, as the world's tickets are.
const SITE_WRITE: &str = r#"
/// One realm's supplier.
pub trait Site: Send + Sync {
    /// The realms this site serves.
    fn realms(&self) -> &[Realm];
    /// A people handle.
    fn people(&self, by: &Actor, caller: Caller) -> Got<Box<dyn People + Send>>;
    /// A writer handle.
    fn writer(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Writer + Send>>;
    /// Calls by caller.
    fn meter(&self) -> Vec<MeterRow>;
}
"#;

/// The people port's writes, on the reads' trait.
const WRITER: &str = r#"
/// The people port's writes.
pub trait Writer: People {
    /// Write a note.
    fn note(&mut self, who: &Login, text: String) -> Got<bool>;
}
"#;

/// A write resource holds its own trait's methods alone: the read handle
/// it stands beside owns its trait, so the chain stops at a handle, and
/// `take-reports` comes from the site's template once, never through a
/// chain (Q-12).
#[test]
fn a_write_resource_holds_its_own_methods_beside_its_read_handle() {
    let text = render(
        &World {
            handles: &[("People", "people"), ("Writer", "writer")],
            ..SMALL
        },
        &[
            ("site.rs".to_string(), SITE_WRITE.to_string()),
            ("people.rs".to_string(), format!("{PEOPLE}\n{WRITER}")),
        ],
    )
    .unwrap();
    assert_eq!(
        block(&text, "resource writer {"),
        "resource writer {\n\
         \x20   /// A writer handle.\n\
         \x20   open: static func(by: actor, caller: caller) -> result<writer, outcome>;\n\
         \x20   /// The reports since the last take.\n\
         \x20   take-reports: func() -> list<report>;\n\
         \x20   /// Write a note.\n\
         \x20   note: func(who: login, text: string) -> result<bool, outcome>;\n\
         \x20 }"
    );
    // The reads' methods stay with the read resource, and `take-reports`
    // is the template's once for each, never twice through the chain.
    assert_eq!(text.matches("take-reports: func()").count(), 2, "{text}");
    assert_eq!(text.matches("me: func()").count(), 1, "{text}");
}

/// The ports make a write handle beside the read it pairs with.
#[test]
fn the_ports_make_a_write_handle_beside_the_read_it_pairs_with() {
    assert_eq!(
        PORTS.handles,
        [
            ("Identity", "identity"),
            ("Tickets", "tickets"),
            ("TicketWrites", "ticket_writes"),
            ("Blueprints", "blueprints"),
            ("BlueprintWrites", "blueprint_writes"),
            ("CodeHost", "code_host"),
            ("CodeHostWrites", "code_host_writes"),
            ("Board", "board"),
            ("Runs", "runs"),
        ]
    );
    let text = generate(&root()).unwrap();
    for (_, name) in PORTS.handles {
        let opened = block(&text, &format!("resource {} {{", name.replace('_', "-")));
        let fns: Vec<&str> = opened
            .lines()
            .map(str::trim)
            .filter(|l| l.contains("func("))
            .collect();
        assert!(
            fns[0].starts_with("open: static func(by: actor, caller: caller)"),
            "{name}: {}",
            fns[0]
        );
        assert!(
            fns[1].starts_with("take-reports: func() -> list<report>"),
            "{name}: {}",
            fns[1]
        );
    }
    // The write resources hold none of the reads.
    let writes = block(&text, "resource ticket-writes {");
    for read in ["cite:", "link:", "ticket:", "marks:", "notes:", "list:"] {
        assert!(
            !writes.lines().any(|l| l.trim().starts_with(read)),
            "{read} is in the write resource:\n{writes}"
        );
    }
    let writes = block(&text, "resource blueprint-writes {");
    for read in ["cite:", "link:", "blueprint:", "comments:", "fetch:"] {
        assert!(
            !writes.lines().any(|l| l.trim().starts_with(read)),
            "{read} is in the write resource:\n{writes}"
        );
    }
    let writes = block(&text, "resource code-host-writes {");
    for read in [
        "cite:",
        "link:",
        "facts:",
        "change:",
        "download:",
        "archive:",
        "remote:",
    ] {
        assert!(
            !writes.lines().any(|l| l.trim().starts_with(read)),
            "{read} is in the write resource:\n{writes}"
        );
    }
}

/// The real ports: the board holds `Board`'s joined reads in the trait's
/// order, and `as_blockers`, which the ports provide, crosses as the rest
/// do: an adapter that serves the board answers it, and one that leaves
/// the board to the host's `Join` refuses `open` alone.
#[test]
fn the_ports_board_holds_its_joined_reads_and_the_provided_as_blockers() {
    let text = generate(&root()).unwrap();
    let board = block(&text, "resource board {");
    let fns: Vec<&str> = board
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("func("))
        .collect();
    assert_eq!(
        fns,
        [
            "open: static func(by: actor, caller: caller) -> result<board, outcome>;",
            "take-reports: func() -> list<report>;",
            "open-work: func(ask: board-ask, bound: bound) -> result<open-work, outcome>;",
            "work-item: func(key: ticket-key, ask: board-ask) -> result<work-item, outcome>;",
            "work-items: func(keys: list<ticket-key>, ask: board-ask) -> list<tuple<ticket-key, result<work-item, outcome>>>;",
            "closed-work: func(ask: board-ask, since: at, bound: bound) -> result<whole-tuple-ticket-key-result-work-item-outcome, outcome>;",
            "target-work: func(ask: board-ask, target: target-id, bound: bound) -> result<whole-tuple-ticket-key-result-work-item-outcome, outcome>;",
            "open-changes: func(ask: change-ask, bound: bound) -> result<whole-change-item, outcome>;",
            "as-blockers: func(numbers: list<string>) -> list<tuple<string, result<blocker, outcome>>>;",
        ]
    );
}

/// The real ports: the code host's `download` and `archive` are sinks,
/// its `remote` answers the URL alone, and its write that sends files
/// names them by sum, the bytes read through `blobs`, which the world
/// imports last.
#[test]
fn the_ports_code_host_streams_as_sinks_and_its_writes_read_blobs() {
    assert!(PORTS.later.iter().all(|(handle, _)| *handle != "CodeHost"));
    assert_eq!(PORTS.imports, ["outcome", "http", "log", "blobs"]);
    let text = generate(&root()).unwrap();
    let reads = block(&text, "resource code-host {");
    for line in [
        "    download: func(tag: tag-name, file: file-name, limit: string) -> result<outbound, outcome>;\n",
        "    archive: func(at: commit-id, limit: string) -> result<outbound, outcome>;\n",
        "    remote: func(access: access) -> result<git-remote, outcome>;\n",
    ] {
        assert!(reads.contains(line), "{line} is not in:\n{reads}");
    }
    let writes = block(&text, "resource code-host-writes {");
    let line = "    propose: func(p: proposal) -> result<proposed, applied-proposal-part>;\n";
    assert!(writes.contains(line), "{line} is not in:\n{writes}");
    assert_eq!(
        writes.matches(BLOBS_DOCS.lines().next().unwrap()).count(),
        1
    );
    assert!(
        text.contains("  import log;\n  import blobs;\n  export site;\n"),
        "{text}"
    );
    assert!(!text.contains("git-credential"), "a credential crosses");
}

/// The files a write sends, a `&dyn Blobs` argument, are not written: the
/// adapter reads them through `blobs`, and the docs say so after its own.
/// A world that imports no `blobs` has no way to read them.
#[test]
fn a_write_that_sends_files_reads_them_through_blobs() {
    const NOTE: &str = "fn count(&mut self, since: At) -> Got<u64>;";
    const SEND: &str = "fn count(&mut self, since: At, files: &dyn Blobs) -> Got<u64>;";
    const BLOBS: &str = "/// Files by sum.\npub trait Blobs {\n    /// The bytes.\n    fn open(&self, sum: &At) -> Option<Vec<u8>>;\n}\n";
    let sources = |people: String| {
        vec![
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), people),
            ("extra.rs".to_string(), BLOBS.to_string()),
        ]
    };
    let world = World {
        imports: &["outcome", "blobs"],
        ..SMALL
    };
    let text = render(&world, &sources(PEOPLE.replace(NOTE, SEND))).unwrap();
    assert!(
        text.contains(
            "    /// How many people, at most.\n\
             \x20   ///\n\
             \x20   /// Its files are not arguments: the adapter reads them through `blobs`, by\n\
             \x20   /// the sums the call names, while the call is in flight (10.2).\n\
             \x20   count: func(since: at) -> result<string, outcome>;\n"
        ),
        "{text}"
    );
    assert!(!small().contains("blobs"), "{}", small());
    let err = render(&SMALL, &sources(PEOPLE.replace(NOTE, SEND))).unwrap_err();
    assert!(err.contains("imports no blobs"), "{err}");
    // A writer is a sink, never the files: `&mut dyn Blobs` has no WIT.
    let err = render(
        &world,
        &sources(PEOPLE.replace(NOTE, &SEND.replace("&dyn", "&mut dyn"))),
    )
    .unwrap_err();
    assert!(err.contains("no WIT"), "{err}");
}

/// A `Remote` holds a credential, so it crosses as its URL alone: the
/// host fills the credential (10.2), and no secret crosses.
#[test]
fn a_remote_crosses_as_its_url() {
    const ME: &str = "fn me(&mut self) -> Got<Person>;";
    const REMOTE: &str = "\
/// Where git goes, and a credential.
pub struct Remote {
    /// The remote.
    pub url: GitRemote,
    /// The credential.
    pub with: Option<Token>,
}

opaque!(
    /// A git URL.
    GitRemote
);
";
    let text = render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            (
                "people.rs".to_string(),
                PEOPLE.replace(ME, "fn me(&mut self) -> Got<Remote>;"),
            ),
            ("extra.rs".to_string(), REMOTE.to_string()),
        ],
    )
    .unwrap();
    assert!(
        text.contains("    me: func() -> result<git-remote, outcome>;\n"),
        "{text}"
    );
    assert!(text.contains("  type git-remote = string;\n"), "{text}");
    assert!(!text.contains("record remote"), "{text}");
    assert!(!text.contains("token"), "{text}");
}

/// The real ports: `BlueprintWrites::open` is written `open-blueprint`,
/// and `Blueprints::fetch` is a sink that answers the request, so the
/// site uses `outbound` from `http`.
#[test]
fn the_ports_blueprints_open_by_name_and_fetch_as_a_sink() {
    let text = generate(&root()).unwrap();
    let writes = block(&text, "resource blueprint-writes {");
    assert!(
        writes.contains(
            "    open-blueprint: func(new: new-blueprint) -> result<posted-blueprint-no, outcome>;\n"
        ),
        "{writes}"
    );
    let reads = block(&text, "resource blueprints {");
    assert!(
        reads.contains(
            "    fetch: func(a: attachment-id, limit: string) -> result<outbound, outcome>;\n"
        ),
        "{reads}"
    );
    let site = block(&text, "interface site {");
    assert!(site.contains("  use http.{outbound};\n"), "{site}");
}

/// A sink, a `&mut dyn Write` argument, is not written: the method answers
/// the request to make, from `http`, and the docs say so after its own.
#[test]
fn a_sink_answers_the_request_the_host_sends() {
    const SINK: &str = "fn count(&mut self, since: At) -> Got<u64>;";
    const FETCH: &str =
        "fn fetch(&mut self, who: &Login, limit: u64, into: &mut dyn std::io::Write) -> Did;";
    const DID: &str = "/// Done, or why not.\npub type Did = Result<(), Outcome>;\n";
    let world = World {
        imports: &["outcome", "http"],
        ..SMALL
    };
    let text = render(
        &world,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.replace(SINK, FETCH)),
            ("extra.rs".to_string(), DID.to_string()),
        ],
    )
    .unwrap();
    assert!(
        text.contains(
            "    /// How many people, at most.\n\
             \x20   ///\n\
             \x20   /// A sink: the adapter answers the request that fetches the bytes, and the\n\
             \x20   /// host sends it through the gate on the call's route and streams the\n\
             \x20   /// answer to the caller (10.2). The component never holds the bytes.\n\
             \x20   fetch: func(who: login, limit: string) -> result<outbound, outcome>;\n"
        ),
        "{text}"
    );
    assert!(text.contains("  use http.{outbound};\n"), "{text}");
    // Without a sink the site uses nothing of http.
    assert!(!small().contains("use http"));
    // A world that imports no http has no request to answer with.
    let err = render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.replace(SINK, FETCH)),
            ("extra.rs".to_string(), DID.to_string()),
        ],
    )
    .unwrap_err();
    assert!(err.contains("imports no http"), "{err}");
    // A sink answers Did alone.
    let err = render(
        &world,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            (
                "people.rs".to_string(),
                PEOPLE.replace(SINK, &FETCH.replace("-> Did", "-> Got<bool>")),
            ),
        ],
    )
    .unwrap_err();
    assert!(err.contains("a sink answers Did"), "{err}");
}

/// A write trait's `open` is the constructor's name: it is written
/// `open-<item>`, the trait's name less `Writes`.
#[test]
fn a_method_named_open_is_written_for_what_it_opens() {
    let text = render(
        &World {
            handles: &[("People", "people"), ("Writer", "writer")],
            ..SMALL
        },
        &[
            ("site.rs".to_string(), SITE_WRITE.to_string()),
            (
                "people.rs".to_string(),
                format!(
                    "{PEOPLE}\n{}",
                    WRITER.replace(
                        "/// Write a note.\n    fn note(&mut self, who: &Login, text: String) -> Got<bool>;",
                        "/// Open a page.\n    fn open(&mut self, who: &Login) -> Got<bool>;"
                    )
                ),
            ),
        ],
    )
    .unwrap();
    let writer = block(&text, "resource writer {");
    assert!(
        writer.contains("    open-writer: func(who: login) -> result<bool, outcome>;\n"),
        "{writer}"
    );
    assert_eq!(writer.matches("    open:").count(), 1, "{writer}");
    let text = render(
        &World {
            handles: &[("People", "people"), ("PageWrites", "writer")],
            ..SMALL
        },
        &[
            ("site.rs".to_string(), SITE_WRITE.replace("dyn Writer", "dyn PageWrites")),
            (
                "people.rs".to_string(),
                format!(
                    "{PEOPLE}\n{}",
                    WRITER
                        .replace("pub trait Writer", "pub trait PageWrites")
                        .replace(
                            "/// Write a note.\n    fn note(&mut self, who: &Login, text: String) -> Got<bool>;",
                            "/// Open a page.\n    fn open(&mut self, who: &Login) -> Got<bool>;"
                        )
                ),
            ),
        ],
    )
    .unwrap();
    assert!(
        text.contains("    open-page: func(who: login) -> result<bool, outcome>;\n"),
        "{text}"
    );
}

#[test]
fn what_core_answers_and_what_the_world_does_not_hold_stay_out() {
    let text = small();
    for absent in ["token", "meter", "meter-row", "hidden"] {
        assert!(
            !text.contains(&format!("{absent}:")) && !text.contains(&format!(" {absent} {{")),
            "{absent} is in:\n{text}"
        );
    }
}

/// The world's site holds `Site`'s own answers, and its deadline is the
/// host's: `until` is listed with what core answers, never written.
#[test]
fn the_ports_site_holds_its_meter_and_names_and_leaves_until_to_the_host() {
    assert_eq!(
        PORTS.site,
        [
            "configure_instance",
            "realms",
            "meter",
            "mark_name",
            "marker_text",
            "names_in",
            "project_of",
            "page",
            "holds_marker",
            "commit_email",
        ],
        "the site's own answers, the naming of the instance first"
    );
    assert!(PORTS.cores.contains(&("Site", "until")));
    // How a merge lands the host reads from the component's exports:
    // the world never asks it of a component.
    assert!(PORTS.cores.contains(&("CodeHostWrites", "merges_as")));
    assert!(
        !generate(&root()).unwrap().contains("merges-as"),
        "the world holds merges-as"
    );
    let text = generate(&root()).unwrap();
    let site = block(&text, "interface site {");
    for line in [
        "  configure-instance: func(words: instance-words);\n",
        "  meter: func() -> list<meter-row>;\n",
        "  mark-name: func(mark: mark) -> string;\n",
        "  marker-text: func(marker: marker) -> string;\n",
        "  names-in: func(text: string) -> list<named>;\n",
        "  project-of: func(remote: git-remote) -> option<project-name>;\n",
        "  page: func(page: site-page) -> option<web-link>;\n",
        "  holds-marker: func(text: string) -> bool;\n",
        "  commit-email: func(who: account) -> option<string>;\n",
    ] {
        assert!(site.contains(line), "{line} is not in:\n{site}");
    }
    // The doc lines may say the word: the world's own lines may not.
    let mut own = site.lines().filter(|l| !l.trim_start().starts_with("///"));
    assert!(!own.any(|l| l.contains("until")), "until is in:\n{site}");
}

#[test]
fn the_site_uses_the_types_it_names_from_the_type_owner() {
    let text = small();
    assert!(
        text.contains(
            "  use outcome.{actor, at, caller, login, outcome, person, realm, report};\n"
        ),
        "{text}"
    );
}

#[test]
fn a_type_it_cannot_write_is_an_error_naming_it() {
    let bad = "pub trait People: Reports {\n    /// A map.\n    fn map(&mut self) -> Got<HashMap<Login, u32>>;\n}\n";
    let err = render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            (
                "people.rs".to_string(),
                PEOPLE.replace("pub trait People: Reports {", "pub trait Gone {"),
            ),
            ("bad.rs".to_string(), bad.to_string()),
        ],
    )
    .unwrap_err();
    assert!(err.contains("HashMap"), "{err}");
    let err = render(
        &World {
            handles: &[("Nobody", "nobody")],
            ..SMALL
        },
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.to_string()),
        ],
    )
    .unwrap_err();
    assert!(err.contains("Nobody"), "{err}");
}

#[test]
fn the_ports_world_parses_as_wit() {
    // With the files written by hand beside it, which the world imports.
    let mut text = generate(&root()).unwrap();
    let dir = root().join(OUT);
    let dir = dir.parent().unwrap();
    let mut hand: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "wit") && !p.ends_with(OUT))
        .collect();
    hand.sort();
    assert!(!hand.is_empty(), "no WIT written by hand beside {OUT}");
    for path in hand {
        text.push('\n');
        text.push_str(&std::fs::read_to_string(&path).unwrap());
    }
    wit_parser::Resolve::new()
        .push_str(OUT, &text)
        .unwrap_or_else(|e| panic!("{OUT} does not parse: {e:?}\n{text}"));
    parses("small.wit", &small(), "the small world does not parse");
}

/// A rendered text, resolved alone: the world names the credential
/// interface, whose home is the file beside it in the real directory, so
/// the empty shape of it is written into the same document first.
fn parses(name: &str, text: &str, why: &str) {
    let whole = format!("{}\ninterface credential {{}}\n", text);
    wit_parser::Resolve::new()
        .push_str(name, &whole)
        .unwrap_or_else(|e| panic!("{why}: {e:?}\n{whole}"));
}

fn with(extra: &str) -> Result<String, String> {
    render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.to_string()),
            ("extra.rs".to_string(), extra.to_string()),
        ],
    )
}

#[test]
fn a_type_defined_twice_is_an_error_when_the_world_reaches_it() {
    let err = with("/// Another.\npub struct Login(u32);\n").unwrap_err();
    assert!(err.contains("Login is defined twice"), "{err}");
    // One the world does not reach may be defined twice.
    let text = with("pub struct MeterRow;\n").unwrap();
    assert_eq!(text, small());
}

#[test]
fn a_test_modules_types_are_not_the_ports() {
    let text = with("#[cfg(test)]\nmod tests {\n    pub struct Login(u32);\n}\n").unwrap();
    assert_eq!(text, small());
}

#[test]
fn a_blank_doc_line_stays_a_bare_doc_line() {
    let text = render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            (
                "people.rs".to_string(),
                PEOPLE.replace(
                    "/// What kind of account.",
                    "/// What kind.\n///\n/// Of account.",
                ),
            ),
        ],
    )
    .unwrap();
    assert!(
        text.contains("  /// What kind.\n  ///\n  /// Of account.\n  enum kind {"),
        "{text}"
    );
}

fn people_with(from: &str, to: &str, extra: &str) -> Result<String, String> {
    render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.replace(from, to)),
            ("extra.rs".to_string(), extra.to_string()),
        ],
    )
}

const GENERIC: &str = "\
/// Some of a list.
pub struct Took<T> {
    /// Them.
    pub items: Vec<T>,
    /// More wait.
    pub more: bool,
}

/// All of a list.
pub struct Whole<T>(Vec<T>);
";

#[test]
fn a_generic_type_is_written_once_for_each_use_named_by_its_arguments() {
    let text = people_with(
        "fn me(&mut self) -> Got<Person>;",
        "fn me(&mut self) -> Got<Took<Person>>;\n    /// All.\n    fn all(&mut self) -> Got<Whole<Login>>;",
        GENERIC,
    )
    .unwrap();
    assert_eq!(
        block(&text, "record took-person {"),
        "record took-person {\n\
         \x20   /// Them.\n\
         \x20   items: list<person>,\n\
         \x20   /// More wait.\n\
         \x20   more: bool,\n\
         \x20 }"
    );
    assert!(
        text.contains("  /// Some of a list.\n  record took-person {"),
        "{text}"
    );
    assert!(
        text.contains("  /// All of a list.\n  type whole-login = list<login>;\n"),
        "{text}"
    );
    assert!(
        text.contains("me: func() -> result<took-person, outcome>;"),
        "{text}"
    );
    assert!(
        text.contains("all: func() -> result<whole-login, outcome>;"),
        "{text}"
    );
    parses("generic.wit", &text, "the generic world does not parse");
}

#[test]
fn a_generic_type_without_its_arguments_has_no_wit() {
    let err = people_with(
        "fn me(&mut self) -> Got<Person>;",
        "fn me(&mut self) -> Got<Took>;",
        GENERIC,
    )
    .unwrap_err();
    assert!(err.contains("generic"), "{err}");
}

#[test]
fn a_type_generic_over_a_lifetime_alone_has_no_wit() {
    let err = people_with(
        "fn me(&mut self) -> Got<Person>;",
        "fn me(&mut self) -> Got<Lent>;",
        "/// A borrowed name.\npub struct Lent<'a> {\n    /// It.\n    pub name: &'a str,\n}\n",
    )
    .unwrap_err();
    assert!(err.contains("generic"), "{err}");
}

#[test]
fn a_number_is_its_decimal_text() {
    let text = people_with(
        "fn count(&mut self, since: At) -> Got<u64>;",
        "fn count(&mut self, since: At, no: ChangeNo) -> Got<u64>;",
        "number!(\n    /// A change's number.\n    ChangeNo\n);\n",
    )
    .unwrap();
    assert!(
        text.contains("  /// A change's number.\n  type change-no = string;\n"),
        "{text}"
    );
}

#[test]
fn a_type_the_crate_keeps_to_itself_is_no_port_type() {
    let text = with("pub(crate) struct Login(u32);\nstruct Person;\n").unwrap();
    assert_eq!(text, small());
}

#[test]
fn the_ports_are_lib_rs_and_the_modules_it_re_exports_whole() {
    let file = |name: &str, text: &str| (name.to_string(), text.to_string());
    let kept = exported(vec![
        file("a.rs", "pub struct A;"),
        file("b.rs", "pub struct B;"),
        file("fake/mod.rs", "pub struct State;"),
        file("laws.rs", "pub struct Law;"),
        file(
            "lib.rs",
            "mod a;\nmod b;\npub mod fake;\npub mod laws;\npub use a::*;\nuse b::*;\npub use laws::Law;\n",
        ),
    ])
    .unwrap();
    let names: Vec<&str> = kept.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["a.rs", "lib.rs"]);
    assert!(exported(vec![file("a.rs", "")]).is_err());
}

#[test]
fn a_type_that_holds_itself_is_written_again_without_the_cases_that_do() {
    let note = "\
/// A note.
pub enum Note {
    /// Plain.
    Plain(Login),
    /// Bare, with what it read.
    Bare {
        /// What it read.
        read: Option<Box<Note>>,
    },
    /// Not known.
    Unknown,
}
";
    let text = people_with(
        "fn me(&mut self) -> Got<Person>;",
        "fn me(&mut self) -> Got<Note>;",
        note,
    )
    .unwrap();
    assert_eq!(
        block(&text, "variant note-inner {"),
        "variant note-inner {\n\
         \x20   /// Plain.\n\
         \x20   plain(login),\n\
         \x20   /// Not known.\n\
         \x20   unknown,\n\
         \x20 }"
    );
    assert!(text.contains("    bare(note-bare),\n"), "{text}");
    assert!(text.contains("    read: option<note-inner>,\n"), "{text}");
    parses("note.wit", &text, "the note world does not parse");
}

#[test]
fn a_method_not_in_the_world_yet_stays_out() {
    let text = render(
        &World {
            later: &[("People", "is_group")],
            ..SMALL
        },
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.to_string()),
        ],
    )
    .unwrap();
    assert!(!text.contains("is-group"), "{text}");
    assert!(text.contains("count: func("), "{text}");
}

#[test]
fn the_held_world_holds_against_the_tree() {
    check(&root()).expect("the held world is what the tree renders");
}

/// Copies the tree `from` to `to`.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

#[test]
fn a_stray_byte_in_the_held_world_is_refused_and_the_check_writes_nothing() {
    let d = tehas_core::testdir::TestDir::new("adapter-wit-check");
    copy_tree(&root().join(PORTS_SRC), &d.join(PORTS_SRC));
    let held = d.join(OUT);
    std::fs::create_dir_all(held.parent().unwrap()).unwrap();
    let good = generate(&d).unwrap();
    std::fs::write(&held, format!("{good}\n")).unwrap();
    let e = check(&d).expect_err("a stray byte is refused");
    assert!(e.contains("is not the world the tree renders"), "{e}");
    assert_eq!(
        std::fs::read_to_string(&held).unwrap(),
        format!("{good}\n"),
        "the check never writes"
    );
    std::fs::remove_file(&held).unwrap();
    assert!(check(&d).is_err(), "a missing file is refused");
    assert!(!held.exists(), "the check never writes");
    std::fs::write(&held, &good).unwrap();
    check(&d).expect("the held bytes hold");
}

/// A closed set's one declaration is its enum too: the generator reads
/// `closed_set!` as the enum with the `Unknown` arm the macro writes, so
/// a set declares its closed list and its WIT from the same line (#3325).
#[test]
fn a_closed_set_is_read_as_its_enum_with_its_unknown_arm() {
    let text = r#"
closed_set! {
    /// The moods of a run.
    Mood {
        /// Up.
        Up,
        /// Down.
        Down,
    },
    "A mood this copy does not know.",
}
"#;
    let ports = Ports::read(&[("mood.rs".to_string(), text.to_string())]).unwrap();
    match ports.defs.get("Mood") {
        Some(Def::Enum(e)) => {
            let names: Vec<String> = e.variants.iter().map(|v| v.ident.to_string()).collect();
            assert_eq!(names, ["Up", "Down", "Unknown"]);
        }
        _ => panic!("the closed set declares no enum"),
    }
}

#[test]
fn a_held_case_is_left_out_of_its_enum() {
    let text = render(
        &World {
            held_cases: &[("Kind", "Person")],
            ..SMALL
        },
        &[
            ("site.rs".to_string(), SITE.to_string()),
            ("people.rs".to_string(), PEOPLE.to_string()),
        ],
    )
    .expect("the small world renders");
    assert_eq!(
        block(&text, "enum kind {"),
        "enum kind {\n\
         \x20   /// The site does not say.\n\
         \x20   unknown,\n\
         \x20 }"
    );
}

#[test]
fn the_world_holds_the_runs_handle_and_its_port_name_waits() {
    let text = generate(&root()).unwrap();
    let runs = block(&text, "resource runs {");
    for line in [
        "open: static func(by: actor, caller: caller) -> result<runs, outcome>;",
        "take-reports: func() -> list<report>;",
        "recent: func(filter: run-filter, first: u32) -> result<took-run, outcome>;",
        "run: func(id: run-id) -> result<run, outcome>;",
    ] {
        assert!(runs.contains(line), "{line} in {runs}");
    }
    let port = block(&text, "enum port-name {");
    assert!(!port.contains("    runs,"), "{port}");
    assert!(
        port.trim_end_matches('}').trim_end().ends_with("unknown,"),
        "{port}"
    );
}

#[test]
fn a_method_named_as_its_resource_is_written_list_name() {
    let text = render(
        &SMALL,
        &[
            ("site.rs".to_string(), SITE.to_string()),
            (
                "people.rs".to_string(),
                PEOPLE.replace("fn count(", "fn people("),
            ),
        ],
    )
    .expect("the small world renders");
    let people = block(&text, "resource people {");
    assert!(
        people.contains("    list-people: func(since: at) -> "),
        "{people}"
    );
    assert!(!people.contains("    people: func("), "{people}");
}
