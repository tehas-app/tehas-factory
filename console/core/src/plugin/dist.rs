//! Vetting a plugin's `dist/` before anything runs (plugin spec 2.0.0, part
//! 3; the floating file's part 9, item 3): only known files, the size caps
//! of part 1.4, readable code with no `eval`, imports that stay in the
//! plugin, verified libraries as the manifest lists them, the grants its
//! calls need, and the hash the approval is tied to. It reads bytes it is
//! given and nothing else: the commands fetch them.

/// A closed set of a file's words: the enum the host names, which serde
/// does not read, and the private one `$wire` that serde reads it as.
/// One list of variants for both.
macro_rules! words {
    (
        $(#[$m:meta])*
        $vis:vis enum $name:ident, read as $wire:ident in $case:literal {
            $($(#[$vm:meta])* $v:ident,)+
        }
    ) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $name {
            $($(#[$vm])* $v,)+
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = $case)]
        pub(super) enum $wire {
            $($v,)+
        }

        impl From<$wire> for $name {
            fn from(w: $wire) -> Self {
                match w {
                    $($wire::$v => Self::$v,)+
                }
            }
        }
    };
}

// Reachable from the fuzz surface (`crate::fuzz`), which reads a file as
// vetting does (#3352).
pub mod documents;
pub(crate) mod js;
pub mod kit;
pub mod link;
pub mod operations;
pub mod routes;
mod web;

#[cfg(test)]
mod samples;

use super::grant::is_model_budget;
use super::manifest::{self, Kind, Manifest, Upstream};
use super::page;
use crate::sum::sha256_hex;
use operations::{OperationType, Operations};
use routes::{RouteKind, RouteTable};
use std::collections::{BTreeMap, BTreeSet};

/// Where a plugin's deployable code is.
pub const DIST: &str = "dist/";

/// The caps of part 1.4, each a setting of the plugins lead with this value
/// until it is changed.
const VIEW_MAX: u64 = 512 << 10;
const VIEW_WASM_MAX: u64 = 16 << 20;
const VENDOR_MAX: u64 = 8 << 20;
const WASM_MAX: u64 = 32 << 20;
const MODULE_MAX: u64 = 8 << 20;
/// What the one module the gate runs as a component is held to: the
/// door's default component cap, named by reference to it and nowhere
/// else, so vetting never admits a component the door of the same
/// release would refuse. The area cap `WASM_MAX` stands above it, so
/// the component and the other modules together still fit the area.
pub const GATE_COMPONENT_MAX: u64 = super::door::COMPONENT_MAX as u64;
/// What one file of any other area may be read up to. Part 1.4 gives a
/// driver's code no cap; this is the read's bound, a module's size.
const FILE_MAX: u64 = 8 << 20;

/// What part 3 asks that a check or a review did not do, said with every
/// answer of `tehas plugin check` and `tehas plugin review` next to the
/// why of each. The engine parse and the module audit answer from the
/// operator's vetting mode; a review fetches the vendor libraries, a check
/// never reaches the network; the tests run in their own command.
pub const TESTS: &str = "that the plugin's tests pass, which run in tehas plugin test";

/// `tehas plugin check` reaches no network, so only a review compares a
/// listed library's bytes with its upstream.
pub const UPSTREAM: &str =
    "each vendor library against its upstream, which needs a fetch only tehas plugin review runs";

/// The engine parse the operator could not answer. The why goes to
/// standard error with it.
pub const NOT_PARSED: &str = "that the engine parses each JavaScript file, which needs the engine";

/// The module audit the operator could not answer. The why goes to
/// standard error with it.
pub const NOT_AUDITED: &str =
    "each WebAssembly module's audit of part 1.1: its imports, features and name section";

/// The longest line of a plugin's own code, in characters.
const LINE_MAX: usize = 1000;

/// The functions of the plugin world, one per line, which a test holds
/// the WIT to (`console/plugin-api/tests/wit_laws.rs`).
const FUNCTIONS: &str = include_str!("../../../../api/wit/functions.txt");

/// The WIT the functions are of, whose `package` line names the world and
/// its version.
const WIT: &str = include_str!("../../../../api/wit/plugin.wit");

/// The world and its version, as the WIT's `package` line names them.
pub(super) fn world() -> &'static str {
    WIT.lines()
        .find_map(|l| l.trim().strip_prefix("package "))
        .map_or("the plugin world", |p| p.trim_end_matches(';'))
}

/// The modules a view may import by name: the kit's Solid, through the
/// import map the gate writes (floating 6).
const VIEW_PACKAGES: [&str; 2] = ["solid-js", "@solidjs/web"];

/// Where the gate serves the kit on a plugin's origin (floating 6.3).
const KIT: &str = "dist/view/_kit/";
const KIT_FILES: [&str; 2] = ["dist/view/_kit/island.js", "dist/view/_kit/kit.css"];

const VIEW: &str = "dist/view/";
const VIEW_WASM: &str = "dist/view/wasm/";
const VENDOR: &str = "dist/vendor/";
const WASM: &str = "dist/wasm/";

/// An adapter's route table and its persisted operations, read together
/// and held to each other as vetting holds them. Only [`read_adapter`]
/// makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Adapter {
    /// The route table, its graphql routes each naming an operation below.
    routes: RouteTable,
    /// None for an adapter whose release carries no `dist/operations.json`.
    operations: Option<Operations>,
}

impl Adapter {
    /// The route table of the pair that was read.
    pub fn routes(&self) -> &RouteTable {
        &self.routes
    }

    /// The operations beside the table, None for an adapter whose release
    /// carries no `dist/operations.json`.
    pub fn operations(&self) -> Option<&Operations> {
        self.operations.as_ref()
    }
}

/// An adapter's `dist/routes.json` and its `dist/operations.json`, if its
/// release carries one, each held to what vetting holds it to, then to
/// each other, and then, where the caller gives the entry's `reach`, fit
/// inside it: the host and the vetting tool read and fit a table one way,
/// or the first refusal, `<path>: <why>`. The host reads an adapter's
/// routes and operations through this alone. An operation's sha256 here
/// is the plugin's: the host takes the held one from the vetted entry,
/// never from this field.
pub fn read_adapter(
    routes: &[u8],
    operations: Option<&[u8]>,
    reach: Option<&tehas_ports::Reach>,
) -> Result<Adapter, String> {
    let operations = operations
        .map(operations::read)
        .transpose()
        .map_err(|why| format!("{}: {why}", operations::OPERATIONS))?;
    let routes = routes::read(routes).map_err(|why| format!("{}: {why}", routes::ROUTES))?;
    if let Some(why) = paired(&routes, operations.as_ref()) {
        return Err(format!("{}: {why}", routes::ROUTES));
    }
    if let Some(why) = reach.and_then(|reach| fit_table(&routes, reach)) {
        return Err(format!("{}: {why}", routes::ROUTES));
    }
    Ok(Adapter { routes, operations })
}

/// Whether the route takes its path from the reach's `chosen`: the
/// literals of the paths equal, their braces standing for one another, as
/// the gate reads one path of two routes.
fn chosen_names(reach: &tehas_ports::Reach, method: &str, path: &str) -> bool {
    let segs: Vec<&str> = path.split('/').skip(1).collect();
    reach.chosen.iter().any(|c| {
        c.method == method && {
            let cs: Vec<&str> = c.path.split('/').skip(1).collect();
            cs.len() == segs.len() && cs.iter().zip(&segs).all(|(x, y)| seg_fits(x, y))
        }
    })
}

/// Whether the path segment `s` is a whole-segment variable: one name in
/// braces. A segment holding a brace or an escape anywhere else is none:
/// it matches no row and no root, and the route that carries one is of
/// no place.
fn is_brace(s: &str) -> bool {
    let Some(inner) = s.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return false;
    };
    !inner.is_empty()
        && inner
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Whether the segment `s` can stand at all: a word, none of whose bytes
/// opens or closes a variable or begins an escape. The empty segment is
/// no word: a trailing slash stands at no row.
fn plain(s: &str) -> bool {
    !s.is_empty() && !s.contains(['{', '}', '%'])
}

/// Whether route segment `y` stands at row or root segment `x`: a brace
/// of the entry takes any whole segment the route gives, a literal of it
/// only its own word. A route brace stands only at a brace.
fn seg_fits(x: &str, y: &str) -> bool {
    if is_brace(x) {
        plain(y) || is_brace(y)
    } else {
        !is_brace(y) && x == y
    }
}

/// The name the segment `s` binds, as a path variable.
fn bound(s: &str) -> Option<&str> {
    s.strip_prefix('{')?.strip_suffix('}')
}

/// Whether the literal segment `s` is a word of the kind the row names
/// its variable of: digits for a big id or a number, a word of the login
/// alphabet for a login, any plain word for the kinds whose words a row
/// cannot tell apart. A literal standing at a row's place of another kind
/// stands at no row.
fn literal_of(ty: &str, s: &str) -> bool {
    match ty {
        "bigid" | "number" => !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()),
        "login" => {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        }
        // A tag is one whole word: no path crossing, no space, no byte no
        // word holds, no two dots, and no longer than the route's own cap.
        "tag" => {
            plain(s)
                && s.len() <= 255
                && !s.contains(['/', ' '])
                && !s.contains("..")
                && s.bytes().all(|b| !b.is_ascii_control())
        }
        _ => plain(s),
    }
}

/// The HTTP method word of a table method.
fn method_word(m: Option<routes::Method>) -> Option<&'static str> {
    Some(match m? {
        routes::Method::Get => "GET",
        routes::Method::Post => "POST",
        routes::Method::Patch => "PATCH",
        routes::Method::Put => "PUT",
        routes::Method::Delete => "DELETE",
    })
}

