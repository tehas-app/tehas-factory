// The route table of the installed adapter
// (tehas-app/tehas-factory#4569), read into what the gate begins each port
// call with. Included by host.rs, so every item here stays private to the
// host.
//
// The host parses neither file itself: core's `read_adapter` runs
// vetting's checks on `dist/routes.json` and `dist/operations.json` and
// gives them back as data. Each persisted operation is made with the
// sha256 the factory's own corpus gives its name, never the plugin's: an
// operation the corpus does not name, or a text that is not of the
// corpus's sha256, refuses the table. So does a route of any kind that
// names a repository other than the instance's, and every route the
// gate's rules refuse, checked here as each port method's call and each
// route a method names none of, so a table is refused at load and never
// at a call. A sink is no request the gate begins, so it is no route of
// the plan: the blobs serve it.

use std::collections::BTreeMap;

use tehas_adapter_api::http::grant::{Kind, Operation, Route, Type, Var};
use tehas_core::plugin::dist::{self, operations, routes};

/// The factory's corpus of the GitHub adapter's documents, compiled in:
/// the sha256 of each persisted operation, by its name.
const CORPUS: &[u8] = include_bytes!("../../../github/query-corpus.json");

/// The plugin the adapter's component is released by: the github plugin,
/// whose routes the host loads and whose entry holds the hash.
const ADAPTER_PLUGIN: &str = "github";

/// The release's default entries, compiled in as the corpus is: the
/// vetted entry the release ships for the adapter's plugin.
const DEFAULT_ENTRIES: &[u8] = include_bytes!("../../../../api/plugins-default");

/// The release's pin of the adapter's plugin release, compiled in: the
/// tag and the commit of the component the release installs beside the
/// host's program.
const COMPONENT_PIN: &str = include_str!("../../../../api/adapter/component.pin");

/// How the host holds the installed plugin's routes file.
enum Held {
    /// The release's own: the routes hash of the default entry it ships
    /// for the adapter's plugin holds the file, and the component beside
    /// it is held to the sha256 the release's pin names. The entry is
    /// taken through the vetted list's acceptance path, the verifier
    /// port answering for the list it rides
    /// (tehas-app/tehas-factory#4792). The instance's own vetted entry
    /// sits in the state store the host's unit hides from it (10.5), so
    /// the release's entry is the host's source.
    Release,
    /// A hash a law gives of its own, beside a table of its own and the
    /// reach that table's corpus is loaded under.
    #[cfg(test)]
    Hash {
        sha: String,
        reach: Option<tehas_ports::Reach>,
    },
    /// A pin and default entries a law gives of its own, as the release
    /// ships them: the component holds and the routes hold run on these
    /// words, beside a component and a table of the law's. The entry
    /// gives the reach, as the release's own does. Reachable from a law
    /// alone.
    #[cfg(test)]
    Pinned { pin: String, defaults: Vec<u8> },
    /// No hash, and the reach the law's table loads its operations
    /// under: a law's table standing for a file of another release,
    /// where the hold is not the subject. Reachable from a law alone.
    #[cfg(test)]
    None(Option<tehas_ports::Reach>),
}

/// The name the vetted entry gives the adapter's WebAssembly module.
const ADAPTER_WASM: &str = "dist/wasm/adapter.wasm";

