// The route table of the installed adapter
// (tehas-app/tehas-factory#4569), read into what the gate begins each port
// call with. Included by host.rs, so every item here stays private to the
// host.
//
// The host parses neither file itself: core's `read_adapter` runs vetting's
// checks on `dist/routes.json` and `dist/operations.json`, fits the table
// inside the reach the vetted entry holds, and gives them back as data.
// The entry is the one source of every word the load reads beside the
// files: the documents of the persisted operations by their held sha256,
// the origins the gate is granted, the reach the gate judges every call
// against, and the plugin's own name. The host ships no copy of any of
// them, and its load names no provider's path word, endpoint or search
// word: a table is loaded or refused by the reach alone (H3, H7, H8, H12).
// Each persisted operation is made with the sha256 the entry gives its
// name, never the plugin's. Two laws ride the load beside the fit: the
// write items law, held where the fit reads the path (H14a, in core's
// dist), and the reading ports law: a method of any port `mcp.sock`
// serves has `writes: 0` and names no write route (H14b). Every route the
// gate's rules refuse, checked here as each port method's call and each
// route a method names none of, so a table is refused at load and never
// at a call. A sink is no request the gate begins, so it is no route of
// the plan: the blobs serve it.

use std::collections::BTreeMap;

use tehas_adapter_api::http::grant::{longest_body, Bound, Kind, Operation, Route, Type, Var};
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_core::features::AdapterPin;
use tehas_core::plugin::dist::{self, operations, routes};
use tehas_core::plugin::{release_entry::release_routes_sha256, vetted};

/// The word the credential port's own rows of a table are named by:
/// `credentials.mint`, `credentials.app`.
const CREDENTIALS: &str = "credentials";

/// The release's pin of the adapter's plugin release, compiled in: the
/// tag and the commit of the component the release installs beside the
/// host's program.
const COMPONENT_PIN: &str = include_str!("../../../../api/adapter/component.pin");

/// The release's default entries, compiled in: the vetted entry the
/// release ships for the adapter's plugin.
const DEFAULT_ENTRIES: &[u8] = include_bytes!("../../../../api/plugins-default");

/// The words of the release beside the host's program: the pin of the
/// adapter's component and the default entries the release ships. The
/// host opens with its own ([`Release::SHIPPED`]); a law gives its own,
/// and the production function reads both the same way. There is no test
/// door beside it.
pub struct Release<'a> {
    /// The text of `api/adapter/component.pin`.
    pub pin: &'a str,
    /// The bytes of `api/plugins-default`.
    pub defaults: &'a [u8],
}

impl Release<'_> {
    /// The release's own: what the host's program ships compiled in.
    pub const SHIPPED: Release<'static> = Release {
        pin: COMPONENT_PIN,
        defaults: DEFAULT_ENTRIES,
    };
}

/// The words of the vetted entry the table loads against: the documents
/// of its operations by their held sha256, the origins
/// it grants, and the reach it holds. The entry's own laws, read at the
/// acceptance of the entry, hold it to its label, its reach and its
/// operations; the load reads these and nothing else beside the two files.
struct FromEntry<'a> {
    documents: &'a BTreeMap<String, String>,
    origins: &'a [vetted::Origin],
    reach: &'a tehas_ports::Reach,
}

impl<'a> FromEntry<'a> {
    /// The words of `entry` the load reads, or which of them it lacks.
    fn of(entry: &'a vetted::Entry) -> Result<Self, String> {
        let lacks = |what: &str| format!("the vetted entry {what}");
        Ok(FromEntry {
            documents: (entry.operations.as_ref())
                .ok_or_else(|| lacks("declares no operations to hold"))?,
            origins: (entry.origins.as_ref())
                .ok_or_else(|| lacks("declares no origins to grant"))?,
            reach: (entry.reach.as_ref())
                .ok_or_else(|| lacks("holds no reach to fit the table under"))?,
        })
    }
}

/// One line for each set of answer words this host holds otherwise than
/// `answers`, the entry's own: the vetting tool reads a document by the
/// entry's words, and the running host reads its answer by
/// [`shipped_answers`]. A document can so pass the tool and have its answer
/// held, or the other way round, wherever it asks one of the words named.
pub fn answers_otherwise(answers: &tehas_ports::Answers) -> Vec<String> {
    let host = shipped_answers();
    let roots = |a: &tehas_ports::Answers| -> Vec<String> {
        let root = |(name, root)| format!("{name} as {root:?}");
        a.roots.iter().map(root).collect()
    };
    let one = |word: &String| vec![word.clone()];
    [
        ("data", one(&host.data), one(&answers.data)),
        ("roots", roots(&host), roots(answers)),
        ("identity.at", host.identity.at, answers.identity.at.clone()),
        ("identity.number", one(&host.identity.number), one(&answers.identity.number)),
        ("identity.name", one(&host.identity.name), one(&answers.identity.name)),
        ("references", host.references, answers.references.clone()),
        ("accounts", host.accounts, answers.accounts.clone()),
        ("account_keys", host.account_keys, answers.account_keys.clone()),
        ("self_keys", host.self_keys, answers.self_keys.clone()),
        ("stub_keys", host.stub_keys, answers.stub_keys.clone()),
        ("bare_keys", host.bare_keys, answers.bare_keys.clone()),
        ("connection", host.connection, answers.connection.clone()),
        ("items", one(&host.items), one(&answers.items)),
        ("linked", host.linked, answers.linked.clone()),
        ("cut", host.cut.into_iter().collect(), answers.cut.iter().cloned().collect()),
    ]
    .into_iter()
    .filter_map(|(set, host, entry)| {
        let alone = |a: &[String], b: &[String]| {
            let more: Vec<&str> = a.iter().filter(|w| !b.contains(w)).map(|w| w.as_str()).collect();
            if more.is_empty() { "nothing".to_string() } else { more.join(", ") }
        };
        let (host_alone, entry_alone) = (alone(&host, &entry), alone(&entry, &host));
        (host_alone != entry_alone).then(|| {
            format!("the host reads answers by its own words: {set}: the host alone has {host_alone}, the entry alone {entry_alone}")
        })
    })
    .collect()
}