/// Why the table `t` does not fit inside the reach `reach`, or None when
/// every route of it fits. This is the fit the host and the vetting tool
/// share; the words it reads are the reach's alone, and it names none of
/// any provider's own:
/// - every route is the entry's persisted document, an exact row, or
///   under one root on its own origin, and a route that has a row is the
///   row even under a root (H3);
/// - an exact route equals its row: variables with kind and source at
///   their positions, keys, credential, and every port method that names
///   the route stands in the row's list (H4);
/// - past a root no segment is the root's first literal, one of its
///   barred words, or an escape, and each place the root binds the
///   instance fills with its own word (H1, H2, H8);
/// - only a route of a persisted operation ends on the persisted path's
///   last word, in any case or escape (H7), and the route of the
///   persisted document ends on it plain: the last segment carries no
///   percent escape, no trailing slash and no dot word, so the fit's
///   decoded reading and the load's raw reading of one request cannot
///   be told apart;
/// - on a write under a root every variable the path binds is the
///   instance's or the call's intent, and the component gives none unless
///   the reach's `chosen` names the route (H14a);
/// - a sink is under a root, is a row, or stands on an origin the table
///   gives no credential.
fn fit_table(t: &RouteTable, reach: &tehas_ports::Reach) -> Option<String> {
    let at = |r: &routes::Route| format!("{} {}", r.operation, r.path.as_deref().unwrap_or(""));
    // The port methods that name each operation, for H4's method rule.
    let named_by = |operation: &str| -> Vec<&str> {
        t.methods
            .iter()
            .flatten()
            .filter(|(_, m)| m.operations.iter().any(|o| o == operation))
            .map(|(name, _)| name.as_str())
            .collect()
    };
    let credentialless = |id: &str| {
        t.origins
            .iter()
            .any(|o| o.id == id && o.credential == routes::Credential::None)
    };
    for r in &t.routes {
        let decoded = r.path.as_deref().and_then(routes::plain_segments);
        // The path's raw segments: rows and roots are read whole, so an
        // escape matches no literal and no place of one.
        let raw: Vec<&str> = r
            .path
            .as_deref()
            .map(|p| p.split('/').skip(1).collect())
            .unwrap_or_default();
        if r.kind == RouteKind::Graphql {
            let Some(p) = &reach.persisted else {
                return Some(format!(
                    "{}: the table persists a document and the reach names none",
                    at(r)
                ));
            };
            if r.origin != p.origin || method_word(r.method) != Some("POST") {
                return Some(format!(
                    "{}: a persisted route asks the entry's document origin by POST alone",
                    at(r)
                ));
            }
            let last = p.path.rsplit('/').next().unwrap_or_default();
            if !decoded
                .as_deref()
                .and_then(|d| d.last())
                .is_some_and(|g| routes::names(g, last))
            {
                return Some(format!(
                    "{}: a persisted route ends on the entry's document word, in any case or escape",
                    at(r)
                ));
            }
            // The word above is read decoded; the load answers persistence
            // and the gate binds requests by the path's RAW spelling, so a
            // last segment that reads one way decoded and another raw
            // would fit the table under one answer and take the wire under
            // the other, and the identity walk of a persisted answer naming
            // another repository would find no persisted request at all.
            // Hold the last segment plain: the raw segment must be the
            // decoded word itself, no percent escape, no trailing empty,
            // no dot word.
            let raw_last = r.path.as_deref().and_then(|p| p.rsplit('/').next());
            if raw_last
                != decoded
                    .as_deref()
                    .and_then(|d| d.last())
                    .map(String::as_str)
            {
                return Some(format!(
                    "{}: a persisted route ends on the document word plain, with no escape, trailing slash, empty or dot segment",
                    at(r)
                ));
            }
            continue;
        }
        // A route of no persisted operation never names the document word.
        if let (Some(p), Some(segs)) = (&reach.persisted, &decoded) {
            let last = p.path.rsplit('/').next().unwrap_or_default();
            if segs.last().is_some_and(|s| routes::names(s, last)) {
                return Some(format!(
                    "{}: only a route of a persisted operation ends on the document word",
                    at(r)
                ));
            }
        }
        // A route that stands at the reach's search must name the search's
        // key: a page that cannot take the words can search nothing, and
        // a route written to look like the search's page while asking no
        // words of it is a lie about the reach, not a page.
        if let (Some(s), Some(segs)) = (reach.search.as_ref(), &decoded) {
            let at_word = s
                .field
                .as_ref()
                .is_some_and(|f| segs.iter().any(|g| routes::names(g, f)));
            if let (Some(_), true) = (s.field.as_ref(), at_word) {
                let takes = s
                    .key
                    .as_ref()
                    .is_some_and(|k| r.keys.iter().any(|(j, _)| j == k));
                if !takes {
                    return Some(format!(
                        "{}: a route at the search names no search key",
                        at(r)
                    ));
                }
            }
        }
        let method = method_word(r.method);
        let segs: Vec<&str> = raw.clone();
        // An exact row, first: a route of a row is that row whole. And
        // the row of a route is the row of its origin, its method, its
        // path AND its credential: a row of another credential standing
        // at the place is no row of the route, and never reaches its
        // holds. Where rows of the route's own credential stand at its
        // place, one of them must equal the route whole — `row_equal` is
        // what stands between them — and where such rows stand yet none
        // equals the route the table is refused with the reason of the
        // nearest, so no route slips past a row that shares its place by
        // taking the root law instead. A route of the factory's
        // credential or the person's or none goes on to the root law
        // where no row of its word stands at its place, as any route
        // under a root. A route of the App's credential or of the taken
        // one has no row of its own and is refused outright, under a
        // root as elsewhere: those two words are the credential ports'
        // own. Save one kind of that refusal's company: a route that
        // binds a taken or holder value is never planned, and where a
        // method of the component still names it, as `identity.standing`
        // names the route that binds the caller's standing, the fit
        // passes that name over for this kind of route alone and asks
        // instead that the row name at least one credentials method —
        // the read the route rests on, which is all a route of this kind
        // may call.
        if let Some(method) = method {
            let at_place = |row: &&tehas_ports::Exact| {
                row.origin == r.origin && row.method == method && {
                    let rs: Vec<&str> = row.path.split('/').skip(1).collect();
                    rs.len() == segs.len()
                        && rs.iter().zip(&segs).all(|(x, y)| {
                            seg_fits(x, y)
                                && match (bound(x), bound(y)) {
                                    // A literal standing at the row's
                                    // place is of the kind the row
                                    // names its variable: `repos` is
                                    // no id.
                                    (Some(word), None) => {
                                        row.vars.get(word).is_some_and(|v| literal_of(&v.ty, y))
                                    }
                                    _ => true,
                                }
                        })
                }
            };
            // A row of a route is a row that could stand for it in a
            // plan: a route that binds a taken or holder value is never
            // planned, and is claimed only by a row binding such a value
            // itself. The standing row of the pair, which binds the
            // caller's taken login, thus claims the frozen collaborator
            // read at its place no more than that read claims the
            // standing row; the frozen read goes on under the root law
            // as it always did (tehas-app/tehas-factory#5243).
            let planned = !routes::is_ports_row(r);
            let own: Vec<&tehas_ports::Exact> = reach
                .exact
                .iter()
                .filter(|row| {
                    at_place(row)
                        && credential_of(row.credential) == r.credential
                        && planned
                            == !row.vars.values().any(|v| {
                                matches!(
                                    v.source,
                                    tehas_ports::Source::Taken | tehas_ports::Source::Holder
                                )
                            })
                })
                .collect();
            if !own.is_empty() {
                // The rows of the route are all the rows of its origin,
                // method, path and credential whose variables and keys
                // equal it, the methods left aside. Where such rows
                // stand and none equals the route whole, the table is
                // refused with the reason of the nearest.
                let held: Vec<&tehas_ports::Exact> = own
                    .iter()
                    .filter(|row| row_equal(r, row, &segs).is_none())
                    .copied()
                    .collect();
                if held.is_empty() {
                    let why = own
                        .iter()
                        .find_map(|row| row_equal(r, row, &segs))
                        .expect("a row that is not the route says why");
                    return Some(format!("{}: {why}", at(r)));
                }
                // Every port method that names the route must stand in
                // one of these rows, the methods of the component read
                // together across the rows of one place: the standing
                // method may ride its own row alone, beside the row that
                // holds the assignable. Save the name of a route that
                // binds a taken or holder value, which is passed over
                // for this kind of route alone — and then the rows must
                // name at least one credentials method between them, the
                // read the route rests on.
                let naming = named_by(&r.operation);
                // The question is of the route's variables, never of its
                // credential word: a route whose every place stands on
                // the instance's own words is planned and sent, whoever
                // names it, and only a route that binds a taken or
                // holder value is the credential ports' own.
                let binds = routes::is_ports_row(r) && !naming.is_empty();
                if !binds {
                    if let Some(m) = naming
                        .iter()
                        .find(|m| !held.iter().any(|row| row.methods.iter().any(|x| x == *m)))
                    {
                        return Some(format!(
                            "the table is refused: {} {} {} gives no row to {m}",
                            r.origin,
                            method,
                            r.path.as_deref().unwrap_or("")
                        ));
                    }
                } else if !held.iter().any(|row| {
                    row.methods
                        .iter()
                        .any(|m| m.split('.').next() == Some("credentials"))
                        || stands_under_the_standing_read(row)
                }) {
                    return Some(format!(
                        "{}: a route that binds a taken or holder value rests on rows naming no credentials method",
                        at(r)
                    ));
                }
                continue;
            }
            match r.credential {
                routes::Credential::App => {
                    return Some(format!(
                        "{}: a route of the app credential has no row of its own, under a root as elsewhere",
                        at(r)
                    ));
                }
                routes::Credential::Taken => {
                    return Some(format!(
                        "{}: a route of the taken credential has no row of its own, under a root as elsewhere",
                        at(r)
                    ));
                }
                // A route of the factory's credential on an origin the
                // table gives no credential stands on an exact row of
                // its own word alone: the token rides that row and
                // nothing else (tehas-app/tehas-factory#5515). Left to
                // the root law it would look loadable and send bare, so
                // the load refuses it here.
                routes::Credential::Factory if credentialless(&r.origin) => {
                    return Some(format!(
                        "{}: a route of the factory credential on an origin the table gives no credential has no exact row of its own",
                        at(r)
                    ));
                }
                routes::Credential::Factory
                | routes::Credential::Person
                | routes::Credential::None => {}
            }
        }
        // A root on the route's origin.
        if let Some(root) = reach.roots.iter().find(|root| {
            root.origin == r.origin && {
                let rs: Vec<&str> = root.path.split('/').skip(1).collect();
                rs.len() <= segs.len() && rs.iter().zip(&segs).all(|(x, y)| seg_fits(x, y))
            }
        }) {
            if let Some(why) = under_root(r, root, &segs, decoded.as_deref(), reach) {
                return Some(format!("{}: {why}", at(r)));
            }
            continue;
        }
        // A sink may stand on an origin the table gives no credential.
        if r.kind == RouteKind::Sink && credentialless(&r.origin) {
            continue;
        }
        return Some(format!(
            "{}: a route of no place: neither the entry's document, a row, nor a root names it",
            at(r)
        ));
    }
    // The one way the token rides an origin the table gives no
    // credential (tehas-app/tehas-factory#5515): its row of the
    // factory word is a plain GET of no key and no body, and it begins
    // with a fixed part, or with the project's owner and name filled by
    // the host, both, in that order. A row that opens with a value of
    // the plugin, or with the host-filled owner alone, is refused.
    for row in &reach.exact {
        if row.credential != tehas_ports::Class::Factory || !credentialless(&row.origin) {
            continue;
        }
        let row_at = format!("{} {} {}", row.origin, row.method, row.path);
        if row.method != "GET" {
            return Some(format!(
                "{row_at}: a row of the factory credential on an origin the table gives no credential is a GET alone"
            ));
        }
        if !row.keys.is_empty() || row.body.is_some() {
            return Some(format!(
                "{row_at}: a row of the factory credential on an origin the table gives no credential takes no query key and carries no body"
            ));
        }
        let segs: Vec<&str> = row.path.split('/').skip(1).collect();
        let host_word = |i: usize, word: &str| {
            segs.get(i).copied().and_then(bound) == Some(word)
                && row
                    .vars
                    .get(word)
                    .is_some_and(|v| v.source == tehas_ports::Source::Instance)
        };
        let begins = segs.first().is_some_and(|s| bound(s).is_none())
            || (host_word(0, "owner") && (host_word(1, "name") || host_word(1, "repo")));
        if !begins {
            return Some(format!(
                "{row_at}: a row of the factory credential on an origin the table gives no credential begins with a fixed part, or with the project's owner and name filled by the host"
            ));
        }
    }
    None
}

/// Whether `row` is the standing read's row a taken route may rest on:
/// of the factory credential, of the standing port method alone, whose
/// only taken value is the login `account-login`. The host reads such a
/// row's answer itself, beside the credential rows (DS7 3.4,
/// tehas-app/tehas-factory#5243), so a route that binds the taken login
/// may rest on it where any other route would need a credentials method
/// under it. Every other taken value on every other route rests on a
/// credentials method as before.
fn stands_under_the_standing_read(row: &tehas_ports::Exact) -> bool {
    row.credential == tehas_ports::Class::Factory
        && row.is_standing()
        && row
            .vars
            .iter()
            .any(|(name, v)| name == "account-login" && v.source == tehas_ports::Source::Taken)
        && row
            .vars
            .values()
            .filter(|v| {
                matches!(
                    v.source,
                    tehas_ports::Source::Taken | tehas_ports::Source::Holder
                )
            })
            .count()
            == 1
}

/// Why route `r` of an exact row is not that row: path braces that do not
/// stand at the row's positions with the kind and source the row gives
/// them, a key the row does not name as it is, another credential, or an
/// exact write that takes a value from the component (H4, H5). The
/// naming methods are held by the walk that brings the row here
/// (tehas-app/tehas-factory#5243).
fn row_equal(r: &routes::Route, row: &tehas_ports::Exact, segs: &[&str]) -> Option<String> {
    let rs: Vec<&str> = row.path.split('/').skip(1).collect();
    for (x, y) in rs.iter().zip(segs) {
        let (Some(row_var), Some(route_var)) = (bound(x), bound(y)) else {
            continue;
        };
        let Some(v) = r.variables.iter().find(|v| v.name == route_var) else {
            return Some(format!(
                "{}: the path binds it with no variable for it",
                route_var
            ));
        };
        let Some(held) = row.vars.get(row_var) else {
            return Some(format!("the row binds {row_var} with no variable for it"));
        };
        if v.ty != held.ty || v.source.word() != source_word(held.source) {
            return Some(format!(
                "{route_var}: the route and the row are apart on its kind and source"
            ));
        }
    }
    // The route may take fewer keys than the row names: the row holds
    // what a request may ask, and a route that asks less asks nothing
    // the row does not name. More than the row, or another type for it,
    // is the refusal.
    for (k, ty) in &r.keys {
        match row.keys.get(k) {
            Some(want) if want == ty => {}
            _ => return Some(format!("{k}: a query key the row does not name as it is")),
        }
    }
    if r.credential != credential_of(row.credential) {
        return Some("the route and the row are apart on the credential".to_string());
    }
    // H5: an exact write takes no byte and no value from the component:
    // the host renders the row's body and fills the rest from the
    // instance, the call and DS1's two sources. A row of a write method
    // that lets the component give a value refuses the table.
    if routes::writes(r)
        && row
            .vars
            .values()
            .any(|v| v.source == tehas_ports::Source::Adapter)
    {
        return Some("an exact write takes no value from the component".to_string());
    }
    None
}

/// The table's word for the reach's source. The two credential sources
/// of the credential ports, `holder` and `taken`, name no table word: a
/// row variable the component may never hold keeps no word here, so the
/// law below finds the route and the row apart and refuses the table.
fn source_word(s: tehas_ports::Source) -> &'static str {
    match s {
        tehas_ports::Source::Instance => "instance",
        tehas_ports::Source::Argument => "argument",
        tehas_ports::Source::Intent => "intent",
        tehas_ports::Source::Adapter => "adapter",
        tehas_ports::Source::Holder => "holder",
        tehas_ports::Source::Taken => "taken",
    }
}

/// The table's credential of the reach's class. The two credential ports
/// keep their own rows: the loader holds a method that asks one outside
/// the table, so these arms name the words and the load path answers them
/// there, never on a route.
fn credential_of(c: tehas_ports::Class) -> routes::Credential {
    match c {
        tehas_ports::Class::Factory => routes::Credential::Factory,
        tehas_ports::Class::Person => routes::Credential::Person,
        tehas_ports::Class::None => routes::Credential::None,
        tehas_ports::Class::App => routes::Credential::App,
        tehas_ports::Class::Taken => routes::Credential::Taken,
    }
}

/// The reach's class of the table's credential word: [`credential_of`]
/// read the other way, one definition two callers. The vet tool asks
/// the reach by the credential of the route it reads, never by the
/// first row of the place (tehas-app/tehas-plugin-github#296).
pub fn class_of(c: routes::Credential) -> tehas_ports::Class {
    match c {
        routes::Credential::Factory => tehas_ports::Class::Factory,
        routes::Credential::Person => tehas_ports::Class::Person,
        routes::Credential::None => tehas_ports::Class::None,
        routes::Credential::App => tehas_ports::Class::App,
        routes::Credential::Taken => tehas_ports::Class::Taken,
    }
}

/// Why route `r` is not under the root `root` of `reach` as its laws have
/// it: the instance's places must be variables the instance fills, each
/// by its own word; past the root no segment is the root's first literal,
/// a barred word or an escape (H1, H2); and on a write every variable the
/// path binds past the root is the call's intent, the component's word
/// only where the reach's `chosen` names the route (H14a). `segs` are the
/// path's raw segments and `dec` its decoded ones, where they exist.
fn under_root(
    r: &routes::Route,
    root: &tehas_ports::Root,
    segs: &[&str],
    dec: Option<&[String]>,
    reach: &tehas_ports::Reach,
) -> Option<String> {
    let rs: Vec<&str> = root.path.split('/').skip(1).collect();
    let first = rs.first().copied().unwrap_or_default();
    let instance_at = |name: &str| {
        r.variables
            .iter()
            .any(|v| v.name == name && v.source == routes::Source::Instance)
    };
    // A persisted route answers by its document and reaches no root; a
    // route writes as its method says.
    let write = routes::writes(r);
    let method = method_word(r.method).unwrap_or("POST");
    for (x, y) in rs.iter().zip(segs) {
        if let Some(word) = bound(x) {
            // The instance's place: a variable the instance fills, by
            // the root's own word, in the root's own position.
            if bound(y) != Some(word) || !instance_at(word) {
                return Some(format!(
                    "{}: the instance fills the root's place alone, by its own word",
                    root.path
                ));
            }
            continue;
        }
        if x != y {
            return Some("the route leaves the root's path".to_string());
        }
    }
    for (n, s) in segs.iter().enumerate().skip(rs.len()) {
        let whole = dec.and_then(|d| d.get(n)).map(String::as_str).unwrap_or(s);
        if s.contains('%')
            || whole.eq_ignore_ascii_case(first)
            || root.barred.iter().any(|w| w.eq_ignore_ascii_case(whole))
        {
            return Some(format!(
                "{s}: past a root no segment is the root's first literal, a barred word or an escape"
            ));
        }
        if write {
            if let Some(name) = bound(s) {
                let source = r
                    .variables
                    .iter()
                    .find(|v| v.name == name)
                    .map(|v| v.source);
                match source {
                    Some(routes::Source::Instance) | Some(routes::Source::Intent) => {}
                    // The component's word stands under a root where the
                    // chosen list names the route; the carried figure
                    // stands there alone where the same row names it as
                    // its carrier, which the host's load law holds whole
                    // (`Table::load`).
                    Some(routes::Source::Adapter) | Some(routes::Source::Carried)
                        if chosen_names(reach, method, r.path.as_deref().unwrap_or_default()) => {}
                    _ => {
                        return Some(format!(
                            "{name}: a write under a root takes the call's intent, and the component's word only where the chosen list names the route"
                        ))
                    }
                }
            }
        }
    }
    None
}