/// The routes hash the host holds the installed routes file to, from the
/// release's own entry: why the adapter is held when the release itself
/// gives the host nothing to hold. `pin` is the release's
/// `api/adapter/component.pin` and `defaults` its `api/plugins-default`:
/// the host passes its own compiled-in copies, and a law its own.
/// `component_sha` is the sha256 of the installed component's own
/// bytes. The entry is not used straight from the file: the host takes
/// it through the vetted list's own acceptance path
/// (`tehas_core::plugin::vetted::take_release_default`,
/// tehas-app/tehas-factory#4792) — the verifier port (the release's own
/// bytes' verifier, which answers for those bytes and nothing else)
/// must answer for the list the entry rides, and the accept rule's
/// serial floor and equal-serial check and the revocation merge run
/// beside it. The newest entry of the adapter's plugin that is not
/// revoked is the one taken; an unsigned list is refused, and with no
/// entry left the adapter is held with the cause named. The checks run
/// in this order: the release's pin and its default entry are one
/// release (another commit or version, or a component the entry does not
/// name, holds the adapter: a build that ships them apart is refused);
/// the installed component is the release's pinned one (another holds
/// the adapter, whatever bytes it reads as); and the routes file is the
/// entry's (its hash is given back for `Table::load` to hold the file
/// to, and the entry's reach beside it, the reach the gate judges every
/// call of the table against). An entry of no routes hash holds the
/// adapter too, and the table is never loaded. An entry whose reach
/// declares no search rule gives the load no rule to judge a corpus
/// operation's search with: no operation of its table loads.
fn release_routes_sha256(
    pin: &str,
    defaults: &[u8],
    component_sha: &str,
) -> Result<(String, Option<tehas_ports::Reach>), String> {
    let pinned = tehas_core::features::AdapterPin::parse(pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = tehas_core::plugin::vetted::parse_defaults(defaults)
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    use tehas_core::plugin::vetted::{AcceptedRecord, Now, TakeCase, TakeRefusal};
    let port = tehas_core::plugin::vetted::ReleaseDefaultVerifier::new(&read, ADAPTER_PLUGIN);
    let taken = tehas_core::plugin::vetted::take_release_default(
        &port,
        &TakeCase {
            defaults: &read,
            plugin: ADAPTER_PLUGIN,
            bundle: &[],
            allowed: &[],
            accepted: &AcceptedRecord::initial(),
            now: Now(0),
        },
    )
    .map_err(|why| match why {
        TakeRefusal::NoEntry =>
            "the release's default entries name no entry of the adapter's plugin".to_string(),
        TakeRefusal::AllRevoked =>
            "the release's default entry of the adapter's plugin is revoked: no entry is left to run"
                .to_string(),
        TakeRefusal::Discard(d) =>
            format!("the release's default entry is refused from the vetted list: {d}"),
    })?;
    let entry = &taken.entry;
    if entry.commit != pinned.commit {
        return Err(
            "the release's adapter pin and its default entry name another commit".to_string(),
        );
    }
    if pinned.tag.strip_prefix('v') != Some(entry.version.as_str()) {
        return Err(
            "the release's adapter pin and its default entry name another version".to_string(),
        );
    }
    let wasm = entry
        .wasm
        .get(ADAPTER_WASM)
        .ok_or(format!("the release's default entry names no {ADAPTER_WASM}"))?;
    if wasm.sha256 != pinned.component {
        return Err(
            "the release's default entry names another component than its adapter pin".to_string(),
        );
    }
    if component_sha != pinned.component {
        return Err("the component's sha256 is not the one this release pins".to_string());
    }
    let routes_sha256 = entry
        .routes_sha256
        .clone()
        .ok_or_else(|| "the release's vetted entry names no routes hash".to_string())?;
    Ok((routes_sha256, entry.reach.clone()))
}

/// The cap of a persisted operation's body: the schema states none, so
/// the host sets it.
const PERSISTED_BODY: u32 = 20480;

/// The cap of a rest write's body. A GitHub comment of 65536 characters
/// is at most 256 KiB as UTF-8; the JSON around it fits in the rest.
const REST_WRITE_BODY: u32 = 512 << 10;

/// The GraphQL endpoint: a graphql route is a POST to it alone, so the
/// operation and the instance's variables are all a request can carry.
const ENDPOINT: &str = "/graphql";

/// A port call's typed values by name: one value, or none for a null,
/// for an argument or a field of the intent; every value for a list.
type Values<'a> = &'a dyn Fn(&str) -> Option<Vec<String>>;

/// Where a variable of a route takes its value at a port call's entry.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fill {
    /// Fixed when the table was loaded: the instance's, or the adapter's.
    Loaded,
    /// The port call's argument of the variable's name; `null` where the
    /// table's ty takes a null.
    Argument { null: bool },
    /// The port call's list argument of the variable's name; `null` where
    /// the table's ty takes a null and the call gives none.
    Arguments { null: bool },
    /// The port call's typed intent, its field of the variable's name.
    Intent,
}