/// Why this host would not serve the table `routes` and its `operations`
/// under `entry`, or nothing where it would: the load itself, with no
/// repository told, and after it the size of each question. The load holds
/// a document's text to the cap of a body; a send holds the whole body to
/// it, so a document whose longest values take it past the cap would load
/// and then fail for some projects alone. The vetting tool asks this before
/// it writes an entry (`cargo xtask adapter-vet`).
pub fn refuses_table(
    routes: &[u8],
    operations: Option<&[u8]>,
    entry: &vetted::Entry,
) -> Option<String> {
    let checked = || {
        let entry = FromEntry::of(entry)?;
        Table::load(routes, operations, &entry, None)?;
        let read = dist::read_adapter(routes, operations, Some(entry.reach))?;
        for r in &read.routes().routes {
            // Only a route that sends a stored document has a text here.
            let texts = read.operations().into_iter().flat_map(|l| &l.operations);
            let Some(o) = texts.into_iter().find(|o| o.name == r.operation) else {
                continue;
            };
            let mut variables = Vec::new();
            for v in &r.variables {
                let (ty, _, list) = typed(&v.ty)?;
                let bound = match v.source {
                    _ if list => Bound::Words(v.words.iter().map(|w| w.word.as_str()).collect()),
                    routes::Source::Instance => Bound::Instance(ty),
                    _ => Bound::Typed(ty),
                };
                variables.push((v.name.as_str(), bound));
            }
            let most = longest_body(&o.name, &o.text, &variables);
            if most > PERSISTED_BODY as usize {
                return Err(format!(
                    "{}: {}: its question may take {most} bytes and the host sends {PERSISTED_BODY}",
                    routes::ROUTES,
                    r.operation
                ));
            }
        }
        Ok(())
    };
    let held: Result<(), String> = checked();
    held.err()
}

/// The cap of a persisted operation's body: the schema states none, so
/// the host sets it.
const PERSISTED_BODY: u32 = 20480;

/// The cap of a rest write's body. A comment of 65536 characters is at
/// most 256 KiB as UTF-8; the JSON around it fits in the rest.
const REST_WRITE_BODY: u32 = 512 << 10;

/// The instance's own placeholder for a check of a table loaded with no
/// repository told: a word every place the instance fills can carry. The
/// instance's real words come at the call (`Table::call`); the check of
/// the whole table asks only what the gate asks of a filled route.
const PLACEHOLDER: &str = "tehas";

/// A port call's typed values by name: one value, or none for a null,
/// for an argument or a field of the intent; every value for a list.
type Values<'a> = &'a dyn Fn(&str) -> Option<Vec<String>>;

/// Where a variable of a route takes its value at a port call's entry.
/// Where the value comes from the call, `turns` holds the table's words
/// rows for the variable, empty where it has none; [`turn_words`] and
/// [`turn_one`] read them.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fill {
    /// Fixed when the table was loaded: the component's, held to its type.
    Loaded,
    /// The instance's word of the variable's name: the repository's owner
    /// or name, of the repository the host was told.
    Instance(String),
    /// The port call's argument of the variable's name; `null` where the
    /// table's ty takes a null.
    Argument { null: bool, turns: Vec<(String, String)> },
    /// The port call's list argument of the variable's name; `null` where
    /// the table's ty takes a null and the call gives none.
    Arguments { null: bool, turns: Vec<(String, String)> },
    /// The port call's typed intent, its field of the variable's name:
    /// the row's declared kind rides to the variable, so the fill holds
    /// a ref intent to the ref rules where the write lets it stand.
    Intent { ty: Type, turns: Vec<(String, String)> },
}

/// One route of the table as the gate takes it, its variables filled by
/// `fills` at each call.
#[derive(Clone, Debug)]
struct Planned {
    operation: String,
    route: Route,
    fills: Vec<Fill>,
    /// The row's own words as a download: the accept it asks and the
    /// size it expects, set for a sink row alone. The host walls the
    /// streaming path with them: the size holds the bytes written and
    /// the accept is the accept that goes out (10.2).
    sink: Option<(String, u64)>,
}

/// The carrier of the table's one carried figure, as the entry's reach
/// names it and as the routes of the table answer to it: the write of
/// the chosen row, the figure's variable of that write, the read the
/// figure must come from, and the pair naming the item on each side.
/// Built at the load, held whole or the table is refused.
#[derive(Clone, Debug)]
struct Carrier {
    /// The origin of the carrier's write.
    origin: String,
    /// The method of the carrier's write.
    method: String,
    /// The path template of the carrier's write.
    path: String,
    /// The variable of the write the figure fills.
    variable: String,
    /// The origin of that read.
    read_origin: String,
    /// The path template of that read.
    read_path: String,
    /// The field of the read's answer that holds the figure.
    field: String,
    /// The name of the read's argument that names its item.
    read_arg: String,
    /// The name of the write's argument that binds its item.
    write_arg: String,
}

/// The readings of the call in flight that a carried send is held to:
/// each row-named reading by the arguments that asked it, and the figure
/// its relayed answer held. Reset as each call enters, dropped when the
/// next begins: no reading of one call ever serves a write of another.
type Readings = Vec<(BTreeMap<String, String>, u64)>;

/// One port method of the table.
#[derive(Clone, Debug)]
struct Routed {
    credential: Credential,
    writes: u32,
    routes: Vec<Planned>,
}

/// The installed adapter's table, loaded: the origins the gate is granted,
/// the instance's repository, the reach the vetted entry holds (which the
/// gate judges every call of the table against), whether any route asks
/// the instance's word, and each port method's routes.
#[derive(Clone, Debug)]
struct Table {
    origins: Vec<Origin>,
    repository: Option<String>,
    reach: Option<tehas_ports::Reach>,
    /// Whether any route binds a variable the instance fills. The host
    /// asks for the instance's repository of a table that does
    /// (`repository_of`); one that asks nothing of the instance loads and
    /// serves with none told.
    uses_instance: bool,
    methods: BTreeMap<String, Routed>,
    /// The carrier of the table's one carried figure, where the entry's
    /// reach names one and the table's routes answer to it: the host
    /// holds every carried send of a call to that call's own readings.
    carrier: Option<Carrier>,
}