/// Why a route table and the operations beside it do not hold to each
/// other: each route of kind GraphQL names an operation of the list, of
/// the route's type, a query when the route leaves it out.
fn paired(t: &RouteTable, ops: Option<&Operations>) -> Option<String> {
    let say = |why: &str| Some(format!("{why}, as api/adapter-routes.schema.json has it"));
    for r in t.routes.iter().filter(|r| r.kind == RouteKind::Graphql) {
        let Some(o) = ops
            .into_iter()
            .flat_map(|l| &l.operations)
            .find(|o| o.name == r.operation)
        else {
            return say("a route of kind GraphQL names an operation of dist/operations.json");
        };
        if r.op_type.unwrap_or(OperationType::Query) != o.op_type {
            return say("a route of kind GraphQL has its operation's type, a query when left out");
        }
    }
    None
}

/// What vetting found of a `dist/`.
#[derive(Debug, PartialEq, Eq)]
pub struct Vetted {
    /// The hash an approval is tied to: [`sha256`].
    pub sha256: String,
    /// Each rule it breaks, `<path>: <why>`.
    pub refusals: Vec<String>,
}

/// The most bytes one file at `path` may be read up to: its area's cap, or
/// a module's for a `.wasm`.
pub fn read_max(path: &str) -> u64 {
    if path.ends_with(".wasm") {
        MODULE_MAX
    } else if path.starts_with(VIEW) && !path.starts_with(VIEW_WASM) {
        VIEW_MAX
    } else if path.starts_with(VENDOR) {
        VENDOR_MAX
    } else {
        FILE_MAX
    }
}

/// The most bytes one file at `path` may be read up to, for the plugin
/// `m`: [`GATE_COMPONENT_MAX`] for the one module `m` names as its gate
/// component ([`manifest::gate_component`]), the kind the door compiles,
/// and [`read_max`] for every other file. Where the manifest is at hand
/// this is the bound to read by; `read_max` alone cannot tell the gate's
/// component from an ordinary module, and every other module, view and
/// adapter keeps the cap it has today.
pub fn read_max_of(m: &Manifest, path: &str) -> u64 {
    if manifest::gate_component(m) == Some(path) {
        GATE_COMPONENT_MAX
    } else {
        read_max(path)
    }
}

/// What part 3 asks of a vendor library that fetching its upstream answers
/// or cannot: `fetch(lib, file)` returns the bytes the library's upstream
/// holds for one file of one library, Err the why it could not be read.
/// The fetch runs with no credential as a timeout bounded https curl by
/// the account that runs the review, and only in `tehas plugin review`,
/// never at `tehas update` or at run time. Routing that fetch through the
/// egress process of 10.5 under the request gate's rules is carried by
/// the operator and adapter host series (tehas-app/tehas-factory#3325,
/// tehas-app/tehas-factory#3339).
///
/// Each library that matches the manifest's sha256 for every file it
/// lists is a known public release; each that differs is refused, naming
/// the file. A library whose fetch did not run is refused too, named with
/// the why the fetch gave, which is how a person sees that it did not
/// run. The why is the fetch's words, not vetting's: on a host that has
/// no route to the upstream, every library of that upstream is refused
/// with that why.
pub fn upstream<F>(m: &Manifest, mut fetch: F) -> UpstreamFacts
where
    F: FnMut(&str, &str) -> Result<Vec<u8>, String>,
{
    let mut facts = UpstreamFacts::default();
    for v in &m.vendor {
        let mut mismatches: Vec<String> = Vec::new();
        let mut unrun: Vec<String> = Vec::new();
        for (file, sha) in &v.files {
            match fetch(&v.name, file) {
                Err(why) => unrun.push(format!(
                    "{}: upstream {}: the fetch did not run: {}",
                    super::shown(&format!("{VENDOR}{}/{file}", v.name), true),
                    super::shown(&v.upstream, true),
                    super::shown(&why, false)
                )),
                Ok(bytes) if sha256_hex(&bytes) != *sha => mismatches.push(format!(
                    "{}: upstream {}: its bytes are not the ones the manifest's vendor lists",
                    super::shown(&format!("{VENDOR}{}/{file}", v.name), true),
                    super::shown(&v.upstream, true)
                )),
                Ok(_) => {}
            }
        }
        if !mismatches.is_empty() {
            // The spec's own words: a library that doesn't match is refused.
            facts.refusals.extend(mismatches);
            facts.unverified.push(v.name.clone());
        } else if !unrun.is_empty() {
            // The fetch did not run: the library is refused, named with
            // the why the fetch gave. The review is the person's act the
            // fetch belongs to; it is never passed on silently.
            facts.refusals.extend(unrun);
            facts.unverified.push(v.name.clone());
        } else {
            facts.verified.push(v.name.clone());
        }
    }
    facts
}

/// What [`upstream`] made of the manifest's vendor list.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UpstreamFacts {
    /// Each rule a library breaks against its upstream, and each file
    /// whose fetch did not run.
    pub refusals: Vec<String>,
    /// Each library whose every file matched its upstream.
    pub verified: Vec<String>,
    /// Each library that did not: a mismatch, or a fetch that did not run.
    pub unverified: Vec<String>,
}

/// The hash of `dist/`: the sha256 of the listing `sha256sum` prints of its
/// files, in the byte order of their names, so
/// `find dist -type f | LC_ALL=C sort | xargs sha256sum | sha256sum` gives
/// it too.
pub fn sha256(files: &[(String, Vec<u8>)]) -> String {
    let mut sorted: Vec<_> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let listing: String = sorted
        .iter()
        .map(|(path, bytes)| format!("{}  {path}\n", sha256_hex(bytes)))
        .collect();
    sha256_hex(listing.as_bytes())
}

/// The libraries reviewed by hand and let through with `Function` and
/// `constructor`, each by the sha256 of its file: generated output that
/// builds no code from a string a person could not read. In a view the
/// policy blocks code built from a string, and in a driver the engine
/// refuses it at run time. Each is still held to its imports, `eval`
/// and its uses of `tehas`.
const REVIEWED: [(&str, &str); 2] = [
    (
        "cbf61b0182e9085d36dcd5b392f57cc816273169ac40bde80b52b808444c5cf8",
        "elkjs 0.11.0, lib/elk.bundled.js as npm publishes it",
    ),
    (
        "b0745abd7f23cd91690a1587e377edbe19fd7233c783300290936720546216d4",
        "elkjs 0.9.3, lib/elk.bundled.js as npm publishes it",
    ),
];

/// Which side of the plugin a file is on: the driver's, run in the
/// operator, or the view's, run in the browser.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Driver,
    View,
    /// A file of a library the manifest lists, which a driver and a view
    /// may both import.
    Library,
    /// A library's file that is one of [`REVIEWED`].
    Reviewed,
}

/// Vet `files`, each a file of `dist/` by its path in the repository, for
/// the plugin `m`. `hosts` names the git hosts a vendor library's upstream
/// may stand on (the readers module of the release's own file).
///
/// Code that nests too deep ends the program here, so a command vets
/// through [`super::apart`].
pub fn vet(m: &Manifest, files: &[(String, Vec<u8>)], hosts: &super::hosts::Hosts) -> Vetted {
    vet_telling(m, files, hosts, &mut |_| {})
}

/// [`vet`], which gives `begins` the path of each file before it is parsed.
pub fn vet_telling(
    m: &Manifest,
    files: &[(String, Vec<u8>)],
    hosts: &super::hosts::Hosts,
    begins: &mut dyn FnMut(&str),
) -> Vetted {
    let reviewed: Vec<&str> = REVIEWED.iter().map(|(sha, _)| *sha).collect();
    vet_with(m, files, &reviewed, hosts, begins)
}

/// [`vet_telling`], with the libraries of the sha256s `reviewed` let through with
/// `Function` and `constructor`.
fn vet_with(
    m: &Manifest,
    files: &[(String, Vec<u8>)],
    reviewed: &[&str],
    hosts: &super::hosts::Hosts,
    begins: &mut dyn FnMut(&str),
) -> Vetted {
    let mut out = Vec::new();
    let paths: BTreeSet<&str> = files
        .iter()
        .map(|(p, _)| p.as_str())
        .filter(|p| plain_name(p))
        .collect();
    let listed = vendor_files(m);
    let modules: BTreeSet<&str> = m
        .wasm
        .iter()
        .chain(&m.view_wasm)
        .map(|w| w.path.as_str())
        .chain(m.adapter.as_ref().map(|a| a.component.as_str()))
        .collect();
    let mut sizes: BTreeMap<&str, u64> = BTreeMap::new();
    // A listed library's JavaScript, kept to be read if the plugin's own
    // code or pages reach it (`reached`), through its imports or a load.
    let mut libraries: BTreeMap<&str, &[u8]> = BTreeMap::new();
    let mut reached: BTreeSet<String> = BTreeSet::new();
    // What every page of the plugin may still build, one bound for all.
    let budget = page::Budget::default();
    // An adapter's two files as read, held to each other after the loop.
    let mut table: Option<RouteTable> = None;
    let mut ops: Option<Operations> = None;
    let mut ops_refused = false;
    // The one module the door runs as a component is held to the door's
    // component cap; every other listed module keeps the module cap.
    let gate = manifest::gate_component(m);
    let mut sorted: Vec<_> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, bytes) in sorted {
        let len = bytes.len() as u64;
        if !plain_name(path) {
            out.push(format!(
                "{}: a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part",
                super::shown(path, false)
            ));
            continue;
        }
        let at = super::shown(path, true);
        if let Some(area) = [VIEW_WASM, VIEW, VENDOR, WASM]
            .into_iter()
            .find(|a| path.starts_with(a))
        {
            *sizes.entry(area).or_default() += len;
        }
        if path.starts_with(KIT) {
            out.push(format!("{at}: the kit's place, which the gate serves"));
            continue;
        }
        if path.starts_with(VENDOR) {
            match listed.get(path.as_str()) {
                None => out.push(format!("{at}: not a file the manifest's vendor lists")),
                Some((lib, sha)) if *sha != sha256_hex(bytes) => out.push(format!(
                    "{at}: its sha256 is not the one vendor[{}] lists",
                    super::shown(lib, true)
                )),
                Some(_) if path.ends_with(".js") || path.ends_with(".mjs") => {
                    libraries.insert(path.as_str(), bytes.as_slice());
                }
                Some(_) => {}
            }
            continue;
        }
        if path == routes::ROUTES {
            let why = match m.kind {
                Kind::Adapter => routes::read(bytes).map(|t| table = Some(t)).err(),
                Kind::Plugin => Some("an adapter's route table, and this is a plugin".to_string()),
            };
            out.extend(why.map(|w| format!("{at}: {w}")));
            continue;
        }
        if path == operations::OPERATIONS {
            let why = match m.kind {
                Kind::Adapter => operations::read(bytes).map(|l| ops = Some(l)).err(),
                Kind::Plugin => {
                    Some("an adapter's persisted operations, and this is a plugin".to_string())
                }
            };
            ops_refused = why.is_some();
            out.extend(why.map(|w| format!("{at}: {w}")));
            continue;
        }
        let side = if path.starts_with(VIEW) {
            Side::View
        } else {
            Side::Driver
        };
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        match ext {
            "wasm" if modules.contains(path.as_str()) => {
                let (cap, kind) = if gate == Some(path.as_str()) {
                    (GATE_COMPONENT_MAX, "the gate component's cap")
                } else {
                    (MODULE_MAX, "a module's cap")
                };
                if len > cap {
                    out.push(format!("{at}: {len} bytes, over {kind} of {cap}"));
                }
            }
            "wasm" => out.push(format!(
                "{at}: a .wasm the manifest's wasm and view_wasm do not list"
            )),
            "js" | "mjs" => {
                begins(path);
                let said = code(m, path, bytes, side, &paths, &listed, &mut reached);
                out.extend(said.into_iter().map(|w| format!("{at}: {w}")));
            }
            "html" | "css" => {
                begins(path);
                let html = (ext == "html").then_some(&budget);
                let said = page(path, bytes, html, side, &paths, &listed, &mut reached);
                out.extend(said.into_iter().map(|w| format!("{at}: {w}")));
            }
            _ => out.push(format!(
                "{at}: not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"
            )),
        }
    }
    // As read_adapter: a refused operations file leaves nothing to hold the
    // table to.
    if let Some(t) = table.filter(|_| !ops_refused) {
        let why = paired(&t, ops.as_ref());
        out.extend(why.map(|w| format!("{}: {w}", routes::ROUTES)));
    }
    // A listed file no import or load of the plugin's reaches (a library's
    // own tools) runs in no driver and no view: its sha256 is held, not the
    // library rule. A reached file's own imports reach on.
    let mut said: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut todo: Vec<String> = reached.iter().cloned().collect();
    while let Some(path) = todo.pop() {
        let Some((path, bytes)) = libraries.remove_entry(path.as_str()) else {
            continue;
        };
        let mut more = BTreeSet::new();
        let side = if reviewed.contains(&sha256_hex(bytes).as_str()) {
            Side::Reviewed
        } else {
            Side::Library
        };
        begins(path);
        let got = code(m, path, bytes, side, &paths, &listed, &mut more);
        said.insert(path, got);
        todo.extend(more);
    }
    for (path, got) in said {
        let at = super::shown(path, true);
        out.extend(got.into_iter().map(|w| format!("{at}: {w}")));
    }
    for (path, (lib, _)) in &listed {
        if !paths.contains(path.as_str()) {
            out.push(format!(
                "{}: the manifest's vendor[{}] lists it, not in dist/",
                super::shown(path, plain_name(path)),
                super::shown(lib, true)
            ));
        }
    }
    for (path, field) in named(m) {
        if !paths.contains(path) {
            out.push(format!(
                "{}: the manifest's {field}, not in dist/",
                super::shown(path, plain_name(path))
            ));
        }
    }
    // A git upstream stands on a host the release names: the fetch of
    // part 3 goes there with no credential, and a host the release does
    // not name would take it where no rule of the request gate reaches.
    for v in &m.vendor {
        if let Some(Upstream::Git { host, .. }) = manifest::upstream(&v.upstream) {
            if !hosts.names(&host) {
                out.push(format!(
                    "{}: upstream {} names the host {}, and the release names none but {}",
                    super::shown(&format!("{VENDOR}{}", v.name), true),
                    super::shown(&v.upstream, true),
                    super::shown(&host, true),
                    hosts.listed().join(" ")
                ));
            }
        }
    }
    for (area, cap) in [
        (VIEW, VIEW_MAX),
        (VIEW_WASM, VIEW_WASM_MAX),
        (VENDOR, VENDOR_MAX),
        (WASM, WASM_MAX),
    ] {
        let n = sizes.get(area).copied().unwrap_or(0);
        if n > cap {
            out.push(format!("{area}: {n} bytes, over its cap of {cap}"));
        }
    }
    Vetted {
        sha256: sha256(files),
        refusals: out,
    }
}