/// One route of the table as the gate takes it, its variables filled by
/// `fills` at each call.
#[derive(Clone, Debug)]
struct Planned {
    operation: String,
    route: Route,
    fills: Vec<Fill>,
}

/// One port method of the table.
#[derive(Clone, Debug)]
struct Routed {
    credential: Credential,
    writes: u32,
    routes: Vec<Planned>,
}

/// The installed adapter's table, loaded: the origins the gate is granted,
/// the instance's repository, the reach the vetted entry holds (which the
/// gate judges every call of the table against), and each port method's
/// routes.
#[derive(Clone, Debug)]
struct Table {
    origins: Vec<Origin>,
    repository: Option<String>,
    reach: Option<tehas_ports::Reach>,
    methods: BTreeMap<String, Routed>,
}

impl Table {
    /// The table of `routes` and `operations`, the files of the installed
    /// adapter, for the instance whose repository, `owner/name`, is
    /// `repository`, or why it is refused. `routes_sha256` is the routes
    /// hash of the signed vetted entry, and `reach` the reach it holds,
    /// where the host has the entry: every persisted operation's search
    /// is judged against the reach's search rule, and an operation whose
    /// search it cannot judge is refused, as is every operation where the
    /// entry declares no rule; and the reach itself is held to its laws
    /// whole, as the gate holds only a whole reach.
    fn load(
        routes: &[u8],
        operations: Option<&[u8]>,
        routes_sha256: Option<&str>,
        reach: Option<&tehas_ports::Reach>,
        repository: Option<&str>,
    ) -> Result<Table, String> {
        if let Some(vetted) = routes_sha256 {
            if tehas_core::sum::sha256_hex(routes) != vetted {
                return Err(format!(
                    "{}: not the route table of the vetted entry's sha256",
                    routes::ROUTES
                ));
            }
        }
        let read = dist::read_adapter(routes, operations)?;
        let corpus = operations::read(CORPUS)
            .map_err(|why| format!("the host's corpus does not read: {why}"))?;
        let mut made: BTreeMap<String, Operation> = BTreeMap::new();
        for o in read.operations().into_iter().flat_map(|l| &l.operations) {
            let Some(held) = corpus.operations.iter().find(|c| c.name == o.name) else {
                return Err(format!(
                    "{}: {}: an operation the host's corpus does not name",
                    operations::OPERATIONS,
                    o.name
                ));
            };
            let Some(search) = reach.and_then(|r| r.search.as_ref()) else {
                return Err(format!(
                    "{}: {}: the vetted entry declares no search rule to judge its search with",
                    operations::OPERATIONS,
                    o.name
                ));
            };
            let op = Operation::new(&o.name, kind_of(o.op_type), &held.sha256, &o.text, search)
                .map_err(|why| format!("{}: {why}", operations::OPERATIONS))?;
            made.insert(o.name.clone(), op);
        }
        let mut planned = Vec::new();
        for r in &read.routes().routes {
            let p = planned_of(r, &made, repository)
                .map_err(|why| format!("{}: {}: {why}", routes::ROUTES, r.operation))?;
            planned.extend(p);
        }
        let mut origins = Vec::new();
        for o in &read.routes().origins {
            let on: Vec<&Planned> = planned.iter().filter(|p| p.route.origin == o.id).collect();
            let mut methods: Vec<&str> = Vec::new();
            for p in &on {
                if !methods.contains(&p.route.method.as_str()) {
                    methods.push(&p.route.method);
                }
            }
            if methods.is_empty() {
                continue;
            }
            let body = origin_body(on.iter().map(|p| p.route.body));
            let url = format!("https://{}", o.host);
            let credential = o.credential != routes::Credential::None;
            origins.push(
                Origin::new(&o.id, &url, credential, &methods, body)
                    .map_err(|why| format!("{}: {why}", routes::ROUTES))?,
            );
        }
        // The reach is held to its laws whole here, as the grant is made
        // of a whole reach or none.
        let grant = match reach {
            Some(reach) => Grant::with_reach(origins.clone(), &[], &[], reach.clone())?,
            None => Grant::new(origins.clone(), &[], &[])?,
        };
        let mut methods = BTreeMap::new();
        for (name, m) in read.routes().methods.iter().flatten() {
            let routes: Vec<Planned> = planned
                .iter()
                .filter(|p| m.operations.contains(&p.operation))
                .cloned()
                .collect();
            let routed = Routed {
                credential: credential_of(m.credential),
                writes: m.writes,
                routes,
            };
            whole(name, &routed)
                .check(&grant)
                .map_err(|why| format!("{}: {why}", routes::ROUTES))?;
            methods.insert(name.to_string(), routed);
        }
        // A route no method names is held to the same rules, as a call of
        // its own.
        for p in &planned {
            let named = methods
                .values()
                .any(|m| m.routes.iter().any(|q| q.operation == p.operation));
            if named {
                continue;
            }
            let alone = Routed {
                credential: Credential::None,
                writes: u32::from(p.route.write),
                routes: vec![p.clone()],
            };
            whole(&p.operation, &alone)
                .check(&grant)
                .map_err(|why| format!("{}: {why}", routes::ROUTES))?;
        }
        Ok(Table {
            origins,
            repository: repository.map(str::to_string),
            reach: reach.cloned(),
            methods,
        })
    }