impl Table {
    /// The table of `routes` and `operations`, the files of the installed
    /// adapter, loaded against the vetted entry `entry`, for the instance
    /// whose repository, `owner/name`, is `repository`, or why it is
    /// refused. The entry is the only source beside the files: its reach
    /// fits the table (`dist::read_adapter`), holds every persisted
    /// operation's search to its search rule, and is held to its laws
    /// whole as the gate holds only a whole reach; its documents give each
    /// operation its held sha256; its origins are the table's, id and host
    /// for id and host, and no route carries a credential the entry does
    /// not give (H12). A variable named like a locator is the instance's
    /// alone, and the instance's words are `owner`, `name` and `repo` (H8);
    /// a query key names no repository and no account. A method of a
    /// reading port reads (H14b).
    fn load(
        routes: &[u8],
        operations: Option<&[u8]>,
        entry: &FromEntry<'_>,
        repository: Option<&str>,
    ) -> Result<Table, String> {
        let read = dist::read_adapter(routes, operations, Some(entry.reach))?;
        let mut made: BTreeMap<String, Operation> = BTreeMap::new();
        for o in read.operations().into_iter().flat_map(|l| &l.operations) {
            let Some(held) = entry.documents.get(&o.name) else {
                return Err(format!(
                    "{}: {}: an operation the vetted entry does not name",
                    operations::OPERATIONS,
                    o.name
                ));
            };
            let Some(search) = entry.reach.search.as_ref() else {
                return Err(format!(
                    "{}: {}: the vetted entry declares no search rule to judge its search with",
                    operations::OPERATIONS,
                    o.name
                ));
            };
            let op = Operation::new(&o.name, kind_of(o.op_type), held, &o.text, search)
                .map_err(|why| format!("{}: {why}", operations::OPERATIONS))?;
            made.insert(o.name.clone(), op);
        }
        // H12: each origin of the table is the entry's own, id for id and
        // host for host, and carries a credential only where the entry
        // gives one.
        for o in &read.routes().origins {
            let Some(held) = entry.origins.iter().find(|h| h.id == o.id) else {
                return Err(format!(
                    "{}: {}: an origin the vetted entry does not grant",
                    routes::ROUTES,
                    o.id
                ));
            };
            if held.host != o.host {
                return Err(format!(
                    "{}: {}: an origin the entry grants under another host",
                    routes::ROUTES,
                    o.id
                ));
            }
            if o.credential != routes::Credential::None && !held.credential {
                return Err(format!(
                    "{}: {}: a credential the vetted entry does not give",
                    routes::ROUTES,
                    o.id
                ));
            }
        }
        // H14b: a method of a reading port, any port `mcp.sock` serves,
        // reads: it writes nothing and names no write route. A method
        // names a port of the host's by its word, or the credential
        // port's rows by theirs: one of no port escapes no law of them.
        for (name, m) in read.routes().methods.iter().flatten() {
            let word = name.split('.').next().unwrap_or(name);
            let port = Port::parse(word);
            if port.is_none() && word != CREDENTIALS {
                return Err(format!(
                    "{}: {}: a method of no port the host serves",
                    routes::ROUTES,
                    name
                ));
            }
            if port.is_some_and(|p| sockets::serves(Socket::Mcp, p)) {
                if m.writes != 0 {
                    return Err(format!(
                        "{}: {}: a method of a reading port writes nothing",
                        routes::ROUTES,
                        name
                    ));
                }
                if let Some(r) = read
                    .routes()
                    .routes
                    .iter()
                    .find(|r| m.operations.contains(&r.operation) && routes::writes(r))
                {
                    return Err(format!(
                        "{}: {}: a method of a reading port names no write route",
                        routes::ROUTES,
                        r.operation
                    ));
                }
            }
        }
        let mut uses_instance = false;
        for r in &read.routes().routes {
            if r.variables
                .iter()
                .any(|v| v.source == routes::Source::Instance)
            {
                uses_instance = true;
            }
            held_to_the_instance(r, entry.reach)
                .map_err(|why| format!("{}: {}: {why}", routes::ROUTES, r.operation))?;
        }
        // The operations the standing port method names: the routes it
        // names alone are the host's own read, and a component route of
        // the one place keeps its plan (tehas-app/tehas-factory#5243).
        let standing: Vec<String> = read
            .routes()
            .methods
            .iter()
            .flatten()
            .find(|(name, _)| *name == tehas_adapter_api::shim::STANDING_PORT)
            .map(|(_, m)| m.operations.clone())
            .unwrap_or_default();
        let mut planned = Vec::new();
        for r in &read.routes().routes {
            // The credential ports' own routes, wholly: the one that
            // binds a taken figure or a holder value, the one that asks
            // by the App's credential or a taken one, and the one that
            // names one of the ports' operations. The reader has held
            // them to their bounds, the instance law and the fit have
            // held them as every other row, and only the vetted entry's
            // exact rows send them. The host loads such a route and
            // leaves it out of every call, so the component's call never
            // carries a taken figure or a holder value, also where a
            // method names it: the named operation is simply not of the
            // call's routes, and a request for it is refused as one off
            // them. The arms inside `planned_of` keep their own refusal
            // as the second wall for every route that reaches the plan.
            // Save the routes of the standing read: they stand on the
            // two rows the entry carries under the standing port method
            // alone, the host plans that pair itself beside
            // `Table::credential_call`, and the host fills the account
            // row's place with the caller's own argument, never a word
            // of the component (DS7 3.4, tehas-app/tehas-factory#5243).
            // The opening is by that method and nothing else: an
            // argument off these rows is still no port call's argument.
            if routes::is_ports_route(r) || stands_on_a_standing_row(r, entry.reach, &standing) {
                continue;
            }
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
            // The origins of the credential rows are granted with
            // their caps: the rows of the credential ports are loaded
            // into no call and planned by no method, so an origin that
            // stands under such rows alone would fall away here with
            // no methods, and a row with a body would meet no body the
            // origin may carry. The rows' own methods join the
            // methods, and a row with a body caps its origin as a
            // rest write does (tehas-app/tehas-factory#5533). The rows
            // of the standing read join them the same way: the host
            // plans and arms that pair itself, so an origin standing
            // under the standing pair alone would else fall away here
            // with no methods (tehas-app/tehas-factory#5243).
            let mut bodies: Vec<Option<u32>> = on.iter().map(|p| p.route.body).collect();
            for row in entry.reach.exact.iter().filter(|r| {
                r.origin == o.id
                    && (r.is_standing()
                        || r.methods.iter().any(|m| {
                            cred::Method::ALL
                                .iter()
                                .any(|mm| *m == format!("credentials.{}", mm.row_word()))
                        }))
            }) {
                if !methods.contains(&row.method.as_str()) {
                    methods.push(row.method.as_str());
                }
                if row.body.is_some() {
                    bodies.push(Some(REST_WRITE_BODY));
                }
            }
            if methods.is_empty() {
                continue;
            }
            let body = origin_body(bodies);
            let url = format!("https://{}", o.host);
            let credential = o.credential != routes::Credential::None;
            origins.push(
                Origin::new(&o.id, &url, credential, &methods, body)
                    .map_err(|why| format!("{}: {why}", routes::ROUTES))?,
            );
        }
        // The reach is held to its laws whole here, as the grant is made
        // of a whole reach: the entry's reach, which the acceptance of the
        // entry already held, joins the granted origins here alone.
        let grant = granted(origins.clone(), entry.reach)?;
        let mut methods = BTreeMap::new();
        for (name, m) in read.routes().methods.iter().flatten() {
            let routes: Vec<Planned> = planned
                .iter()
                .filter(|p| m.operations.contains(&p.operation))
                .cloned()
                .collect();
            let routed = Routed {
                credential: credential_of(name, m.credential)
                    .map_err(|why| format!("{}: {why}", routes::ROUTES))?,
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
        let carrier = held_to_the_reach(read.routes(), entry.reach)
            .map_err(|why| format!("{}: {why}", routes::ROUTES))?;
        Ok(Table {
            origins,
            repository: repository.map(str::to_string),
            reach: Some(entry.reach.clone()),
            uses_instance,
            methods,
            carrier,
        })
    }

    /// Whether the request of `origin`, `method` and `path` is the entry's
    /// persisted document: the origin it asks, the method it asks by, and
    /// the path's last segment names the persisted path's last word. The
    /// load fits every route this way; the answer check reads a request
    /// the same whole way, so the walk reads every persisted answer and
    /// no other.
    fn persists(&self, origin: &str, method: &str, path: &str) -> bool {
        let Some(p) = self.reach.as_ref().and_then(|r| r.persisted.as_ref()) else {
            return false;
        };
        origin == p.origin && method == "POST"
            && p.path.rsplit('/').next().is_some_and(|word| {
                path.rsplit('/')
                    .next()
                    .is_some_and(|last| routes::names(last, word))
            })
    }

    /// The bounds of the download row of port method `call` the request
    /// of `origin`, `method` and template `path` fits: the accept and the
    /// expect size the row names, None where the method plans no such row.
    /// The host walls the streaming path with them and refuses the parsed
    /// path of the row (10.2, tehas-app/tehas-factory#5557). The calling
    /// method's rows alone are read: another method's read of the same
    /// path hides no row (tehas-app/tehas-factory#5666).
    fn download(&self, call: &str, origin: &str, method: &str, path: &str) -> Option<(String, u64)> {
        let rows = &self.methods.get(call)?.routes;
        rows.iter()
            .find(|p| {
                p.route.origin == origin && p.route.method == method && p.route.path == path
            })
            .and_then(|p| p.sink.clone())
    }

    /// The call port method `method` begins the gate with, each variable
    /// filled from `args`, the call's typed values, its words turned by
    /// the table's rows where the variable has them. A route whose value
    /// the call does not give, whose word no row names, or whose word
    /// spells no kind the caller's words law names, is left out of
    /// the call, so its request is refused as one off the call's routes:
    /// the instance's word among them, where the host was told no
    /// repository. None for a method the table routes nothing of.
    fn call(&self, method: &str, args: Values<'_>) -> Option<Call> {
        let m = self.methods.get(method)?;
        // The proposal call alone: the host sets the bound of THIS one
        // call from the files it was given (the Entry's own word, never
        // one the adapter speaks), held between the standing cap and
        // 4 MiB; a call that gives no files, and every other method,
        // keeps the bound the rows load with (tehas-app/tehas-factory#5609).
        let room = if method == "code-host-writes.propose" {
            args("files-bytes")
                .and_then(|v| v.first()?.parse::<u32>().ok())
                .map(|n| n.clamp(REST_WRITE_BODY, 4 << 20))
        } else {
            None
        };
        let routes = m
            .routes
            .iter()
            .filter_map(|p| {
                let mut route = filled(p, args, self.repository.as_deref())?;
                if let Some(n) = room {
                    // Every write row of this call that carries a body
                    // rises together: the host names no path of the
                    // site, and the five writes with the ceiling of
                    // four mebibytes hold the rise.
                    if route.write {
                        route.body = route.body.map(|b| b.max(n));
                    }
                }
                Some(route)
            })
            .collect();
        Some(Call {
            method: method.to_string(),
            credential: m.credential,
            routes,
            writes: m.writes,
        })
    }

    /// The plan of one credential call of the credential ports, from the
    /// rows of the vetted entry alone: the exact rows of the reach whose
    /// methods name the call, held to one call of that word alone. The
    /// table's methods stay closed over the five: no route of the
    /// installed adapter's file plans a credential call, and a call no
    /// row of the entry answers is refused at the entry, so no row ever
    /// answers for another call (tehas-app/tehas-factory#5533). The
    /// gate renders the row from the call's armed values: the route names
    /// the place only, its path standing as the row's own template, of
    /// the entry's grammar — held at the acceptance of the entry and
    /// never read again as a template the adapter speaks. The gate holds
    /// such a route by the row itself, against the very row of the
    /// reach (the gate's `Call::check_entry`); a row that will not plan,
    /// a body the origin cannot carry among it, refuses the whole call,
    /// never drops one row in silence.
    fn credential_call(&self, name: &str) -> Option<Call> {
        let reach = self.reach.as_ref()?;
        let mut routes: Vec<Route> = Vec::new();
        for row in reach
            .exact
            .iter()
            .filter(|r| r.methods.iter().any(|m| m == name))
        {
            let body = match &row.body {
                None => None,
                Some(_) => match self
                    .origins
                    .iter()
                    .find(|o| o.id == row.origin)
                    .map(|o| o.body)?
                {
                    Body::Bounded(n) => Some(n),
                    Body::None => return None,
                },
            };
            let write = matches!(row.method.as_str(), "POST" | "PATCH" | "PUT" | "DELETE");
            routes.push(Route {
                origin: row.origin.clone(),
                method: row.method.clone(),
                path: row.path.clone(),
                vars: Vec::new(),
                query: Vec::new(),
                body,
                write,
                idempotent: !write,
                persisted: None,
            });
        }
        if routes.is_empty() {
            return None;
        }
        let writes = routes
            .iter()
            .filter(|r| r.write)
            .count()
            .try_into()
            .ok()?;
        Some(Call {
            method: name.to_string(),
            credential: Credential::None,
            routes,
            writes,
        })
    }
}

/// Whether route `r` is one of the two routes of the standing read:
/// its place stands on an exact row of the vetted entry that names the
/// standing port method alone, and the standing port method names the
/// operation of the route (DS7 3.4). Such a route is the host's own
/// read: the host plans the pair beside `Table::credential_call` and
/// arms it with the caller's argument, so the load leaves these routes
/// out of every plan as it leaves the credential ports' own, and the
/// account route's argument stands for the standing call's own word,
/// not for a component's. The place alone names no standing route: a
/// component route may share it with the standing row, and only the
/// name of the standing method keeps it out of the plan. A route of no
/// standing row keeps every refusal the load speaks
/// (tehas-app/tehas-factory#5243).
fn stands_on_a_standing_row(
    r: &routes::Route,
    reach: &tehas_ports::Reach,
    standing: &[String],
) -> bool {
    if !standing.contains(&r.operation) {
        return false;
    }
    let (Some(method), Some(path)) = (r.method, r.path.as_ref()) else {
        return false;
    };
    let method = method_of(method);
    reach.exact.iter().any(|row| {
        row.is_standing() && row.origin == r.origin && row.method == method && row.path == *path
    })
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

/// Route `p` with each variable filled from `args` and the instance's
/// `repository`, the call's own words turned by the table's rows where
/// the variable has them, or None where the call, or the instance, does
/// not give one of them, or gives a word no row names or no law spells.
fn filled(p: &Planned, args: Values<'_>, repository: Option<&str>) -> Option<Route> {
    let mut route = p.route.clone();
    for ((name, var), fill) in route.vars.iter_mut().zip(&p.fills) {
        *var = match (fill, &*var) {
            (Fill::Loaded, _) => continue,
            // A call of a table the host was told no repository of leaves
            // the route out: the instance's word is the one value no call
            // can bring.
            (Fill::Instance(word), Var::Instance(_)) => {
                let own = instance_word(word, repository, false).ok()?;
                Var::Instance(own)
            }
            (Fill::Argument { null, turns }, Var::Argument(ty, _)) => {
                let mut given = args(name).unwrap_or_default();
                match (given.pop(), given.is_empty(), null) {
                    (Some(v), true, _) => Var::Argument(*ty, Some(turn_one(&v, turns)?)),
                    (None, _, true) => Var::Argument(*ty, None),
                    _ => return None,
                }
            }
            (Fill::Arguments { null, turns }, Var::Arguments(ty, _)) => {
                match (args(name), null) {
                    (Some(given), _) => Var::Arguments(*ty, turn_words(&given, turns)?),
                    (None, true) => Var::Argument(*ty, None),
                    (None, false) => return None,
                }
            }
            (Fill::Intent { ty, turns }, Var::Intent(..)) => match args(name)?.as_slice() {
                [v] => Var::Intent(*ty, turn_one(v, turns)?),
                _ => return None,
            },
            _ => return None,
        };
    }
    Some(route)
}

/// Whether the caller's words law spells `given`: one of the happened
/// kinds a history's item types give. The fill turns words through a
/// variable's rows for these kinds alone: the priority and the unknown
/// spell no row word, and a kind of a newer ports answers only the
/// catch-all's word, so a row that happens to carry such a word must not
/// answer for them. The refusal is the fill's, fail closed.
fn spelled_kind(given: &str) -> bool {
    shim::spelled_kind_words().contains(&given)
}

/// The site's words for the caller's `given`, by the variable's rows, in
/// the table's order: None where a given word names no row or spells no
/// kind the words law names, so the route is left out of the call. A
/// variable of no rows fills verbatim.
fn turn_words(given: &[String], turns: &[(String, String)]) -> Option<Vec<String>> {
    if turns.is_empty() {
        return Some(given.to_vec());
    }
    given
        .iter()
        .all(|g| spelled_kind(g) && turns.iter().any(|(k, _)| k == g))
        .then(|| {
            turns
                .iter()
                .filter(|(k, _)| given.iter().any(|g| g == k))
                .map(|(_, w)| w.clone())
                .collect()
        })
}

/// The site's word of the caller's single word, by its row: None where
/// the word spells no kind the words law names, where none names it, or
/// where more than one does.
fn turn_one(given: &str, turns: &[(String, String)]) -> Option<String> {
    if turns.is_empty() {
        return Some(given.to_string());
    }
    if !spelled_kind(given) {
        return None;
    }
    let mut words = turns.iter().filter(|(k, _)| k == given).map(|(_, w)| w.clone());
    let word = words.next()?;
    words.next().is_none().then_some(word)
}

fn kind_of(t: operations::OperationType) -> Kind {
    match t {
        operations::OperationType::Query => Kind::Query,
        operations::OperationType::Mutation => Kind::Mutation,
    }
}

fn credential_of(name: &str, c: routes::Credential) -> Result<Credential, String> {
    match c {
        routes::Credential::Factory => Ok(Credential::Factory),
        routes::Credential::Person => Ok(Credential::Person),
        routes::Credential::None => Ok(Credential::None),
        // The App's own credential and the one taken from an earlier
        // answer belong to the credential ports alone: a method named
        // for that port may ask for one, and the gate renders and
        // proves its rows (#5179). Any other method that asks for one
        // is refused here.
        routes::Credential::App | routes::Credential::Taken
            if name.split('.').next() == Some(CREDENTIALS) =>
        {
            Ok(match c {
                routes::Credential::App => Credential::App,
                _ => Credential::Taken,
            })
        }
        routes::Credential::App | routes::Credential::Taken => {
            Err("a method of the credential ports: the credential ports answer it".to_string())
        }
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
        "filename" => Type::Filename,
        "label" => Type::Label,
        "login" => Type::Login,
        "datetime" => Type::Datetime,
        "bool" => Type::Bool,
        "cursor" => Type::Cursor,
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
/// `owner`, its name for `name` or `repo`. Where the host was told no
/// repository, the load's check alone proceeds on the `placeholder`; a
/// call never does, and a route the instance fills leaves the call
/// (`filled`).
fn instance_word(
    name: &str,
    repository: Option<&str>,
    placeholder: bool,
) -> Result<String, String> {
    let Some((owner, repo)) = repository.and_then(|r| r.split_once('/')) else {
        return match name {
            "owner" | "name" | "repo" if placeholder => Ok(PLACEHOLDER.to_string()),
            _ => Err(format!("the instance gives no {name}")),
        };
    };
    match name {
        "owner" => Ok(owner.to_string()),
        "name" | "repo" => Ok(repo.to_string()),
        _ => Err(format!("the instance gives no {name}")),
    }
}

/// `key` with case and `_` aside, as the gate reads a variable's name.
fn bare(key: &str) -> String {
    key.chars()
        .filter(|c| *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether a variable is named like a repository's locator: one of the
/// words the host keeps as its own, `owner`, `name`, a name that starts
/// `repo`, or a word the entry's reach adds. The reach's locators are the
/// entry's data; these words are the host's, no provider's.
fn locator(key: &str, locators: &[String]) -> bool {
    let key = bare(key);
    matches!(key.as_str(), "owner" | "name")
        || key.starts_with("repo")
        || locators.iter().any(|w| bare(w) == key)
}

/// Whether a query key is named like a repository's or an account's
/// locator: a `locator`, or a name that starts `owner`, `org`, `user`,
/// `login` or `account`. The host keeps these words as its own.
fn account_key(key: &str, locators: &[String]) -> bool {
    let bare = bare(key);
    locator(key, locators)
        || ["owner", "org", "user", "login", "account"]
            .iter()
            .any(|p| bare.starts_with(p))
}

/// Whether the route path `path` stands under a reach root that names the
/// repository by both its words: past such a root a `name` is the label's,
/// as it has always been, and no repository's (H8).
fn under_repository(reach: &tehas_ports::Reach, path: &str) -> bool {
    let segs: Vec<&str> = path.split('/').skip(1).collect();
    reach.roots.iter().any(|root| {
        let rs: Vec<&str> = root.path.split('/').skip(1).collect();
        rs.len() <= segs.len()
            && rs.iter().filter(|s| s.starts_with('{')).count() == 2
            && rs.iter().zip(&segs).all(|(x, y)| {
                (x.starts_with('{') && y.starts_with('{')) || (!x.starts_with('{') && *x == *y)
            })
    })
}

/// Why the route `r` names a repository or an account the instance does
/// not own (10.3: the repository is the host's), or Ok. A variable named
/// like a locator is the instance's alone, and the instance fills only
/// its own words, `owner`, `name` and `repo`; a `name` past a root that
/// names the repository by both its words is the label's, as today. A
/// query key names no repository and no account: the reach's rows and
/// roots hold the paths, and the instance's word is the only word a call
/// cannot bring.
fn held_to_the_instance(r: &routes::Route, reach: &tehas_ports::Reach) -> Result<(), String> {
    let named_by_a_root = r
        .path
        .as_deref()
        .is_some_and(|p| under_repository(reach, p));
    let names_objects = r.kind == routes::RouteKind::Sink;
    for v in &r.variables {
        if v.source == routes::Source::Instance {
            if !matches!(bare(&v.name).as_str(), "owner" | "name" | "repo") {
                return Err(format!(
                    "{}: the instance gives only its owner and its name",
                    v.name
                ));
            }
            continue;
        }
        // Past a root that names the repository by both its words a
        // `name` is the label's; on a sink it is the blob's own name,
        // which the host served into its own store.
        if bare(&v.name) == "name" && (named_by_a_root || names_objects) {
            continue;
        }
        if locator(&v.name, &reach.locators) {
            return Err(format!(
                "{}: a repository's locator is the instance's word alone",
                v.name
            ));
        }
    }
    if let Some((k, _)) = r
        .keys
        .iter()
        .find(|(k, _)| account_key(k, &reach.locators))
    {
        return Err(format!(
            "{k}: a query key that names a repository or an account"
        ));
    }
    Ok(())
}

/// Whether the chosen row's path is the route's: the same segments,
/// a brace of the row at any whole segment of the route and a route
/// brace only at a brace, as the fit reads one path of two.
fn row_fits(row: &str, path: &str) -> bool {
    let rs: Vec<&str> = row.split('/').skip(1).collect();
    let ps: Vec<&str> = path.split('/').skip(1).collect();
    rs.len() == ps.len()
        && rs.iter().zip(&ps).all(|(x, y)| {
            if is_brace(x) {
                !y.is_empty() && !y.contains(['{', '}', '%']) || is_brace(y)
            } else {
                !is_brace(y) && x == y
            }
        })
}

/// Whether the segment `s` is one name in braces.
fn is_brace(s: &str) -> bool {
    s.starts_with('{')
        && s.ends_with('}')
        && s.len() > 2
        && s[1..s.len() - 1]
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Why the table's carried figure is not the one the entry's reach
/// names, or the carrier built whole. The reach's chosen row holds its
/// carrier as a field of the row; the table carries at most one figure,
/// on the one write the row names, under the variable the carrier
/// names, and no read route carries. The read the carrier names stands
/// in the table, reads, and holds the pair's read argument; the write
/// holds the pair's write argument and the figure's variable, and no
/// other variable of its own. A figure of no named route and variable
/// refuses the whole mapping, as every refusal here does.
fn held_to_the_reach(
    t: &routes::RouteTable,
    reach: &tehas_ports::Reach,
) -> Result<Option<Carrier>, String> {
    let carried: Vec<&routes::Variable> = t
        .routes
        .iter()
        .flat_map(|r| &r.variables)
        .filter(|v| v.source == routes::Source::Carried)
        .collect();
    let named: Vec<&tehas_ports::Chosen> = reach.chosen.iter().filter(|c| c.carried.is_some()).collect();
    if named.is_empty() {
        return if carried.is_empty() {
            Ok(None)
        } else {
            Err("a carried figure of no route and variable the entry's reach names".to_string())
        };
    }
    if carried.is_empty() {
        // The reach permits a carrier the table does not use: a
        // permission held, no figure to hold.
        return Ok(None);
    }
    if named.len() > 1 {
        return Err("the reach names more than one carrier".to_string());
    }
    let row = named[0];
    let c = row.carried.as_ref().expect("named above");
    // The write of the row: a route of its method and its path, of no
    // kind but the rest, carrying the figure under the named variable.
    let write = t
        .routes
        .iter()
        .find(|r| {
            routes::writes(r)
                && r.kind == routes::RouteKind::Rest
                && r.method.is_some_and(|m| method_of(m) == row.method)
                && r.path.as_deref().is_some_and(|p| row_fits(&row.path, p))
                && r.variables.iter().any(|v| {
                    v.source == routes::Source::Carried && v.name == c.variable
                })
        })
        .ok_or_else(|| {
            format!(
                "a carried figure of no route and variable the entry's reach names: {}",
                c.variable
            )
        })?;
    // The pair names the write whole: its own variables are the pair's
    // write argument and the figure, the instance's words aside.
    let own: Vec<&str> = write
        .variables
        .iter()
        .filter(|v| v.source != routes::Source::Instance)
        .map(|v| v.name.as_str())
        .collect();
    if own != [c.write_arg.as_str(), c.variable.as_str()]
        && own != [c.variable.as_str(), c.write_arg.as_str()]
    {
        return Err(format!(
            "{}: the write's own variables are the carrier's pair alone",
            write.operation
        ));
    }
    // The read of the carrier: a route of its operation, a read of the
    // rest, holding the pair's read argument.
    let read = t
        .routes
        .iter()
        .find(|r| r.operation == c.read)
        .ok_or_else(|| format!("the reach's carrier reads no route of the table: {}", c.read))?;
    if routes::writes(read) || read.kind != routes::RouteKind::Rest {
        return Err(format!(
            "the reach's carrier reads no read of the table: {}",
            c.read
        ));
    }
    if !read.variables.iter().any(|v| v.name == c.read_arg) {
        return Err(format!(
            "{}: the read holds no argument the carrier names: {}",
            read.operation, c.read_arg
        ));
    }
    Ok(Some(Carrier {
        origin: write.origin.clone(),
        method: method_of(write.method.expect("a rest route names its method")).to_string(),
        path: write.path.clone().expect("the fit named its path"),
        variable: c.variable.clone(),
        read_origin: read.origin.clone(),
        read_path: read.path.clone().expect("a read route names its path"),
        field: c.field.clone(),
        read_arg: c.read_arg.clone(),
        write_arg: c.write_arg.clone(),
    }))
}

/// The gate's route of table route `r`, its operation made from `made`,
/// or why there is none. The fit has already put the route under a root,
/// on a row or at the entry's document; this turns what it found into the
/// call's typed parts. A sink is a download the gate begins: it asks with
/// its GET method on its path, names the media it accepts and the size
/// it expects, and is planned like any other reading, held to those
/// words by the host's streaming wall. A download row that names none of
/// them refuses the table at the load: it is not passed over in silence,
/// for silence is what hid every download from every law (10.2,
/// tehas-app/tehas-factory#5557).
fn planned_of(
    r: &routes::Route,
    made: &BTreeMap<String, Operation>,
    repository: Option<&str>,
) -> Result<Option<Planned>, String> {
    let sink = r.kind == routes::RouteKind::Sink;
    let persisted = r.kind == routes::RouteKind::Graphql;
    let (Some(method), Some(path)) = (r.method, r.path.as_ref()) else {
        return Err("a route names its method and its path".to_string());
    };
    let method = method_of(method);
    let mut bounds = None;
    if sink {
        // A download row names its four words whole, or the load falls:
        // the GET that asks, the path it asks on (the arm above), the
        // media it accepts and the size it expects, a plain decimal
        // above zero. A row of another method asks for no bytes.
        if method != "GET" {
            return Err("a download row asks with GET".to_string());
        }
        let accept = r
            .accept
            .as_deref()
            .filter(|a| !a.is_empty())
            .ok_or("a download row names the media it accepts")?;
        let size = r
            .expect_size
            .as_deref()
            .and_then(canonical)
            .ok_or("a download row names the size it expects")?;
        bounds = Some((accept.to_string(), size));
    }
    let mut vars = Vec::new();
    let mut fills = Vec::new();
    for v in &r.variables {
        let (ty, null, list) = typed(&v.ty)?;
        let turns: Vec<(String, String)> = v
            .words
            .iter()
            .map(|w| (w.kind.clone(), w.word.clone()))
            .collect();
        let (var, fill) = match (v.source, persisted, list) {
            (routes::Source::Instance, _, false) => (
                Var::Instance(instance_word(&v.name, repository, true)?),
                Fill::Instance(v.name.clone()),
            ),
            (routes::Source::Argument, true, false) => (
                Var::Argument(ty, None),
                Fill::Argument { null, turns },
            ),
            (routes::Source::Argument, true, true) => (
                Var::Arguments(ty, Vec::new()),
                Fill::Arguments { null, turns },
            ),
            // A variable of a route of no persisted operation is not the
            // port call's argument: the call's argument is the persisted
            // operation's variable alone. The component gives the value,
            // held to its type, where the fit lets its word stand in the
            // path (H14a).
            (routes::Source::Argument, false, _) => {
                return Err(format!(
                    "{}: only a persisted operation's variable is the port call's argument",
                    v.name
                ))
            }
            // The carried figure rides as the component's word does: it
            // renders the figure into the call's args, and the host's
            // call law holds it to the call's own reading before the
            // send. A carried figure stands on no persisted route: the
            // reader refuses one there, and the law here keeps the
            // refusal whole on this side too.
            (routes::Source::Adapter, _, false) | (routes::Source::Carried, false, false) => {
                (Var::Adapter(ty), Fill::Loaded)
            }
            (routes::Source::Carried, true, false) => {
                return Err(format!("{}: a carried figure stands on no persisted route", v.name))
            }
            // The second wall: the load leaves the credential ports'
            // rows out of every call, so no row of theirs reaches this
            // plan; should one ever stand here, the refusal stays whole,
            // each naming its source and no other.
            (routes::Source::Taken, _, _) => {
                return Err(format!("{}: a taken value stands in no route", v.name))
            }
            (routes::Source::Holder, _, _) => {
                return Err(format!("{}: a holder value stands in no route", v.name))
            }
            (routes::Source::Intent, _, false) => {
                (Var::Intent(ty, String::new()), Fill::Intent { ty, turns })
            }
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
        sink: bounds,
    }))
}

/// The figure a carried send may carry: a plain decimal above zero, a
/// `u64` the code rendered, never a string branch, never a leading zero,
/// never zero. None for any other text.
fn canonical(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) || text.as_bytes()[0] == b'0' {
        return None;
    }
    let n = text.parse::<u64>().ok()?;
    (n.to_string() == text).then_some(n)
}

/// The grant of `origins` under the vetted entry's `reach`, with the
/// answer headers the entry names to be read. Every other header outside
/// the port's own list stays with the host.
fn granted(origins: Vec<Origin>, reach: &p::Reach) -> Result<Grant, String> {
    let read: Vec<&str> = reach
        .headers
        .read
        .iter()
        .flatten()
        .map(String::as_str)
        .collect();
    Grant::with_reach(origins, &[], &read, reach.clone())
}

impl Data {
    /// The carried send's law of the call in flight, judged before the
    /// gate sees the request: where the table holds a carrier and the
    /// call holds its record, and this request is the carrier's write,
    /// the send goes only on what this very call read. The write comes
    /// with no body, its arguments name the pair whole, the figure is
    /// the very one a reading of the carrier's row relayed when it
    /// asked with the write's own item under the pair's read argument,
    /// and no two readings under one set of arguments answer apart.
    /// Every refusal is the host's, before the first byte:
    /// nothing leaves the host. A fault of the wire is none of the
    /// carrier's business: it inherits the funnel's standing transport
    /// laws unchanged.
    fn carried_law(&self, req: &wh::Outbound) -> Option<wh::Rule> {
        let c = self.table.as_ref()?.carrier.as_ref()?;
        let readings = self.carried.as_ref()?;
        if req.origin != c.origin || req.method != c.method || req.path != c.path {
            return None;
        }
        // No body-position carrier names the remove route: the figure
        // rides only in the path, where the load named it.
        if req.body.is_some() {
            return Some(wh::Rule::Body);
        }
        // The write's own arguments are the pair, whole: the write
        // argument that names its item, and the figure.
        let mut given: BTreeMap<&str, &str> = BTreeMap::new();
        for (k, v) in &req.args {
            if given.insert(k.as_str(), v.as_str()).is_some() {
                return Some(wh::Rule::Route);
            }
        }
        let names: Vec<&str> = given.keys().copied().collect();
        if names != [c.write_arg.as_str(), c.variable.as_str()]
            && names != [c.variable.as_str(), c.write_arg.as_str()]
        {
            return Some(wh::Rule::Route);
        }
        let Some(figure) = canonical(given[c.variable.as_str()]) else {
            return Some(wh::Rule::Route);
        };
        // Two stored readings under identical arguments answering apart
        // refuse alike: the record no longer names one figure. The pair
        // binds values as well as names: the reading that relayed the
        // figure must have asked with the write's own item under the
        // read argument, so a figure read of another item is no figure
        // of the one this write removes.
        let apart = readings.iter().enumerate().any(|(a, x)| {
            readings[a + 1..]
                .iter()
                .any(|y| x.0 == y.0 && x.1 != y.1)
        });
        let item = given[c.write_arg.as_str()];
        let bound = readings
            .iter()
            .any(|(a, f)| *f == figure && a.get(&c.read_arg).map(String::as_str) == Some(item));
        if apart || !bound {
            return Some(wh::Rule::Route);
        }
        None
    }

    /// The row-named reading of the call: where this very call ran the
    /// carrier's read and the relayed answer holds a figure under the
    /// carrier's field, a plain decimal above zero as the code rendered
    /// it, the arguments that asked and the figure join the record. A
    /// refused request, a fault, another status and an answer without
    /// the figure record nothing.
    fn carried_note(&mut self, req: &wh::Outbound, answer: &Result<wh::Answer, wh::Error>) {
        let (Some(readings), Some(c)) = (
            self.carried.as_mut(),
            self.table.as_ref().and_then(|t| t.carrier.as_ref()),
        ) else {
            return;
        };
        if req.origin != c.read_origin || req.method != "GET" || req.path != c.read_path {
            return;
        }
        let Ok(answer) = answer else { return };
        if !matches!(answer.status, 200..=299) {
            return;
        }
        // The answer is read with the host's one strict reader, the
        // mint's and the persisted walk's: a body that does not read
        // whole holds no figure, and a figure is a positive integer the
        // reader itself gives, never a text of digits.
        let figure = match tehas_ports::json::read(&answer.body) {
            Some(tehas_ports::json::Word::Object(entries)) => entries
                .iter()
                .find(|(k, _)| *k == c.field)
                .and_then(|(_, v)| match v {
                    tehas_ports::json::Word::Number(tehas_ports::json::Number::Pos(n)) if *n > 0 => {
                        Some(*n)
                    }
                    _ => None,
                }),
            _ => None,
        };
        let Some(figure) = figure else {
            return;
        };
        let args: BTreeMap<String, String> = req.args.iter().cloned().collect();
        if args.contains_key(&c.read_arg) {
            readings.push((args, figure));
        }
    }
}