/// Whether `path` is a name a browser, a shell's listing and vetting all
/// read alike: ASCII letters, digits and `._-/`, with no empty, `.` or
/// `..` part. A `%`, a `\\` or a space could each be read another way.
fn plain_name(path: &str) -> bool {
    path.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
        && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

/// Each file the manifest's vendor lists, by its path in the repository,
/// with its library and sha256.
fn vendor_files(m: &Manifest) -> BTreeMap<String, (&str, &str)> {
    m.vendor
        .iter()
        .flat_map(|v| {
            v.files.iter().map(move |(f, sha)| {
                (
                    format!("{VENDOR}{}/{f}", v.name),
                    (v.name.as_str(), sha.as_str()),
                )
            })
        })
        .collect()
}

/// The files the manifest names in `dist/`, each with its field, sorted.
fn named(m: &Manifest) -> Vec<(&str, String)> {
    let mut out: Vec<(&str, String)> = Vec::new();
    if let Some(d) = &m.driver {
        out.push((d, "driver".to_string()));
    }
    for v in &m.views {
        out.push((&v.entry, format!("views[{}].entry", v.id)));
    }
    for h in &m.hooks {
        out.push((
            &h.entry,
            format!("hooks[{}].entry", super::shown(&h.at, true)),
        ));
    }
    for w in &m.wasm {
        out.push((&w.path, format!("wasm[{}]", super::shown(&w.name, true))));
    }
    for w in &m.view_wasm {
        out.push((
            &w.path,
            format!("view_wasm[{}]", super::shown(&w.name, true)),
        ));
    }
    if let Some(a) = &m.adapter {
        out.push((&a.component, "adapter.component".to_string()));
    }
    out.retain(|(p, _)| p.starts_with(DIST));
    out.sort();
    out
}

/// The rules of a JavaScript file of the plugin's own: readable, no `eval`,
/// imports that stay in the plugin, calls its asks cover.
fn code(
    m: &Manifest,
    path: &str,
    bytes: &[u8],
    side: Side,
    paths: &BTreeSet<&str>,
    listed: &BTreeMap<String, (&str, &str)>,
    reached: &mut BTreeSet<String>,
) -> Vec<String> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return vec!["not UTF-8 text".to_string()];
    };
    let mut out: Vec<String> = Vec::new();
    let library = matches!(side, Side::Library | Side::Reviewed);
    if let Some((n, len)) = text
        .lines()
        .enumerate()
        .map(|(n, l)| (n + 1, l.chars().count()))
        .find(|(_, len)| *len > LINE_MAX && !library)
    {
        out.push(format!("line {n} is {len} characters, over {LINE_MAX}"));
    }
    let read = match side {
        Side::Reviewed => js::read_reviewed(text),
        Side::Library => js::read_library(text),
        Side::Driver => js::read(text),
        Side::View => js::read_view(text),
    };
    let facts = match read {
        Ok(f) => f,
        Err(why) => {
            out.push(format!("could not be read as JavaScript: {why}"));
            return out;
        }
    };
    out.extend(facts.refusals);
    for i in &facts.imports {
        reach(path, &i.spec, listed, reached);
        if let Some(why) = import(path, &i.spec, side, paths, listed) {
            out.push(format!(
                "line {}: imports {}, {why}",
                i.line,
                super::shown(&i.spec, false)
            ));
        } else if VIEW_PACKAGES.contains(&i.spec.as_str()) {
            // A name the kit's Solid does not export is an import error
            // the browser would only show when the view loads.
            out.extend(kit_fit(i));
        }
    }
    // A use of an interface the world lacks is said once, however many of
    // its functions the file calls.
    let known = functions();
    for misfit in facts.uses.iter().filter_map(|u| fit(m, &known, u)) {
        if !out.contains(&misfit) {
            out.push(misfit);
        }
    }
    out
}

/// The listed file `spec` names from `from`, if it names one, into
/// `reached`.
fn reach(
    from: &str,
    spec: &str,
    listed: &BTreeMap<String, (&str, &str)>,
    reached: &mut BTreeSet<String>,
) {
    if let Ok(to) = resolve(from, spec) {
        if listed.contains_key(&to) {
            reached.insert(to);
        }
    }
}

/// Why a module `spec` imported from `from` breaks the rules of its side;
/// None when it keeps them.
fn import(
    from: &str,
    spec: &str,
    side: Side,
    paths: &BTreeSet<&str>,
    listed: &BTreeMap<String, (&str, &str)>,
) -> Option<String> {
    // A reviewed library keeps every rule of imports of a library.
    let side = match side {
        Side::Reviewed => Side::Library,
        s => s,
    };
    if spec.starts_with("./") || spec.starts_with("../") {
        return local(from, spec, side, paths, listed);
    }
    if let Some(why) = outside(spec) {
        return Some(why);
    }
    if spec.starts_with('/') {
        return Some("an absolute path".to_string());
    }
    match side {
        Side::Driver if spec == js::TEHAS => None,
        Side::View | Side::Library if VIEW_PACKAGES.contains(&spec) => None,
        Side::View if spec == js::TEHAS => Some("which only a driver may".to_string()),
        Side::Library if spec == js::TEHAS => {
            Some("which only the plugin's own driver code may".to_string())
        }
        _ => Some("a package".to_string()),
    }
}

/// The kit's Solid, as the release ships it: the one file the gate serves
/// as both packages, and the one list of names vetting holds imports to.
const KIT_LIBRARY: &str = include_str!("../../../../host/fun/kit/vendor/solid.js");

/// The names the kit's Solid exports, read once from the library.
fn kit_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| kit::exports(KIT_LIBRARY))
}

/// Why an import of the kit's Solid (`solid-js`, `@solidjs/web`) takes a
/// name the kit does not export: each such name, one line. The gate maps
/// both packages to one module of the kit, so its exports are the whole
/// of what a view or a listed library may take from them.
fn kit_fit(i: &js::Import) -> Vec<String> {
    let exports = kit_names();
    let held = |n: &str| exports.iter().any(|e| e == n);
    let mut out = Vec::new();
    if i.default && !held("default") {
        out.push(format!(
            "line {}: imports the default of {}, which the kit's Solid does not export",
            i.line,
            super::shown(&i.spec, false)
        ));
    }
    for n in &i.named {
        if !held(n) {
            out.push(format!(
                "line {}: imports {} from {}, which the kit's Solid does not export",
                i.line,
                super::shown(n, super::is_key(n)),
                super::shown(&i.spec, false)
            ));
        }
    }
    out
}

/// Why an address is outside the plugin: a scheme or a host.
fn outside(spec: &str) -> Option<String> {
    if spec.starts_with("node:") {
        return Some("a node: module".to_string());
    }
    let scheme = spec
        .split_once(':')
        .is_some_and(|(s, _)| !s.is_empty() && !s.contains('/'));
    (scheme || spec.starts_with("//")).then(|| "an outside URL".to_string())
}

/// Why a relative address from `from` is not a file its side may load.
fn local(
    from: &str,
    spec: &str,
    side: Side,
    paths: &BTreeSet<&str>,
    listed: &BTreeMap<String, (&str, &str)>,
) -> Option<String> {
    let to = match resolve(from, spec) {
        Ok(to) => to,
        Err(why) => return Some(why),
    };
    let kit = KIT_FILES.contains(&to.as_str());
    match side {
        Side::View if !(to.starts_with(VIEW) || listed.contains_key(&to)) => {
            return Some("outside dist/view/ and dist/vendor/".to_string())
        }
        Side::View if kit => return None,
        Side::Library if !listed.contains_key(&to) => {
            return Some("not a file the manifest's vendor lists".to_string())
        }
        _ => {}
    }
    (!paths.contains(to.as_str())).then(|| "which is not in dist/".to_string())
}

/// The origin every file of `dist/` is read under, at its path in the
/// repository, so a resolved address shows which file it names.
const ORIGIN: &str = "https://plugin.invalid/";

/// The file of `dist/` that `spec` names from the file at `from`, as the
/// URL parser of the WHATWG URL standard resolves it (a browser's own):
/// its query and fragment dropped. Err: why it names none. An address with
/// a scheme is refused, whatever it names (`https:a.html` is a path on an
/// https origin and a host on an http one), but `data:`, which is never a
/// file of `dist/` and which the caller may keep for an image. A backslash or
/// an ASCII control character is refused outright: a browser reads a `\`
/// as a `/`, and drops a tab or a line feed anywhere and a control at
/// either end, so the address it reads is not the one written.
fn resolve(from: &str, spec: &str) -> Result<String, String> {
    if spec.chars().any(|c| c == '\\' || c.is_ascii_control()) {
        return Err(
            "a backslash or a control character, which a browser reads as another address"
                .to_string(),
        );
    }
    if scheme(spec).is_some_and(|s| !s.eq_ignore_ascii_case("data")) {
        return Err("an outside URL".to_string());
    }
    let base = url::Url::parse(ORIGIN)
        .and_then(|o| o.join(from))
        .map_err(|_| "outside dist/".to_string())?;
    let to = base
        .join(spec)
        .map_err(|e| format!("not an address a browser reads ({e})"))?;
    if to.origin() != base.origin() {
        return Err("an outside URL".to_string());
    }
    let path = to.path().strip_prefix('/').unwrap_or_default();
    if !path.starts_with(DIST) || path.len() == DIST.len() {
        return Err("outside dist/".to_string());
    }
    Ok(path.to_string())
}

/// The scheme `spec` starts with, as the URL parser reads one past
/// leading spaces: a letter, then letters, digits, `+`, `-` and `.`, then
/// a `:`.
fn scheme(spec: &str) -> Option<&str> {
    let (s, _) = spec.trim_ascii_start().split_once(':')?;
    let mut b = s.bytes();
    (b.next().is_some_and(|c| c.is_ascii_alphabetic())
        && b.all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c)))
    .then_some(s)
}

/// The rules of a page (`html`: what all the pages may still build) or a
/// style sheet: what it loads stays in the plugin, and a page holds no
/// script of its own.
fn page(
    path: &str,
    bytes: &[u8],
    html: Option<&page::Budget>,
    side: Side,
    paths: &BTreeSet<&str>,
    listed: &BTreeMap<String, (&str, &str)>,
    reached: &mut BTreeSet<String>,
) -> Vec<String> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return vec!["not UTF-8 text".to_string()];
    };
    let read = if let Some(budget) = html {
        web::html_within(text, budget)
    } else {
        web::css(text)
    };
    let mut out = read.refusals;
    for r in &read.refs {
        let url = r.url.as_str();
        reach(path, url, listed, reached);
        if url.is_empty() || url.starts_with('#') {
            continue;
        }
        let why = if url.starts_with("data:") && !r.code {
            None
        } else if url.starts_with('/') && !url.starts_with("//") {
            Some("an absolute path".to_string())
        } else {
            local(path, url, side, paths, listed)
        };
        if let Some(why) = why {
            out.push(format!(
                "line {}: loads {}, {why}",
                r.line,
                super::shown(url, false)
            ));
        }
    }
    out
}

/// What a call needs of the asks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Need {
    Git,
    Model,
    Module,
}

/// What each call needs, by the floating file's part 5 table: a function
/// as `<interface>.<function>`, or a whole interface as `<interface>.*`.
/// `fs` needs none: a run always reads and writes its own `/out`, and the
/// path, which only the run knows, decides the rest.
const NEEDS: [(&str, Need); 3] = [
    ("git.*", Need::Git),
    ("model.*", Need::Model),
    ("wasm.load", Need::Module),
];

impl Need {
    fn of(interface: &str, function: &str) -> Option<Need> {
        let whole = format!("{interface}.*");
        let one = format!("{interface}.{function}");
        NEEDS
            .iter()
            .find(|(at, _)| *at == whole || *at == one)
            .map(|(_, n)| *n)
    }

    fn met(self, m: &Manifest) -> bool {
        let asks = || m.asks.iter().map(String::as_str);
        match self {
            Need::Git => asks().any(|a| a == "product" || a == "history"),
            Need::Model => asks().any(is_model_budget),
            Need::Module => !m.wasm.is_empty(),
        }
    }

    fn says(self) -> &'static str {
        match self {
            Need::Git => "product or history",
            Need::Model => "model:<tokens>",
            Need::Module => "a module the manifest's wasm lists",
        }
    }
}

/// The world's functions as JavaScript names them: each interface and its
/// functions in lower camel case. A resource's methods are not the
/// interface's.
fn functions() -> BTreeMap<&'static str, Vec<String>> {
    let mut out: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for l in FUNCTIONS
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let parts: Vec<&str> = l.split('.').collect();
        let entry = out.entry(parts[0]).or_default();
        if let [_, f] = parts[..] {
            entry.push(camel(f));
        }
    }
    out
}