    /// The call port method `method` begins the gate with, each variable
    /// filled from `args`, the call's typed values. A route whose value the call does not give is
    /// left out of the call, so its request is refused as one off the
    /// call's routes. None for a method the table routes nothing of.
    fn call(&self, method: &str, args: Values<'_>) -> Option<Call> {
        let m = self.methods.get(method)?;
        let routes = m.routes.iter().filter_map(|p| filled(p, args)).collect();
        Some(Call {
            method: method.to_string(),
            credential: m.credential,
            routes,
            writes: m.writes,
        })
    }
}

/// The body an origin is granted, of the caps of its loaded routes,
/// `caps`: bounded at the largest, which the host's body limit holds
/// under. No body where no route takes one.
fn origin_body(caps: impl IntoIterator<Item = Option<u32>>) -> Body {
    caps.into_iter()
        .flatten()
        .max()
        .map_or(Body::None, Body::Bounded)
}

/// The call of every route of `m`, as loaded, the gate's rules to check.
fn whole(method: &str, m: &Routed) -> Call {
    Call {
        method: method.to_string(),
        credential: m.credential,
        routes: m.routes.iter().map(|p| p.route.clone()).collect(),
        writes: m.writes,
    }
}

/// Route `p` with each variable filled from `args`, or None where the
/// call does not give one of them.
fn filled(p: &Planned, args: Values<'_>) -> Option<Route> {
    let mut route = p.route.clone();
    for ((name, var), fill) in route.vars.iter_mut().zip(&p.fills) {
        *var = match (fill, &*var) {
            (Fill::Loaded, _) => continue,
            (Fill::Argument { null }, Var::Argument(ty, _)) => {
                let mut given = args(name).unwrap_or_default();
                match (given.pop(), given.is_empty(), null) {
                    (Some(v), true, _) => Var::Argument(*ty, Some(v)),
                    (None, _, true) => Var::Argument(*ty, None),
                    _ => return None,
                }
            }
            (Fill::Arguments { null }, Var::Arguments(ty, _)) => match (args(name), null) {
                (Some(given), _) => Var::Arguments(*ty, given),
                (None, true) => Var::Argument(*ty, None),
                (None, false) => return None,
            },
            (Fill::Intent, Var::Intent(_)) => match args(name)?.as_slice() {
                [v] => Var::Intent(v.clone()),
                _ => return None,
            },
            _ => return None,
        };
    }
    Some(route)
}

fn kind_of(t: operations::OperationType) -> Kind {
    match t {
        operations::OperationType::Query => Kind::Query,
        operations::OperationType::Mutation => Kind::Mutation,
    }
}

fn credential_of(c: routes::Credential) -> Credential {
    match c {
        routes::Credential::Factory => Credential::Factory,
        routes::Credential::Person => Credential::Person,
        routes::Credential::None => Credential::None,
    }
}

fn method_of(m: routes::Method) -> &'static str {
    match m {
        routes::Method::Get => "GET",
        routes::Method::Post => "POST",
        routes::Method::Patch => "PATCH",
        routes::Method::Put => "PUT",
        routes::Method::Delete => "DELETE",
    }
}

/// The gate's type of a table's ty word, whether it takes a null, and
/// whether it is a list of values. A word the gate has no type of (`id`)
/// is refused. A list that may be null is sent as null where the call
/// gives no list.
fn typed(word: &str) -> Result<(Type, bool, bool), String> {
    let (bare, null) = match word.strip_suffix('?') {
        Some(b) => (b, true),
        None => (word, false),
    };
    let (item, list) = match bare.strip_prefix("list(").and_then(|r| r.strip_suffix(')')) {
        Some(item) => (item, true),
        None => (bare, false),
    };
    let ty = match item {
        "number" => Type::Number,
        "bigid" => Type::BigId,
        "sha" => Type::Sha,
        "ref" => Type::Ref,
        "tag" => Type::Tag,
        "label" => Type::Label,
        "login" => Type::Login,
        "datetime" => Type::Datetime,
        "bool" => Type::Bool,
        _ => match item
            .strip_prefix("text(")
            .and_then(|r| r.strip_suffix(')'))
            .and_then(|n| n.parse::<u32>().ok())
        {
            Some(n) => Type::Text(n),
            None => return Err(format!("the ty {word} has no type of the gate")),
        },
    };
    Ok((ty, null, list))
}

/// The value of the instance word `name`: the repository's owner for
/// `owner`, its name for `name` or `repo`.
fn instance_word(name: &str, repository: Option<&str>) -> Result<String, String> {
    let Some((owner, repo)) = repository.and_then(|r| r.split_once('/')) else {
        return Err(format!(
            "{name} comes from the instance, and the host knows no repository of it"
        ));
    };
    match name {
        "owner" => Ok(owner.to_string()),
        "name" | "repo" => Ok(repo.to_string()),
        _ => Err(format!("the instance gives no {name}")),
    }
}