fn camel(kebab: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in kebab.chars() {
        if c == '-' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether the asks of `m` cover a call of `interface.function`, by WIT's
/// names: what vetting holds each use of the API to. A law of
/// `tehas-plugin-api` (`tests/dist_fit.rs`) holds it to the grants a run
/// is given.
pub fn covers(m: &Manifest, interface: &str, function: &str) -> bool {
    Need::of(interface, &camel(function)).is_none_or(|n| n.met(m))
}

/// Why a use of the API does not fit the asks: a function the world does
/// not have, or a grant the asks do not hold.
fn fit(m: &Manifest, known: &BTreeMap<&str, Vec<String>>, u: &js::Use) -> Option<String> {
    let (named, needs): (String, BTreeSet<Need>) = match (&u.interface, &u.function) {
        (None, _) => (
            format!("the whole {} API", js::TEHAS),
            known
                .iter()
                .flat_map(|(i, fs)| fs.iter().filter_map(|f| Need::of(i, f)))
                .collect(),
        ),
        (Some(i), f) => {
            let Some(fs) = known.get(i.as_str()) else {
                return Some(format!(
                    "uses {}, which {} does not have",
                    super::shown(i, super::is_key(i)),
                    world()
                ));
            };
            match f {
                Some(f) if !fs.contains(f) => {
                    return Some(format!(
                        "uses {}.{}, which {} does not have",
                        super::shown(i, super::is_key(i)),
                        super::shown(f, super::is_key(f)),
                        world()
                    ))
                }
                Some(f) => (format!("{i}.{f}"), Need::of(i, f).into_iter().collect()),
                None => (
                    i.clone(),
                    fs.iter().filter_map(|f| Need::of(i, f)).collect(),
                ),
            }
        }
    };
    needs
        .into_iter()
        .find(|n| !n.met(m))
        .map(|n| format!("uses {named}, which needs {}", n.says()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::manifest;
    use serde_json::{json, Value};

    /// The manifest of a driver, with `extra`'s fields over it.
    fn manifest(extra: impl serde::Serialize) -> Manifest {
        let extra = serde_json::to_value(extra).unwrap();
        let mut m = json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "asks": [], "timeout": 60, "driver": "dist/driver/main.js"
        });
        for (k, v) in extra.as_object().unwrap() {
            m[k] = v.clone();
        }
        manifest::read(m.to_string().as_bytes(), "demo").unwrap()
    }

    fn files(list: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        list.iter()
            .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
            .collect()
    }

    fn with(mut got: Vec<(String, Vec<u8>)>, path: &str, bytes: Vec<u8>) -> Vec<(String, Vec<u8>)> {
        got.push((path.to_string(), bytes));
        got
    }

    const MAIN: &str =
        "import { fs } from \"tehas\";\nexport function run(ctx) { fs.write(\"/out/a\", ctx); }\n";

    fn refused(m: &Manifest, got: &[(String, Vec<u8>)]) -> Vec<String> {
        vet(m, got, crate::plugin::hosts::shipped()).refusals
    }

    /// A wasm module's bytes: a core module's header, padded.
    fn module(len: usize) -> Vec<u8> {
        let mut b = b"\0asm\x01\0\0\0".to_vec();
        b.resize(len.max(8), 0);
        b
    }

    #[test]
    fn hoststats_dist_keeps_every_rule() {
        let m = manifest(json!({
            "asks": ["view:host", "feed:host", "action:refresh"],
            "actions": {"refresh": {"label": "Refresh"}},
            "views": [{"id": "host", "entry": "dist/view/index.html", "open": "dock"}],
            "solid": "2.0.3"
        }));
        let got = files(&[
            (
                "dist/driver/main.js",
                "import { fs, log } from \"tehas\";\nimport { FEED, OUT } from \"./host.js\";\nexport function run(ctx) {\n  const b = fs.read(FEED);\n  fs.write(OUT, b);\n  log(`copied ${b.length}`);\n}\n",
            ),
            (
                "dist/driver/host.js",
                "export const FEED = \"/feed/host.json\";\nexport const OUT = \"/out/host.json\";\n",
            ),
            (
                "dist/view/index.html",
                "<!doctype html>\n<link rel=\"stylesheet\" href=\"theme.css\">\n<link rel=\"stylesheet\" href=\"_kit/kit.css\">\n<script type=\"module\" src=\"host.js\"></script>\n",
            ),
            ("dist/view/theme.css", ":root { --a: 1px; }\n"),
            (
                "dist/view/host.js",
                "import { template as _$template } from \"@solidjs/web\";\nimport { createSignal } from \"solid-js\";\nimport { island } from \"./_kit/island.js\";\nimport { render } from \"./lib/render.js\";\n",
            ),
            ("dist/view/lib/render.js", "export const render = (a) => a / 2;\n"),
        ]);
        let v = vet(&m, &got, crate::plugin::hosts::shipped());
        assert!(v.refusals.is_empty(), "{:?}", v.refusals);
        assert_eq!(v.sha256, sha256(&got));
    }

    /// The hash of `dist/` is the sha256 of the listing `sha256sum` prints
    /// for its files in byte order of their names, so a person or a
    /// workflow gets it with
    /// `find dist -type f | LC_ALL=C sort | xargs sha256sum | sha256sum`.
    #[test]
    fn the_hash_of_dist_is_the_hash_of_its_sorted_listing() {
        let got = files(&[("dist/b/c.css", "y\n"), ("dist/a.js", "x\n")]);
        // Taken with the pipeline above on these two files.
        assert_eq!(
            sha256(&got),
            "ed3ce29734c3561d1e5b78231ce2bb4c41fbd2c98e11c55fee98bdc42ef2a4db"
        );
        let mut reordered = got.clone();
        reordered.reverse();
        assert_eq!(sha256(&reordered), sha256(&got));
        let renamed = files(&[("dist/b/c.css", "y\n"), ("dist/b.js", "x\n")]);
        assert_ne!(sha256(&renamed), sha256(&got));
        let changed = files(&[("dist/b/c.css", "y\n"), ("dist/a.js", "z\n")]);
        assert_ne!(sha256(&changed), sha256(&got));
        assert_eq!(
            sha256(&[]),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    /// An adapter's release carries its route table at dist/routes.json and
    /// its persisted operations at dist/operations.json, each read as its
    /// schema has it, and no other JSON file.
    #[test]
    fn an_adapter_keeps_its_route_table_at_one_path() {
        let m = manifest::read(
            include_bytes!("../../../../api/fixtures/manifest/valid/adapter.json"),
            "relay",
        )
        .unwrap();
        let table = r#"{"mapping": 1,
            "origins": [{"id": "api", "host": "api.example.com", "credential": "factory"}],
            "routes": [{"operation": "issues.get", "kind": "rest", "origin": "api",
                "pools": ["calls"], "credential": "factory"}]}"#;
        let base = files(&[("dist/wasm/relay.wasm", "")]);
        let got = with(base.clone(), "dist/routes.json", table.into());
        assert_eq!(refused(&m, &got), Vec::<String>::new());
        let got = with(
            base.clone(),
            "dist/routes.json",
            table.replace("\"mapping\": 1", "\"mapping\": 2").into(),
        );
        assert_eq!(
            refused(&m, &got),
            ["dist/routes.json: mapping is 1, as api/adapter-routes.schema.json has it"]
        );
        let got = with(base.clone(), "dist/wasm/routes.json", table.into());
        assert_eq!(
            refused(&m, &got),
            ["dist/wasm/routes.json: not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"]
        );
        let list = include_str!("../../../../api/adapter-operations.sample.json");
        let got = with(base.clone(), "dist/operations.json", list.into());
        assert_eq!(refused(&m, &got), Vec::<String>::new());
        let got = with(
            base.clone(),
            "dist/operations.json",
            list.replace("\"corpus\": 2", "\"corpus\": 1").into(),
        );
        assert_eq!(
            refused(&m, &got),
            ["dist/operations.json: corpus is 2, as api/adapter-operations.schema.json has it"]
        );
        let got = with(base, "dist/view/operations.json", list.into());
        assert_eq!(
            refused(&m, &got),
            ["dist/view/operations.json: not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"]
        );
    }

    const SAMPLE_ROUTES: &str = include_str!("../../../../api/adapter-routes.sample.json");
    const SAMPLE_OPS: &str = include_str!("../../../../api/adapter-operations.sample.json");
    const UNNAMED: &str = "dist/routes.json: a route of kind GraphQL names an operation of dist/operations.json, as api/adapter-routes.schema.json has it";
    const RETYPED: &str = "dist/routes.json: a route of kind GraphQL has its operation's type, a query when left out, as api/adapter-routes.schema.json has it";

    /// What vetting says of an adapter's two files, and only of them.
    fn vetted_pair(routes: &str, ops: Option<&str>) -> Vec<String> {
        let m = manifest::read(
            include_bytes!("../../../../api/fixtures/manifest/valid/adapter.json"),
            "relay",
        )
        .unwrap();
        let mut got = files(&[("dist/wasm/relay.wasm", ""), ("dist/routes.json", routes)]);
        got.extend(ops.map(|o| ("dist/operations.json".to_string(), o.as_bytes().to_vec())));
        vet(&m, &got, crate::plugin::hosts::shipped())
            .refusals
            .into_iter()
            .filter(|w| {
                w.starts_with("dist/routes.json: ") || w.starts_with("dist/operations.json: ")
            })
            .collect()
    }

    /// The sample's route table with its route of kind GraphQL bent, and
    /// the port method that sends it naming its new operation.
    fn graphql_route(field: &str, word: &str) -> String {
        let v = json!(word);
        let mut t: Value = serde_json::from_str(SAMPLE_ROUTES).unwrap();
        if field == "operation" {
            t["methods"]["tickets.extras"]["operations"][1] = v.clone();
        }
        t["routes"][2][field] = v;
        t.to_string()
    }

    /// The pair read gives the table and the operations back whole.
    #[test]
    fn the_pair_read_gives_back_both_files() {
        let a = read_adapter(SAMPLE_ROUTES.as_bytes(), Some(SAMPLE_OPS.as_bytes()), None).unwrap();
        assert_eq!(a.routes, routes::read(SAMPLE_ROUTES.as_bytes()).unwrap());
        assert_eq!(
            a.operations,
            Some(operations::read(SAMPLE_OPS.as_bytes()).unwrap())
        );
    }

    /// A route of kind GraphQL names an operation the list holds, of its
    /// type: the pair read refuses a name the list lacks, a list that is
    /// not there and a type that differs.
    #[test]
    fn a_graphql_route_names_an_operation_of_the_list() {
        let missing = graphql_route("operation", "TicketNotes");
        let refused =
            |r: &str, o: Option<&str>| read_adapter(r.as_bytes(), o.map(str::as_bytes), None).err();
        assert_eq!(
            refused(&missing, Some(SAMPLE_OPS)).as_deref(),
            Some(UNNAMED)
        );
        assert_eq!(refused(SAMPLE_ROUTES, None).as_deref(), Some(UNNAMED));
        let mutation = graphql_route("type", "mutation");
        assert_eq!(
            refused(&mutation, Some(SAMPLE_OPS)).as_deref(),
            Some(RETYPED)
        );
        // A route of no type is a query, and so is the sample's operation.
        let mut untyped: Value = serde_json::from_str(SAMPLE_ROUTES).unwrap();
        untyped["routes"][2].as_object_mut().unwrap().remove("type");
        assert_eq!(refused(&untyped.to_string(), Some(SAMPLE_OPS)), None);
        let label_add = graphql_route("operation", "LabelAdd");
        assert_eq!(
            refused(&label_add, Some(SAMPLE_OPS)).as_deref(),
            Some(RETYPED)
        );
    }

    /// An operation named twice is refused by the pair read and by
    /// vetting, whichever of its two types comes first.
    #[test]
    fn an_operation_named_twice_is_refused_in_either_order() {
        const TWICE: &str = "dist/operations.json: the operation TicketExtras is named twice";
        let sample: Value = serde_json::from_str(SAMPLE_OPS).unwrap();
        let query = sample["operations"][0].clone();
        let mut mutation = query.clone();
        mutation["type"] = json!("mutation");
        for typed in ["query", "mutation"] {
            let routes = graphql_route("type", typed);
            for pair in [[&query, &mutation], [&mutation, &query]] {
                let mut l = sample.clone();
                l["operations"] = json!(pair);
                let l = l.to_string();
                let read = read_adapter(routes.as_bytes(), Some(l.as_bytes()), None).err();
                assert_eq!(read.as_deref(), Some(TWICE), "{typed} {l}");
                assert_eq!(vetted_pair(&routes, Some(&l)), [TWICE], "{typed} {l}");
            }
        }
    }

    /// Vetting and the pair read agree on the two files: both accept, or
    /// both refuse, the pair read with vetting's first word of the two.
    #[test]
    fn vetting_and_the_pair_read_agree() {
        let rest_only = r#"{"mapping": 1,
            "origins": [{"id": "api", "host": "api.example.com", "credential": "factory"}],
            "routes": [{"operation": "issues.get", "kind": "rest", "origin": "api",
                "pools": ["calls"], "credential": "factory"}]}"#;
        let bad_routes = SAMPLE_ROUTES.replace("\"mapping\": 1", "\"mapping\": 2");
        let bad_ops = SAMPLE_OPS.replace("\"corpus\": 2", "\"corpus\": 1");
        let missing = graphql_route("operation", "TicketNotes");
        let mutation = graphql_route("type", "mutation");
        let cases: [(&str, Option<&str>, Option<&str>); 10] = [
            (SAMPLE_ROUTES, Some(SAMPLE_OPS), None),
            (rest_only, None, None),
            (rest_only, Some(SAMPLE_OPS), None),
            (SAMPLE_ROUTES, None, Some(UNNAMED)),
            (&missing, Some(SAMPLE_OPS), Some(UNNAMED)),
            (&mutation, Some(SAMPLE_OPS), Some(RETYPED)),
            (&bad_routes, Some(SAMPLE_OPS), Some("dist/routes.json: mapping is 1, as api/adapter-routes.schema.json has it")),
            (SAMPLE_ROUTES, Some(&bad_ops), Some("dist/operations.json: corpus is 2, as api/adapter-operations.schema.json has it")),
            (&missing, Some(&bad_ops), Some("dist/operations.json: corpus is 2, as api/adapter-operations.schema.json has it")),
            (&bad_routes, Some(&bad_ops), Some("dist/operations.json: corpus is 2, as api/adapter-operations.schema.json has it")),
        ];
        for (n, (r, o, want)) in cases.into_iter().enumerate() {
            let read = read_adapter(r.as_bytes(), o.map(str::as_bytes), None).err();
            let vetted = vetted_pair(r, o);
            assert_eq!(read.as_deref(), want, "case {n}: the pair read");
            assert_eq!(
                vetted.first().map(String::as_str),
                want,
                "case {n}: vetting"
            );
        }
    }

    #[test]
    fn only_known_files_are_kept() {
        let m = manifest(json!({"wasm": {"score": {"path": "dist/wasm/score.wasm"}}}));
        let base = files(&[("dist/driver/main.js", MAIN)]);
        let ok = with(base.clone(), "dist/wasm/score.wasm", module(64));
        assert!(refused(&m, &ok).is_empty(), "{:?}", refused(&m, &ok));
        for (path, why) in [
            ("dist/wasm/score.cwasm", "not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"),
            ("dist/lib/native.so", "not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"),
            ("dist/view/logo.png", "not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"),
            ("dist/driver/main.js.map", "not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"),
            ("dist/view/routes.json", "not a file dist/ may hold: JS, HTML, CSS, a core .wasm the manifest lists, a vendor file it lists, or an adapter's dist/routes.json and dist/operations.json"),
            ("dist/routes.json", "an adapter's route table, and this is a plugin"),
            ("dist/operations.json", "an adapter's persisted operations, and this is a plugin"),
            ("dist/wasm/other.wasm", "a .wasm the manifest's wasm and view_wasm do not list"),
            ("dist/view/_kit/island.js", "the kit's place, which the gate serves"),
            ("dist/a\nb.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist/a\\b.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist/a b.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist/a\"b.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist/a%2eb.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist/x/../a.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist/./a.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist//a.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
            ("dist/\u{e4}.js", "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part"),
        ] {
            let got = with(ok.clone(), path, b"x".to_vec());
            let at = if why.starts_with("a name vetting") {
                super::super::shown(path, false)
            } else {
                path.to_string()
            };
            assert_eq!(refused(&m, &got), [format!("{at}: {why}")], "{path}");
        }
    }

    #[test]
    fn the_manifest_s_paths_must_be_in_dist() {
        let m = manifest(json!({
            "asks": ["view:host"],
            "views": [{"id": "host", "entry": "dist/view/index.html", "open": "dock"}],
            "wasm": {"score": {"path": "dist/wasm/score.wasm"}},
            "view_wasm": {"draw": {"path": "dist/view/wasm/draw.wasm"}}
        }));
        let got = files(&[("dist/view/index.html", "<p>x</p>")]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/driver/main.js: the manifest's driver, not in dist/",
                "dist/view/wasm/draw.wasm: the manifest's view_wasm[draw], not in dist/",
                "dist/wasm/score.wasm: the manifest's wasm[score], not in dist/",
            ]
        );
    }

    #[test]
    fn each_area_keeps_its_size_cap() {
        let m = manifest(json!({
            "wasm": {
                "a": {"path": "dist/wasm/a.wasm"}, "b": {"path": "dist/wasm/b.wasm"},
                "c": {"path": "dist/wasm/c.wasm"}, "d": {"path": "dist/wasm/d.wasm"},
                "e": {"path": "dist/wasm/e.wasm"}
            },
            "view_wasm": {
                "f": {"path": "dist/view/wasm/f.wasm"}, "g": {"path": "dist/view/wasm/g.wasm"},
                "h": {"path": "dist/view/wasm/h.wasm"}
            }
        }));
        let seven = (7 << 20) as usize;
        let mut got = files(&[("dist/driver/main.js", MAIN)]);
        for n in ["a", "b", "c", "d"] {
            got.push((format!("dist/wasm/{n}.wasm"), module(seven)));
        }
        got.push(("dist/wasm/e.wasm".into(), module(MODULE_MAX as usize)));
        for n in ["f", "g"] {
            got.push((format!("dist/view/wasm/{n}.wasm"), module(seven)));
        }
        got.push(("dist/view/wasm/h.wasm".into(), module((2 << 20) + 1)));
        let css = format!(
            ".a{{}}\n{}",
            "/* pad */\n".repeat((VIEW_MAX as usize) / 10 + 1)
        );
        got.push(("dist/view/big.css".into(), css.into_bytes()));
        assert_eq!(
            refused(&m, &got),
            [
                "dist/view/: 524295 bytes, over its cap of 524288",
                "dist/view/wasm/: 16777217 bytes, over its cap of 16777216",
                "dist/wasm/: 37748736 bytes, over its cap of 33554432",
            ]
        );
        // A part at its cap exactly is kept.
        let at_cap = format!(".a{{}}\n{}", " ".repeat(VIEW_MAX as usize - 5));
        let got = files(&[("dist/driver/main.js", MAIN), ("dist/view/a.css", &at_cap)]);
        assert_eq!(at_cap.len() as u64, VIEW_MAX);
        assert!(refused(&manifest(json!({})), &got).is_empty());
        let over = with(got, "dist/view/b.css", b" ".to_vec());
        assert_eq!(
            refused(&manifest(json!({})), &over),
            ["dist/view/: 524289 bytes, over its cap of 524288"]
        );
        // One module over its own cap is said by name.
        let mut one = files(&[("dist/driver/main.js", MAIN)]);
        one.push(("dist/wasm/a.wasm".into(), module(MODULE_MAX as usize + 1)));
        let m = manifest(json!({"wasm": {"a": {"path": "dist/wasm/a.wasm"}}}));
        assert_eq!(
            refused(&m, &one),
            ["dist/wasm/a.wasm: 8388609 bytes, over a module's cap of 8388608"]
        );
    }

    /// Pad `b` to `len` bytes with a custom section: id 0, its size in
    /// LEB128, a short name, then zeros. A decoder reads it in a module
    /// and in a component alike.
    fn pad(b: &mut Vec<u8>, len: usize) {
        const NAME: &[u8] = b"vet-pad";
        fn leb(n: u64) -> Vec<u8> {
            let mut out = Vec::new();
            let mut n = n;
            loop {
                let mut byte = (n & 0x7f) as u8;
                n >>= 7;
                if n != 0 {
                    byte |= 0x80;
                }
                out.push(byte);
                if n == 0 {
                    return out;
                }
            }
        }
        let name = leb(NAME.len() as u64);
        for size_len in 1..=5 {
            // The size covers the name's length, the name and the zeros:
            // the section content whole, not the zeros alone.
            let Some(content) = len.checked_sub(b.len() + 1 + size_len) else {
                continue;
            };
            if content < name.len() + NAME.len() {
                continue;
            }
            if leb(content as u64).len() != size_len {
                continue;
            }
            b.push(0);
            b.extend(leb(content as u64));
            b.extend(name.clone());
            b.resize(len, 0);
            return;
        }
        unreachable!("no custom section reaches {len}");
    }

    /// A component's bytes: the component header, padded to `len` with a
    /// custom section, the way a componentize-js build stands at a gate
    /// hook's entry.
    fn component(len: usize) -> Vec<u8> {
        let mut b = b"\0asm\x0d\x00\x01\0".to_vec();
        pad(&mut b, len);
        b
    }

    /// The manifest of a gated plugin: its hook at the point names the
    /// component entry, listed under `wasm` beside the core module.
    fn gated() -> Manifest {
        manifest(json!({
            "asks": ["product", "hook:before:cycle.started"],
            "hooks": [{"at": "hook:before:cycle.started",
                       "entry": "dist/wasm/gate.wasm"}],
            "wasm": {"gate": {"path": "dist/wasm/gate.wasm"},
                     "score": {"path": "dist/wasm/score.wasm"}},
        }))
    }

    /// The gate runs its entry as a component, so that one module is
    /// held to the door's component cap, not to the 8 MiB of a core
    /// module: a componentize-js hook passes vetting. Every other module
    /// keeps its own cap: the same bytes listed where no component runs,
    /// a core module beside the entry, a view's module and an adapter's
    /// component are all refused at 8 MiB, and a component past the
    /// door's cap is refused at vetting, naming the cap.
    #[test]
    fn the_gate_component_is_held_to_the_door_s_cap_and_no_other_gains_it() {
        let m = gated();
        assert_eq!(GATE_COMPONENT_MAX, super::super::door::COMPONENT_MAX as u64);
        assert_eq!(read_max_of(&m, "dist/wasm/gate.wasm"), GATE_COMPONENT_MAX);
        assert_eq!(read_max_of(&m, "dist/wasm/score.wasm"), MODULE_MAX);
        assert_eq!(read_max_of(&m, "dist/driver/main.js"), FILE_MAX);
        assert_eq!(
            read_max("dist/wasm/gate.wasm"),
            MODULE_MAX,
            "by path alone it is still a module"
        );
        let large = (8 << 20) + 1;
        let mut got = files(&[("dist/driver/main.js", MAIN)]);
        got.push(("dist/wasm/gate.wasm".into(), component(large)));
        got.push(("dist/wasm/score.wasm".into(), module(64)));
        assert!(refused(&m, &got).is_empty(), "{:?}", refused(&m, &got));
        // The same bytes at a listed path the gate runs no component at:
        // an ordinary module, held to a module's cap.
        let js_hook = manifest(json!({
            "asks": ["product", "hook:before:cycle.started"],
            "hooks": [{"at": "hook:before:cycle.started",
                       "entry": "dist/hook/before.js"}],
            "wasm": {"gate": {"path": "dist/wasm/gate.wasm"}},
        }));
        let mut got = files(&[
            ("dist/driver/main.js", MAIN),
            (
                "dist/hook/before.js",
                "export function run(c) { return c; }\n",
            ),
        ]);
        got.push(("dist/wasm/gate.wasm".into(), component(large)));
        assert_eq!(
            refused(&js_hook, &got),
            [format!(
                "dist/wasm/gate.wasm: {large} bytes, over a module's cap of {}",
                MODULE_MAX
            )],
        );
        // A core module past its cap under dist/wasm/, beside a gate
        // entry that stands and is kept, is still refused.
        let mut got = files(&[("dist/driver/main.js", MAIN)]);
        got.push(("dist/wasm/gate.wasm".into(), component(64)));
        got.push(("dist/wasm/score.wasm".into(), module(large)));
        assert_eq!(
            refused(&m, &got),
            [format!(
                "dist/wasm/score.wasm: {large} bytes, over a module's cap of {}",
                MODULE_MAX
            )],
        );
        // A view's module and an adapter's component keep the module cap.
        let view = manifest(json!({
            "view_wasm": {"draw": {"path": "dist/view/wasm/draw.wasm"}}
        }));
        let mut got = files(&[("dist/driver/main.js", MAIN)]);
        got.push(("dist/view/wasm/draw.wasm".into(), module(large)));
        assert_eq!(
            refused(&view, &got),
            [format!(
                "dist/view/wasm/draw.wasm: {large} bytes, over a module's cap of {}",
                MODULE_MAX
            )],
        );
        let a = manifest::read(
            include_bytes!("../../../../api/fixtures/manifest/valid/adapter.json"),
            "relay",
        )
        .unwrap();
        let got = vec![("dist/wasm/relay.wasm".to_string(), module(large))];
        assert_eq!(
            refused(&a, &got),
            [format!(
                "dist/wasm/relay.wasm: {large} bytes, over a module's cap of {}",
                MODULE_MAX
            )],
        );
        // Past the door's cap the gate's component is refused too, its
        // own cap named.
        let over = super::super::door::COMPONENT_MAX + 1;
        let mut got = files(&[("dist/driver/main.js", MAIN)]);
        got.push(("dist/wasm/gate.wasm".into(), component(over)));
        got.push(("dist/wasm/score.wasm".into(), module(64)));
        let why = refused(&m, &got)
            .into_iter()
            .find(|w| w.starts_with("dist/wasm/gate.wasm: "))
            .expect("the oversized component is refused");
        assert_eq!(
            why,
            format!(
                "dist/wasm/gate.wasm: {over} bytes, over the gate component's cap of {}",
                super::super::door::COMPONENT_MAX
            ),
        );
    }

    #[test]
    fn the_vendor_cap_and_its_files_are_held_to_the_manifest() {
        let big = "x".repeat((8 << 20) + 1);
        let small = "export const pad = 1;\n";
        let m = manifest(json!({"vendor": {"pad": {
            "version": "1.0.0", "upstream": "npm:pad@1.0.0",
            "files": {
                "pad.js": crate::sum::sha256_hex(small.as_bytes()),
                "big.js": crate::sum::sha256_hex(big.as_bytes()),
                "gone.js": crate::sum::sha256_hex(b"gone")
            }
        }}}));
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/vendor/pad/pad.js", small),
            ("dist/vendor/pad/big.js", &big),
            ("dist/vendor/pad/extra.js", small),
            ("dist/vendor/other/x.js", small),
        ]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/vendor/other/x.js: not a file the manifest's vendor lists",
                "dist/vendor/pad/extra.js: not a file the manifest's vendor lists",
                "dist/vendor/pad/gone.js: the manifest's vendor[pad] lists it, not in dist/",
                "dist/vendor/: 8388675 bytes, over its cap of 8388608",
            ]
        );
        let changed = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/vendor/pad/pad.js", "export const pad = 2;\n"),
        ]);
        let m = manifest(json!({"vendor": {"pad": {
            "version": "1.0.0", "upstream": "npm:pad@1.0.0",
            "files": {"pad.js": crate::sum::sha256_hex(small.as_bytes())}
        }}}));
        assert_eq!(
            refused(&m, &changed),
            ["dist/vendor/pad/pad.js: its sha256 is not the one vendor[pad] lists"]
        );
    }

    #[test]
    fn own_code_is_readable_and_a_listed_library_is_exempt() {
        let long = format!("export const a = \"{}\";\n", "x".repeat(990));
        let ok = format!("export const a = \"{}\";\n", "x".repeat(980));
        assert_eq!(ok.trim_end().chars().count(), 1000);
        let m = manifest(json!({"vendor": {"min": {
            "version": "1.0.0", "upstream": "npm:min@1.0.0",
            "files": {"min.js": crate::sum::sha256_hex(long.as_bytes())}
        }}}));
        let base = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/vendor/min/min.js", &long),
            ("dist/driver/ok.js", &ok),
        ]);
        assert!(refused(&m, &base).is_empty(), "{:?}", refused(&m, &base));
        let got = with(
            base.clone(),
            "dist/driver/long.js",
            long.clone().into_bytes(),
        );
        assert_eq!(
            refused(&m, &got),
            ["dist/driver/long.js: line 1 is 1010 characters, over 1000"]
        );
        let just_over = format!("export const a = \"{}\";\n", "x".repeat(981));
        let got = with(base.clone(), "dist/driver/over.js", just_over.into_bytes());
        assert_eq!(
            refused(&m, &got),
            ["dist/driver/over.js: line 1 is 1001 characters, over 1000"]
        );
        let got = with(base.clone(), "dist/view/a.js", b"eval(\"1\");\n".to_vec());
        assert_eq!(refused(&m, &got), ["dist/view/a.js: line 1: eval"]);
        let got = with(base.clone(), "dist/driver/bad.js", vec![0xff, 0xfe]);
        assert_eq!(refused(&m, &got), ["dist/driver/bad.js: not UTF-8 text"]);
        let got = with(base, "dist/driver/open.js", b"const s = \"open;\n".to_vec());
        assert_eq!(
            refused(&m, &got),
            [
                r#"dist/driver/open.js: could not be read as JavaScript: line 1: "Unterminated string""#
            ]
        );
    }

    /// A listed library the plugin imports keeps its exemption from the
    /// readable-code rules but `eval`, `Function` and `constructor` (a
    /// `with` here), is read as a classic script where it is no module, and
    /// keeps the rules of imports: its own listed files, Solid, nothing
    /// else.
    #[test]
    fn a_listed_library_is_read_for_its_imports() {
        let script = "var self = this; with (self) { eval(\"1\"); }\nimport(\"./b.js\");\n";
        let module = "import \"./a.js\";\nimport \"solid-js\";\nimport \"../../view/v.js\";\nnew Function(\"x\");\n";
        let m = manifest(json!({"vendor": {"lib": {
            "version": "1.0.0", "upstream": "npm:lib@1.0.0",
            "files": {
                "a.js": crate::sum::sha256_hex(script.as_bytes()),
                "m.js": crate::sum::sha256_hex(module.as_bytes())
            }
        }}}));
        let main = "import \"../vendor/lib/m.js\";\nexport function run(ctx) { return ctx; }\n";
        let got = files(&[
            ("dist/driver/main.js", main),
            ("dist/vendor/lib/a.js", script),
            ("dist/vendor/lib/m.js", module),
            ("dist/view/v.js", "export {};\n"),
        ]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/vendor/lib/a.js: line 1: eval",
                "dist/vendor/lib/a.js: line 2: imports \"./b.js\", not a file the manifest's vendor lists",
                "dist/vendor/lib/m.js: line 4: the Function constructor",
                "dist/vendor/lib/m.js: line 3: imports \"../../view/v.js\", not a file the manifest's vendor lists",
            ]
        );
    }

    /// A reviewed library, by the sha256 of its file, is let through with
    /// `Function` and `constructor`, and held to `eval` and its imports as
    /// any library; a file of another sha256 is not. elkjs 0.11.0's and
    /// 0.9.3's `lib/elk.bundled.js` are the ones reviewed.
    #[test]
    fn a_reviewed_library_is_let_through_with_function_and_constructor() {
        let lib = "var F = $wnd.Function;\nvar c = a.constructor;\nnew F(\"x\");\nimport(\"./b.js\");\neval(\"1\");\n";
        let other = format!("{lib}// another build\n");
        let m = manifest(json!({"vendor": {"lib": {
            "version": "1.0.0", "upstream": "npm:lib@1.0.0",
            "files": {
                "a.js": crate::sum::sha256_hex(lib.as_bytes()),
                "o.js": crate::sum::sha256_hex(other.as_bytes())
            }
        }}}));
        let main = "import \"../vendor/lib/a.js\";\nimport \"../vendor/lib/o.js\";\nexport function run(ctx) { return ctx; }\n";
        let got = files(&[
            ("dist/driver/main.js", main),
            ("dist/vendor/lib/a.js", lib),
            ("dist/vendor/lib/o.js", &other),
        ]);
        let reviewed = crate::sum::sha256_hex(lib.as_bytes());
        let v = vet_with(
            &m,
            &got,
            &[reviewed.as_str()],
            crate::plugin::hosts::shipped(),
            &mut |_| {},
        );
        let of = |file: &str| -> Vec<&String> {
            v.refusals
                .iter()
                .filter(|r| r.starts_with(&format!("dist/vendor/lib/{file}: ")))
                .collect()
        };
        assert_eq!(
            of("a.js"),
            [
                "dist/vendor/lib/a.js: line 5: eval",
                "dist/vendor/lib/a.js: line 4: imports \"./b.js\", not a file the manifest's vendor lists",
            ]
        );
        let o = of("o.js");
        assert!(
            o.iter().any(|r| r.ends_with("the Function constructor"))
                && o.iter().any(|r| r.contains("constructor, which can reach")),
            "{o:?}"
        );
        // The list holds elkjs 0.11.0's and 0.9.3's bundles, as npm
        // publishes them.
        assert_eq!(
            REVIEWED.map(|(sha, _)| sha),
            [
                "cbf61b0182e9085d36dcd5b392f57cc816273169ac40bde80b52b808444c5cf8",
                "b0745abd7f23cd91690a1587e377edbe19fd7233c783300290936720546216d4"
            ]
        );
    }

    /// A page of an error of the tokenizer on each byte is refused with
    /// the first 16 errors and one line for the rest.
    #[test]
    fn a_page_of_many_tokenizer_errors_is_refused_in_17_lines() {
        let m = manifest(json!({
            "asks": ["view:host"],
            "views": [{"id": "host", "entry": "dist/view/index.html", "open": "dock"}]
        }));
        let page = format!("<!doctype html><title>x</title><p>{}", "\0".repeat(5000));
        let got = files(&[("dist/view/index.html", &page)]);
        let refused: Vec<String> = refused(&m, &got)
            .into_iter()
            .filter(|r| r.starts_with("dist/view/"))
            .collect();
        assert_eq!(refused.len(), 17, "{refused:?}");
        assert_eq!(
            refused[16],
            "dist/view/index.html: and 4984 more errors of the tokenizer, counted and not listed"
        );
    }

    /// The tokenizer's message names the page's own character: a refusal
    /// shows it quoted and escaped, in a page and in a page of its
    /// `srcdoc`.
    #[test]
    fn a_tokenizer_message_shows_the_page_character_escaped() {
        let m = manifest(json!({
            "asks": ["view:host"],
            "views": [{"id": "host", "entry": "dist/view/index.html", "open": "dock"}]
        }));
        let mut got = Vec::new();
        for c in ["\u{202e}", "\u{1b}[2J", "\0", "\u{200b}"] {
            for page in [
                format!("<p>a</p><{c}"),
                format!("<iframe srcdoc=\"<p>a</p><{c}\"></iframe>"),
            ] {
                let why = refused(&m, &files(&[("dist/view/index.html", &page)]));
                let errors: Vec<&String> = why
                    .iter()
                    .filter(|w| w.contains("recovering from an error"))
                    .collect();
                if errors.is_empty() {
                    got.push(format!("{page:?}: no error of the tokenizer, of {why:?}"));
                }
                for w in errors {
                    let raw = w.chars().any(|c| {
                        c != ' '
                            && !c.is_ascii_graphic()
                            && super::super::printed(c) != c.to_string()
                    });
                    let shown = w
                        .split_once("an error (")
                        .and_then(|(_, t)| t.strip_suffix(')'))
                        .unwrap_or_default();
                    let quoted = shown.len() > 1 && shown.starts_with('"') && shown.ends_with('"');
                    if raw
                        || !quoted
                        || shown.chars().count() > tehas_plugin_manifest::shown::SHOWN_MAX + 2
                    {
                        got.push(format!("{page:?}: {w:?}"));
                    }
                }
            }
        }
        assert!(got.is_empty(), "{got:#?}");
    }

    /// An address is resolved by the URL parser a browser uses, and one a
    /// browser would read another way (a backslash, a control character
    /// anywhere) is refused outright.
    #[test]
    fn an_address_is_resolved_as_a_browser_resolves_it() {
        assert_eq!(
            resolve("dist/view/a.html", "b/../c.js?x#y"),
            Ok("dist/view/c.js".to_string())
        );
        assert_eq!(
            resolve("dist/view/a.html", "./%2E%2e/x.js"),
            Ok("dist/x.js".to_string())
        );
        assert_eq!(
            resolve("dist/view/a.html", " ./c.js "),
            Ok("dist/view/c.js".to_string())
        );
        // A browser reads the page's own scheme with no slashes as a path,
        // and another's as a host: any scheme is refused.
        for spec in [
            "https:b.js",
            "https://plugin.invalid/dist/view/b.js",
            "https:/dist/view/b.js",
        ] {
            assert_eq!(
                resolve("dist/view/a.html", spec),
                Err("an outside URL".to_string()),
                "{spec}"
            );
        }
        assert_eq!(
            resolve("dist/view/a.html", "../../../x.js"),
            Err("outside dist/".to_string())
        );
        for spec in [
            "//evil.example/a.js",
            "http:evil.example",
            "javascript:go()",
            "HTTP://x/",
        ] {
            assert_eq!(
                resolve("dist/view/a.html", spec),
                Err("an outside URL".to_string()),
                "{spec}"
            );
        }
        for spec in [
            "\\/evil.example/../../a.js",
            "a\\b.js",
            "\u{1f}//evil.example/",
            "a\tb.js",
            "a\nb.js",
            "\u{7f}a.js",
        ] {
            assert!(
                resolve("dist/view/a.html", spec)
                    .is_err_and(|w| w.starts_with("a backslash or a control character")),
                "{spec:?}"
            );
        }
    }

    #[test]
    fn a_driver_imports_only_its_own_files_and_tehas() {
        let m = manifest(json!({}));
        let main = "import { fs } from \"tehas\";\n\
                    import \"./ok.js\";\n\
                    import \"./missing.js\";\n\
                    import \"node:fs\";\n\
                    import \"lodash\";\n\
                    import \"https://x.example/a.js\";\n\
                    import \"//x.example/a.js\";\n\
                    import \"/etc/a.js\";\n\
                    import \"../../../a.js\";\n\
                    import \"data:text/javascript,1\";\n\
                    import \"solid-js\";\n\
                    export function run(c) { fs.write(\"/out/a\", c); }\n";
        let got = files(&[("dist/driver/main.js", main), ("dist/driver/ok.js", "1;\n")]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/driver/main.js: line 3: imports \"./missing.js\", which is not in dist/",
                "dist/driver/main.js: line 4: imports \"node:fs\", a node: module",
                "dist/driver/main.js: line 5: imports \"lodash\", a package",
                "dist/driver/main.js: line 6: imports \"https://x.example/a.js\", an outside URL",
                "dist/driver/main.js: line 7: imports \"//x.example/a.js\", an outside URL",
                "dist/driver/main.js: line 8: imports \"/etc/a.js\", an absolute path",
                "dist/driver/main.js: line 9: imports \"../../../a.js\", outside dist/",
                "dist/driver/main.js: line 10: imports \"data:text/javascript,1\", an outside URL",
                "dist/driver/main.js: line 11: imports \"solid-js\", a package",
            ]
        );
    }

    #[test]
    fn a_view_imports_its_own_files_the_kit_and_listed_libraries() {
        let lib = "export const x = 1;\n";
        let m = manifest(json!({"vendor": {"lib": {
            "version": "1.0.0", "upstream": "npm:lib@1.0.0",
            "files": {"x.js": crate::sum::sha256_hex(lib.as_bytes())}
        }}}));
        let view = "import \"solid-js\";\n\
                    import \"@solidjs/web\";\n\
                    import \"./_kit/island.js\";\n\
                    import \"../vendor/lib/x.js\";\n\
                    import \"./own.js\";\n\
                    import \"tehas\";\n\
                    import \"../driver/main.js\";\n\
                    import \"@solidjs/other\";\n";
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/view/a.js", view),
            ("dist/view/own.js", "1;\n"),
            ("dist/vendor/lib/x.js", lib),
        ]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/view/a.js: line 6: imports \"tehas\", which only a driver may",
                "dist/view/a.js: line 7: imports \"../driver/main.js\", outside dist/view/ and dist/vendor/",
                "dist/view/a.js: line 8: imports \"@solidjs/other\", a package",
            ]
        );
    }

    /// The gate maps `solid-js` and `@solidjs/web` to one module of the
    /// kit, so every name a view or a listed library takes from them must
    /// be one the kit exports: a name it lacks would fail only when the
    /// view loads. A namespace binds the whole module and holds no name
    /// to check; the default of the kit's Solid, which it has none of, is
    /// refused as any name it lacks.
    /// The names the kit's Solid exports: what the views of the plugins
    /// take, and a few more, with no name a file could not have written.
    #[test]
    fn the_kit_s_solid_names_its_exports() {
        let got = kit_names();
        for name in [
            "createSignal",
            "createMemo",
            "createEffect",
            "template",
            "html",
            "render",
            "mergeProps",
        ] {
            assert!(got.iter().any(|n| n == name), "{name} is not exported");
        }
        assert!(got.len() > 30, "the list read is too short: {}", got.len());
        assert!(
            got.iter().all(|n| !n.contains(char::is_whitespace)),
            "{got:?}"
        );
        // No default export: a view that binds one takes a name the
        // library does not hold.
        assert!(!got.iter().any(|n| n == "default"));
    }

    /// Part 3 verifies each vendor library against its upstream: bytes
    /// that match the manifest's sha256 make it a known public release,
    /// bytes that do not are refused by name, and a fetch that did not run
    /// is refused with the why the fetch gave, never passed on silently.
    /// The fetch is a person's act in `tehas plugin review`; its port is
    /// this function's one argument, so the laws hold it to the answer a
    /// fake gives.
    #[test]
    fn a_vendor_library_is_held_to_the_bytes_its_upstream_holds() {
        let small = "export const pad = 1;\n";
        let sha = crate::sum::sha256_hex(small.as_bytes());
        let m = manifest(json!({"vendor": {"pad": {
            "version": "1.0.0", "upstream": "npm:pad@1.0.0",
            "files": {"pad.js": sha}
        }}}));
        // The bytes upstream holds: verified, with nothing refused.
        let holds = |want: &'static str| {
            move |_: &str, _: &str| {
                if want == "gone" {
                    Err("the egress process is not built".to_string())
                } else if want == "other" {
                    Ok(b"export const pad = 2;\n".to_vec())
                } else {
                    Ok(small.as_bytes().to_vec())
                }
            }
        };
        let v = upstream(&m, holds("same"));
        assert_eq!(v.refusals, Vec::<String>::new());
        assert_eq!(v.verified, ["pad"]);
        assert_eq!(v.unverified, Vec::<String>::new());
        // Bytes that are not the ones the manifest lists: refused.
        let v = upstream(&m, holds("other"));
        assert_eq!(
            v.refusals,
            [
                "dist/vendor/pad/pad.js: upstream npm:pad@1.0.0: its bytes are not the ones the manifest's vendor lists"
            ]
        );
        assert_eq!(v.verified, Vec::<String>::new());
        assert_eq!(v.unverified, ["pad"]);
        // A fetch that did not run: refused with its why, so a review that
        // cannot fetch says so instead of letting the library through.
        let v = upstream(&m, holds("gone"));
        assert_eq!(
            v.refusals,
            [
                "dist/vendor/pad/pad.js: upstream npm:pad@1.0.0: the fetch did not run: \"the egress process is not built\""
            ]
        );
        assert_eq!(v.verified, Vec::<String>::new());
        assert_eq!(v.unverified, ["pad"]);
        // A plugin with no vendor list asks nothing of the fetch.
        let v = upstream(&manifest(json!({})), |_, _| Err("never".to_string()));
        assert_eq!(v, UpstreamFacts::default());
    }

    #[test]
    fn a_view_takes_only_names_the_kit_exports() {
        let m = manifest(json!({}));
        let kept = files(&[
            ("dist/driver/main.js", MAIN),
            (
                "dist/view/a.js",
                "import { createSignal, createEffect as ce } from \"solid-js\";\n\
                 import { template } from \"@solidjs/web\";\n\
                 import * as all from \"solid-js\";\n\
                 import \"solid-js\";\n\
                 export { render } from \"@solidjs/web\";\n\
                 export const view = all;\n",
            ),
        ]);
        assert!(refused(&m, &kept).is_empty(), "{:?}", refused(&m, &kept));
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            (
                "dist/view/a.js",
                "import { createSignal, notAName } from \"solid-js\";\n\
                 import solid from \"solid-js\";\n\
                 import { bogus } from \"@solidjs/web\";\n\
                 export { alsoBogus } from \"@solidjs/web\";\n\
                 export const view = [solid, notAName];\n",
            ),
        ]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/view/a.js: line 1: imports notAName from \"solid-js\", which the kit's Solid does not export",
                "dist/view/a.js: line 2: imports the default of \"solid-js\", which the kit's Solid does not export",
                "dist/view/a.js: line 3: imports bogus from \"@solidjs/web\", which the kit's Solid does not export",
                "dist/view/a.js: line 4: imports alsoBogus from \"@solidjs/web\", which the kit's Solid does not export",
            ]
        );
        // A listed library the plugin reaches keeps the rule as a view does.
        let lib = "import { nope } from \"solid-js\";\nexport const x = 1;\n";
        let m = manifest(json!({"vendor": {"lib": {
            "version": "1.0.0", "upstream": "npm:lib@1.0.0",
            "files": {"x.js": crate::sum::sha256_hex(lib.as_bytes())}
        }}}));
        let got = files(&[
            (
                "dist/driver/main.js",
                "import \"../vendor/lib/x.js\";\nexport function run(c) { return c; }\n",
            ),
            ("dist/vendor/lib/x.js", lib),
        ]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/vendor/lib/x.js: line 1: imports nope from \"solid-js\", which the kit's Solid does not export",
            ]
        );
    }

    /// What Solid 2's JSX compiler writes for a handler given as a value and
    /// for a link or a form: `addEvent` for `onClick={props.press}` and
    /// `claimElement` for every `<a href>` and `<form action>`. A view that
    /// imports both in the shape the compiler writes takes them, as it does
    /// every other name the kit's Solid exports.
    #[test]
    fn a_view_takes_the_helpers_the_compiler_writes_for_handlers_and_links() {
        let m = manifest(json!({}));
        let kept = files(&[
            ("dist/driver/main.js", MAIN),
            (
                "dist/view/a.js",
                "import { addEvent as _$addEvent, claimElement as _$claimElement, template as _$template } from \"@solidjs/web\";\n\
                 export const view = _$template(\"<a href=\\\"#top\\\">top</a>\");\n",
            ),
        ]);
        assert!(refused(&m, &kept).is_empty(), "{:?}", refused(&m, &kept));
    }

    /// A git upstream stands on a host the release names, github.com
    /// today: the fetch of part 3 would go there with no credential, and
    /// another host would take it where no rule of the request gate
    /// reaches.
    #[test]
    fn a_git_upstream_stands_on_a_host_the_release_names() {
        let small = "export const x = 1;\n";
        let commit = "a".repeat(40);
        let at = |host: &str| {
            manifest(json!({"vendor": {"lib": {
                "version": "1.0.0",
                "upstream": format!("git:{host}/o/r@{commit}"),
                "files": {"x.js": crate::sum::sha256_hex(small.as_bytes())}
            }}}))
        };
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/vendor/lib/x.js", small),
        ]);
        assert!(
            refused(&at("github.com"), &got).is_empty(),
            "{:?}",
            refused(&at("github.com"), &got)
        );
        assert_eq!(
            refused(&at("git.example"), &got),
            [format!(
                "dist/vendor/lib: upstream \"git:git.example/o/r@{}…\" names the host git.example, and the release names none but github.com",
                &commit[..27]
            )]
        );
    }

    /// The vetting asks the list it is given, never one it keeps. The
    /// other laws hand in the shipped list, so a host written back into
    /// the code would stay unseen there. Here the list is made up: its
    /// second host stands, and github.com is refused while the list does
    /// not name it (tehas-app/tehas-factory#5087).
    #[test]
    fn the_vetting_asks_the_list_it_is_given_and_not_one_it_keeps() {
        let small = "export const x = 1;\n";
        let commit = "a".repeat(40);
        let at = |host: &str| {
            manifest(json!({"vendor": {"lib": {
                "version": "1.0.0",
                "upstream": format!("git:{host}/o/r@{commit}"),
                "files": {"x.js": crate::sum::sha256_hex(small.as_bytes())}
            }}}))
        };
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/vendor/lib/x.js", small),
        ]);
        let two = crate::plugin::hosts::parse(
            br#"{"api":1,"git":[
                {"host":"example.org","file":"https://raw.example.org/{owner}/{repo}/{commit}/{file}"},
                {"host":"example.net","file":"https://raw.example.net/{owner}/{repo}/{commit}/{file}"}
            ]}"#,
        )
        .expect("the made up list of two hosts parses");
        assert!(
            vet(&at("example.net"), &got, &two).refusals.is_empty(),
            "{:?}",
            vet(&at("example.net"), &got, &two).refusals
        );
        assert_eq!(
            vet(&at("github.com"), &got, &two).refusals,
            [format!(
                "dist/vendor/lib: upstream \"git:github.com/o/r@{}…\" names the host github.com, and the release names none but example.org example.net",
                &commit[..28]
            )]
        );
    }

    #[test]
    fn a_page_and_a_sheet_load_nothing_from_outside() {
        let m = manifest(json!({}));
        let page = "<link rel=\"stylesheet\" href=\"https://cdn.example/a.css\">\n\
                    <script type=module src=\"data:text/javascript,1\"></script>\n\
                    <img src=\"data:image/png;base64,AAAA\">\n\
                    <a href=\"#top\">top</a>\n\
                    <script type=\"module\" src=\"gone.js?v=1\"></script>\n\
                    <script type=module>alert(1)</script>\n\
                    <img src=\"/etc/a.png\">\n\
                    <img src=\"img/a:b.png\">\n";
        let sheet = "@import url(//cdn.example/b.css);\n.a { background: url(\"a.css\") }\n";
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/view/index.html", page),
            ("dist/view/a.css", sheet),
        ]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/view/a.css: line 1: loads \"//cdn.example/b.css\", an outside URL",
                "dist/view/index.html: line 6: a script written into the page",
                "dist/view/index.html: line 1: loads \"https://cdn.example/a.css\", an outside URL",
                "dist/view/index.html: line 2: loads \"data:text/javascript,1\", an outside URL",
                "dist/view/index.html: line 5: loads \"gone.js?v=1\", which is not in dist/",
                "dist/view/index.html: line 7: loads \"/etc/a.png\", an absolute path",
                "dist/view/index.html: line 8: loads \"img/a:b.png\", which is not in dist/",
            ]
        );
    }

    /// A `data:` address names no file of `dist/`: kept for an image, and
    /// refused where it is a document, a sheet or code.
    #[test]
    fn a_data_address_is_kept_only_for_an_image() {
        let m = manifest(json!({}));
        let page = "<iframe src=\"data:text/html,x\"></iframe>\n\
                    <link rel=\"stylesheet\" href=\"data:text/css,x\">\n\
                    <img src=\"data:image/png;base64,AAAA\">\n";
        let sheet =
            "@import url(data:text/css,x);\n.a { background: url(data:image/png;base64,AAAA) }\n";
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            ("dist/view/index.html", page),
            ("dist/view/a.css", sheet),
        ]);
        assert_eq!(
            refused(&m, &got),
            [
                "dist/view/a.css: line 1: loads \"data:text/css,x\", an outside URL",
                "dist/view/index.html: line 1: loads \"data:text/html,x\", an outside URL",
                "dist/view/index.html: line 2: loads \"data:text/css,x\", an outside URL",
            ]
        );
    }

    /// A browser reads `%2e%2e` as `..`: a file named so is refused, and
    /// an address through it is resolved as a browser resolves it.
    #[test]
    fn a_percent_escape_cannot_name_a_file_past_its_folder() {
        let m = manifest(json!({}));
        let got = files(&[
            ("dist/driver/main.js", MAIN),
            (
                "dist/view/index.html",
                "<script type=module src=\"./%2e%2e/%2e%2e/y.js\"></script>\n",
            ),
            ("dist/view/%2e%2e/%2e%2e/y.js", "1;\n"),
        ]);
        let name = "a name vetting cannot list: only ASCII letters, digits and . _ - / name a file of dist/, with no empty, . or .. part";
        assert_eq!(
            refused(&m, &got),
            [
                format!("\"dist/view/%2e%2e/%2e%2e/y.js\": {name}"),
                "dist/view/index.html: line 1: loads \"./%2e%2e/%2e%2e/y.js\", outside dist/"
                    .to_string(),
            ]
        );
    }

    /// A long dist path and the parser's words on a long name are copied
    /// into the reason quoted, every character that does not print
    /// escaped, and cut.
    #[test]
    fn a_long_path_and_a_parser_s_words_are_quoted_and_cut() {
        let long = "a".repeat(4000);
        // Under the cap of a line, which vetting holds before it parses.
        let name = format!("a\u{200d}\u{200c}{}", "b".repeat(900));
        let twice = format!("let {name} = 1;\nlet {name} = 2;\n");
        let paths = [
            format!("{DIST}{long}.txt"),
            format!("{KIT}{long}.js"),
            format!("{VENDOR}x/{long}.js"),
            format!("{WASM}{long}.wasm"),
        ];
        let mut list: Vec<(&str, &str)> = vec![("dist/driver/main.js", MAIN)];
        list.extend(paths.iter().map(|p| (p.as_str(), "1;\n")));
        list.push(("dist/driver/twice.js", &twice));
        let why = refused(&manifest(json!({})), &files(&list));
        let mut got = Vec::new();
        for needle in [
            "not a file dist/ may hold",
            "the kit's place",
            "not a file the manifest's vendor lists",
            "a .wasm the manifest's wasm and view_wasm do not list",
            "dist/driver/twice.js",
        ] {
            match why.iter().find(|w| w.contains(needle)) {
                None => got.push(format!("{needle}: no reason, of {}", why.len())),
                Some(w) => got.extend(super::super::unruly(w).map(|e| format!("{needle}: {e}"))),
            }
        }
        assert!(got.is_empty(), "{got:#?}");
    }

    /// What a refusal copies from a plugin's code, pages and vendor list,
    /// an address, an imported name, a library's name, shows quoted,
    /// every character that does not print escaped, and cut.
    #[test]
    fn what_a_file_names_is_quoted_and_cut() {
        let text = format!("\u{202e}{}\u{200b}", "x".repeat(200));
        let name = format!("a\u{200d}{}", "b".repeat(200));
        let lib = "l".repeat(60);
        let sha = "0".repeat(64);
        let m = manifest(json!({"vendor": {lib.as_str(): {
            "version": "1.0.0", "upstream": "npm:lib@1.0.0", "files": {"x.js": sha}}}}));
        let list = [
            ("dist/driver/main.js", MAIN.to_string()),
            (
                "dist/driver/b.js",
                "import x from \"\\u001b[2J\\u202exxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.js\";\nx();\n".to_string(),
            ),
            (
                "dist/driver/c.js",
                format!("import {{ {name} }} from \"tehas\";\n{name}.go();\n"),
            ),
            (
                "dist/driver/d.js",
                format!("import {{ fs }} from \"tehas\";\nfs.{name}();\n"),
            ),
            (
                "dist/view/a.js",
                format!("import {{ {name} }} from \"solid-js\";\n"),
            ),
            ("dist/view/index.html", format!("<img src=\"{text}\">\n")),
        ];
        let list: Vec<(&str, &str)> = list.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let why = refused(&m, &files(&list));
        let mut got = Vec::new();
        for needle in [
            "dist/driver/b.js: line 1: imports",
            "dist/driver/c.js: uses",
            "dist/driver/d.js: uses",
            "the kit's Solid does not export",
            "loads",
            "lists it, not in dist/",
        ] {
            match why.iter().find(|w| w.contains(needle)) {
                None => got.push(format!("{needle}: no reason, of {why:#?}")),
                Some(w) => got.extend(super::super::unruly(w).map(|e| format!("{needle}: {e}"))),
            }
        }
        assert!(got.is_empty(), "{got:#?}");
    }

    /// Each use of an interface the world lacks is said once, however its
    /// uses are ordered.
    #[test]
    fn an_unknown_interface_is_said_once() {
        let m = manifest(json!({}));
        let code = "import { http, fs } from \"tehas\";\nhttp.a();\nfs.write(\"/out/a\", 1);\nhttp.b();\nkeep(http);\n";
        let got = files(&[("dist/driver/main.js", code)]);
        assert_eq!(
            refused(&m, &got),
            [format!(
                "dist/driver/main.js: uses http, which {} does not have",
                world()
            )]
        );
    }

    #[test]
    fn the_calls_fit_the_asks() {
        let main = |code: &str| files(&[("dist/driver/main.js", code)]);
        let cases: [(&str, Value, Vec<&str>); 11] = [
            ("import { fs } from \"tehas\";\nfs.stat(\"/out/a\");\n", json!([]), vec![]),
            ("import { git } from \"tehas\";\ngit.diff(\"a\", \"b\");\n", json!([]),
             vec!["dist/driver/main.js: uses git.diff, which needs product or history"]),
            ("import { git } from \"tehas\";\ngit.diff(\"a\", \"b\");\n", json!(["history"]), vec![]),
            ("import { fs } from \"tehas\";\nfs.read(\"/out/a\");\nfs.list(\"/out\");\n", json!(["cycles"]), vec![]),
            ("import { fs } from \"tehas\";\nfs.read(\"/feed/host.json\");\n", json!(["feed:host"]), vec![]),
            ("import { fs } from \"tehas\";\nfs.write(\"/out/a\", b);\nfs.remove(\"/out/a\");\n", json!([]), vec![]),
            ("import { model } from \"tehas\";\nmodel.chat({});\n", json!(["model:images"]),
             vec!["dist/driver/main.js: uses model.chat, which needs model:<tokens>"]),
            ("import { wasm } from \"tehas\";\nwasm.load(\"score\");\n", json!([]),
             vec!["dist/driver/main.js: uses wasm.load, which needs a module the manifest's wasm lists"]),
            ("import { fs, http } from \"tehas\";\nfs.readAll(\"/out\");\nhttp.request({});\nhttp.fetch(1);\nkeep(http);\n", json!([]),
             vec![
                 "dist/driver/main.js: uses fs.readAll, which WORLD does not have",
                 "dist/driver/main.js: uses http, which WORLD does not have",
             ]),
            ("import * as t from \"tehas\";\nhelp(t);\n", json!(["product", "model:100"]),
             vec!["dist/driver/main.js: uses the whole tehas API, which needs a module the manifest's wasm lists"]),
            ("import { run, log, git } from \"tehas\";\nrun.module(\"dist/a.js\", [], []);\nlog.log(\"x\");\ngit.isAncestor(\"a\", \"b\");\n", json!(["product"]), vec![]),
        ];
        for (code, asks, want) in cases {
            let m = manifest(json!({"asks": asks}));
            let want: Vec<String> = want.iter().map(|w| w.replace("WORLD", world())).collect();
            assert_eq!(refused(&m, &main(code)), want, "{code} with {asks}");
        }
    }

    /// The world is the WIT's package, the one the functions are of.
    #[test]
    fn the_world_is_the_wit_s_package() {
        assert!(world().ends_with("plugin@2.0.0"), "{}", world());
        assert!(functions().contains_key("fs"));
    }

    #[test]
    fn each_file_is_read_up_to_its_area_s_cap() {
        assert_eq!(read_max("dist/view/index.html"), VIEW_MAX);
        assert_eq!(read_max("dist/view/wasm/a.wasm"), MODULE_MAX);
        assert_eq!(read_max("dist/wasm/a.wasm"), MODULE_MAX);
        assert_eq!(read_max("dist/vendor/x/a.js"), 8 << 20);
        assert_eq!(read_max("dist/driver/main.js"), 8 << 20);
    }
}