/// The gate's route of table route `r`, its operation made from `made`,
/// or why there is none. A route of any kind that names a repository other
/// than the instance's is refused (`located`). A sink makes none: it is
/// no request the gate begins, and the gate refuses a request of it as
/// off the call's routes.
fn planned_of(
    r: &routes::Route,
    made: &BTreeMap<String, Operation>,
    repository: Option<&str>,
) -> Result<Option<Planned>, String> {
    located(r, repository)?;
    if r.kind == routes::RouteKind::Sink {
        return Ok(None);
    }
    let persisted = r.kind == routes::RouteKind::Graphql;
    let (Some(method), Some(path)) = (r.method, r.path.as_ref()) else {
        return Err("a route names its method and its path".to_string());
    };
    let method = method_of(method);
    let mut vars = Vec::new();
    let mut fills = Vec::new();
    for v in &r.variables {
        let (ty, null, list) = typed(&v.ty)?;
        let (var, fill) = match (v.source, persisted, list) {
            (routes::Source::Instance, _, false) => (
                Var::Instance(instance_word(&v.name, repository)?),
                Fill::Loaded,
            ),
            (routes::Source::Argument, true, false) => {
                (Var::Argument(ty, None), Fill::Argument { null })
            }
            (routes::Source::Argument, true, true) => {
                (Var::Arguments(ty, Vec::new()), Fill::Arguments { null })
            }
            // On a route of no persisted operation the adapter gives the
            // value, held to its type: the gate fills no call's argument
            // there.
            (routes::Source::Argument, false, false) => (Var::Adapter(ty), Fill::Loaded),
            (routes::Source::Intent, _, false) => (Var::Intent(String::new()), Fill::Intent),
            (_, _, true) => return Err(format!("{}: a list the gate cannot fill", v.name)),
        };
        vars.push((v.name.clone(), var));
        fills.push(fill);
    }
    let mut query = Vec::new();
    for (k, ty) in &r.keys {
        match typed(ty)? {
            (ty, _, false) => query.push((k.clone(), ty)),
            _ => return Err(format!("{k}: a query key of a list")),
        }
    }
    let op = if persisted {
        let Some(op) = made.get(&r.operation) else {
            return Err("an operation of no persisted text".to_string());
        };
        Some(op.clone())
    } else {
        None
    };
    let body = match (persisted, method) {
        (true, _) => Some(PERSISTED_BODY),
        (false, "GET" | "HEAD") => None,
        (false, _) => Some(REST_WRITE_BODY),
    };
    let write = match &op {
        Some(_) => r.op_type == Some(operations::OperationType::Mutation),
        None => method != "GET",
    };
    Ok(Some(Planned {
        operation: r.operation.clone(),
        route: Route {
            origin: r.origin.clone(),
            method: method.to_string(),
            path: path.clone(),
            vars,
            query,
            body,
            write,
            idempotent: !write || matches!(method, "PUT" | "DELETE"),
            persisted: op,
        },
        fills,
    }))
}

/// `key` with case and `_` aside, as the gate reads a variable's name.
fn bare(key: &str) -> String {
    key.chars()
        .filter(|c| *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether a variable is named like a repository's locator, as the gate's
/// own rule names one: `owner`, `name`, `nameWithOwner`, or a name that
/// starts `repo`.
fn locator(key: &str) -> bool {
    let key = bare(key);
    matches!(key.as_str(), "owner" | "name" | "namewithowner") || key.starts_with("repo")
}

/// Whether a query key is named like a repository's or an account's
/// locator: a `locator`, or a name that starts `owner`, `org`, `user`,
/// `login` or `account`.
fn account_key(key: &str) -> bool {
    let bare = bare(key);
    locator(key)
        || ["owner", "org", "user", "login", "account"]
            .iter()
            .any(|p| bare.starts_with(p))
}

/// Why route `r`, of any kind, can name a repository other than the
/// instance's, `repository` (10.3: the repository is the host's), or Ok.
/// It is an allow list by place. A locator variable whose source is not
/// the instance is refused, `name` where it can name the repository: on a
/// persisted route, or on a path that carries an owner and no repo, where
/// a label's name is not one. A query key named for a repository or an
/// account (`account_key`) is refused: the adapter gives its value. On
/// every kind of route the first segment is a plain literal. A rest route
/// is under `/repos/` of the instance's repository alone (`under_repos`),
/// the changes search page the rule admits (`changes_search_page`), or
/// one of the two account reads (`account_read`), the account of an id
/// and the account of a login, read only and credential gated as the
/// repository reads are; a graphql route is a POST to the endpoint alone,
/// its path compared exactly; a sink's path is held by `sink_path`.
fn located(r: &routes::Route, repository: Option<&str>) -> Result<(), String> {
    let path = r.path.as_deref().unwrap_or_default();
    let segments: Vec<&str> = path.split('/').collect();
    let named: Vec<String> = segments
        .iter()
        .filter_map(|s| s.strip_prefix('{')?.strip_suffix('}'))
        .map(bare)
        .collect();
    let instance = |name: &str| {
        r.variables
            .iter()
            .any(|v| v.name == name && v.source == routes::Source::Instance)
    };
    for v in &r.variables {
        if v.source == routes::Source::Instance || !locator(&v.name) {
            continue;
        }
        let label = bare(&v.name) == "name"
            && r.kind != routes::RouteKind::Graphql
            && !(named.iter().any(|n| n == "owner") && !named.iter().any(|n| n.starts_with("repo")));
        if label {
            continue;
        }
        return Err(format!(
            "{}: a repository's from the instance, and a route names the instance's repository alone",
            v.name
        ));
    }
    if let Some((k, _)) = r.keys.iter().find(|(k, _)| account_key(k)) {
        return Err(format!(
            "{k}: a query key that names a repository or an account, and a route names the instance's repository alone"
        ));
    }
    let refused = |why: &str| Err(format!("{path}: {why}"));
    let first = segments.get(1).copied().unwrap_or_default();
    if !plain(first) {
        return refused("a path's first segment is a plain literal, so the instance's repository is all it can name");
    }
    match r.kind {
        routes::RouteKind::Rest => match under_repos(&segments, repository, &instance)
            || changes_search_page(r)
            || account_read(&segments, r)
        {
            true => Ok(()),
            false => refused("a rest path is under /repos/ of the instance's repository alone, each place its own word"),
        },
        routes::RouteKind::Graphql => match r.method == Some(routes::Method::Post) && path == ENDPOINT {
            true => Ok(()),
            false => refused("a persisted route is a POST to the endpoint alone, so the instance's repository is all it can name"),
        },
        routes::RouteKind::Sink => sink_path(&segments, repository, &instance)
            .map_or(Ok(()), refused),
    }
}

/// Whether path segment `s` is a plain literal: no variable, no percent
/// escape.
fn plain(s: &str) -> bool {
    !s.contains(['{', '}', '%'])
}

/// Whether a rest path's `segments` are under `/repos/` of the instance's
/// repository, `repository`: its owner's place the owner's literal or the
/// variable `owner`, its repo's place the repo's literal or the variable
/// `repo` or `name`, each variable one the instance fills (`instance`)
/// with the place's own word, and no `repos` or `networks` segment past
/// them, which would name another repository, nor a percent escape there,
/// which could spell one.
fn under_repos(
    segments: &[&str],
    repository: Option<&str>,
    instance: &dyn Fn(&str) -> bool,
) -> bool {
    let own: Vec<&str> = repository.map(|r| r.split('/').collect()).unwrap_or_default();
    let words: [&[&str]; 2] = [&["owner"], &["repo", "name"]];
    let [_, first, places @ ..] = segments else {
        return false;
    };
    if !first.eq_ignore_ascii_case("repos") || places.len() < 2 {
        return false;
    }
    let held = |k: usize, segment: &str| {
        if segment.contains('%') || own.get(k).is_none() {
            return false;
        }
        match segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            Some(var) => {
                words[k].contains(&var)
                    && instance(var)
                    && instance_word(var, repository).ok().as_deref() == own.get(k).copied()
            }
            None => own.get(k) == Some(&segment),
        }
    };
    held(0, places[0])
        && held(1, places[1])
        && !places[2..].iter().any(|s| {
            s.contains('%') || s.eq_ignore_ascii_case("repos") || s.eq_ignore_ascii_case("networks")
        })
}

/// Whether the rest route `r` is the search page of the changes delta
/// that the rule admits (tehas-app/tehas-factory#4897): a GET to exactly
/// the search of issues, both words as written, holding no variable, and
/// naming its search words: one `q` key of a text, which the gate holds
/// to the instance's repository alone by the factory's own search rule,
/// so the only repository the read can name is the instance's. The page
/// answers the changes after the point in time a cursor names, oldest
/// first, under the same credential and page rules as the pages by
/// position. Every other path under the search word keeps the
/// `under_repos` refusal.
fn changes_search_page(r: &routes::Route) -> bool {
    if r.method != Some(routes::Method::Get) || !r.variables.is_empty() {
        return false;
    }
    let segments: Vec<&str> = match r.path.as_deref() {
        Some(p) => p.split('/').collect(),
        None => return false,
    };
    let [_, first, item] = segments[..] else {
        return false;
    };
    if first != "search" || item != "issues" {
        return false;
    }
    r.keys.iter().any(|(k, ty)| {
        k == "q" && matches!(typed(ty), Ok((Type::Text(_), false, false)))
    })
}

/// Whether a rest path is one of the two account reads the rule admits
/// (tehas-app/tehas-factory#4889): a GET to exactly `/user/<account id>`,
/// the id a literal of decimal digits or a single variable the table
/// declares `number` or `bigid`, or a GET to exactly `/users/<login>`,
/// the login a plain literal or a single variable: the word `user` or
/// `users` as it is written, no percent escape, no segment deeper, and no
/// method but a read, which every other path and verb keeps the
/// `under_repos` refusal for. A variable of any other declared type, or
/// one the table never declares, could hold a login and reach another
/// account's own endpoint under the call credential, so the rule refuses
/// it. The account is one the call names, never a repository, so the
/// instance holds nothing to hold it to: like a repository read, its
/// request answers the origin's credential, the gate holding it unsent
/// where the call cannot have one.
fn account_read(segments: &[&str], r: &routes::Route) -> bool {
    if r.method != Some(routes::Method::Get) {
        return false;
    }
    let [_, first, account] = segments else {
        return false;
    };
    let variable = |s: &str| {
        s.strip_prefix('{')
            .and_then(|v| v.strip_suffix('}'))
            .is_some_and(|v| !v.is_empty() && plain(v))
    };
    match *first {
        "user" => {
            (variable(account) && declared_id(account, &r.variables))
                || (!account.is_empty() && account.bytes().all(|b| b.is_ascii_digit()))
        }
        "users" => variable(account) || (!account.is_empty() && plain(account)),
        _ => false,
    }
}

/// Whether the account segment `account` is the variable that `variables`
/// declares with the ty word `number` or `bigid`, the two types whose
/// every value is an account id. Any other declared type, a word with a
/// trailing question mark or a list wrapper, and a name `variables` never
/// declares are refused.
fn declared_id(account: &str, variables: &[routes::Variable]) -> bool {
    match account.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
        Some(name) => variables
            .iter()
            .any(|v| v.name == name && matches!(v.ty.as_str(), "number" | "bigid")),
        None => false,
    }
}

/// Why a sink's path `segments` can name a repository other than the
/// instance's, `repository`, or None. Under `/repos/` the owner and the
/// repository segments are each the instance's own literal or a variable
/// the instance fills (`instance`). A path under `/repositories/` finds a
/// repository by an id the host cannot hold to the instance's, so it is
/// refused; under `/users/`, `/orgs/` or `/organizations/` the account is
/// the instance's owner, and under `/user/` no id finds an account.
fn sink_path(
    segments: &[&str],
    repository: Option<&str>,
    instance: &dyn Fn(&str) -> bool,
) -> Option<&'static str> {
    let first = segments.get(1)?;
    let own: Vec<&str> = repository.map(|r| r.split('/').collect()).unwrap_or_default();
    let lower = first.to_ascii_lowercase();
    if lower != "repos" {
        let account = segments
            .get(2)
            .map(|a| (a.strip_prefix('{').and_then(|v| v.strip_suffix('}')), *a));
        let held = match (lower.as_str(), account) {
            ("repositories", _) => false,
            ("users" | "orgs" | "organizations" | "user", None) => true,
            ("users" | "orgs" | "organizations" | "user", Some((Some(var), _))) => instance(var),
            ("users" | "orgs" | "organizations", Some((None, a))) => own.first() == Some(&a),
            ("user", Some((None, a))) => !a.chars().all(|c| c.is_ascii_digit()),
            _ => true,
        };
        return (!held).then_some(
            "a path that finds a repository by its id or an account, which the host cannot hold to the instance's repository",
        );
    }
    for (k, segment) in segments.iter().skip(2).take(2).enumerate() {
        let held = match segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            Some(var) => instance(var),
            None => own.get(k) == Some(segment),
        };
        if !held {
            return Some("a path under a repository that is not the instance's repository");
        }
    }
    None
}
