//! The route table the host loads (tehas-app/tehas-factory#4569): each
//! port method's call the gate begins, made from core's read of the
//! installed adapter's `dist/routes.json` and `dist/operations.json`,
//! every persisted operation held to the sha256 the factory's corpus
//! gives its name. A table the gate's rules refuse is refused when it is
//! loaded, never at a call.

use std::time::{Duration, Instant};

use tehas_adapter_api::http::grant::{Body, Call, Grant, Kind, Operation, Type, Var};
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::lend::Desk;
use tehas_core::plugin::dist::operations;

use super::{limits, Table, CORPUS, PERSISTED_BODY, REST_WRITE_BODY};

/// The repository of the laws' instance.
pub(super) const REPO: &str = "acme/widgets";

/// The path the laws' persisted routes send to.
pub(super) const ENDPOINT: &str = super::sent_tests::common::GRAPHQL;

/// A persisted read route of the table's schema, its operation, path and
/// variables to fill.
const ROUTE: &str = include_str!("../../tests/fixtures/persisted-route.json");

/// The corpus's text and sha256 of operation `name`.
pub(super) fn held(name: &str) -> (String, String) {
    let corpus = operations::read(CORPUS).expect("the corpus reads");
    let o = corpus
        .operations
        .into_iter()
        .find(|o| o.name == name)
        .unwrap_or_else(|| panic!("the corpus names {name}"));
    (o.text, o.sha256)
}

/// `s` as a JSON string.
fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One persisted operation of a plugin's file: its name, its text and the
/// sha256 the plugin wrote beside it.
pub(super) struct Op {
    pub(super) name: String,
    pub(super) text: String,
    pub(super) sha256: String,
}

impl Op {
    /// The corpus's own operation `name`, as a plugin carries it.
    pub(super) fn of(name: &str) -> Op {
        let (text, sha256) = held(name);
        Op {
            name: name.to_string(),
            text,
            sha256,
        }
    }
}

/// A plugin's `dist/operations.json` of `ops`.
pub(super) fn operations_file(ops: &[Op]) -> String {
    let each: Vec<String> = ops
        .iter()
        .map(|o| {
            format!(
                "{{\"name\": {}, \"type\": \"query\", \"sha256\": {}, \"text\": {}}}",
                quoted(&o.name),
                quoted(&o.sha256),
                quoted(&o.text)
            )
        })
        .collect();
    format!("{{\"corpus\": 1, \"operations\": [{}]}}", each.join(", "))
}

/// A persisted read route of operation `op` with `vars`, each `(name, ty,
/// source)`.
pub(super) fn persisted(op: &str, vars: &[(&str, &str, &str)]) -> String {
    let vars: Vec<String> = vars
        .iter()
        .map(|(n, ty, src)| {
            format!("{{\"name\": \"{n}\", \"ty\": \"{ty}\", \"source\": \"{src}\"}}")
        })
        .collect();
    ROUTE
        .trim_end()
        .replace("@OP@", op)
        .replace("@PATH@", ENDPOINT)
        .replace("@VARS@", &vars.join(", "))
}

/// A route table of `routes` on the origin `api`, its port methods
/// `methods`, each `(name, operations)`.
pub(super) fn table_file(routes: &[String], methods: &[(&str, &[&str])]) -> String {
    let methods: Vec<String> = methods
        .iter()
        .map(|(m, ops)| {
            let ops: Vec<String> = ops.iter().map(|o| quoted(o)).collect();
            format!(
                "\"{m}\": {{\"credential\": \"none\", \"writes\": 0, \"operations\": [{}]}}",
                ops.join(", ")
            )
        })
        .collect();
    format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        methods.join(", ")
    )
}

/// The laws' route table: a read of one pull request, its files paged by
/// a cursor that may be null, a list of comments by their ids, and the
/// repository itself, each its own port method.
pub(super) fn sample() -> (String, String) {
    let repo = [
        ("owner", "text(100)", "instance"),
        ("name", "text(100)", "instance"),
    ];
    let with = |more: &[(&'static str, &'static str, &'static str)]| {
        let mut all = repo.to_vec();
        all.extend_from_slice(more);
        all
    };
    let routes = vec![
        persisted("BoardOnePull", &with(&[("number", "number", "argument")])),
        persisted(
            "BoardMoreFiles",
            &with(&[
                ("number", "number", "argument"),
                ("files", "text(255)?", "argument"),
            ]),
        ),
        persisted(
            "CommentEdits",
            &with(&[("ids", "list(text(64))", "argument")]),
        ),
        persisted("Repository", &repo),
    ];
    let table = table_file(
        &routes,
        &[
            ("board.open_change", &["BoardOnePull"]),
            ("board.more_files", &["BoardMoreFiles"]),
            ("tickets.comment_edits", &["CommentEdits"]),
            ("code-host.repository", &["Repository"]),
        ],
    );
    let ops = [
        "BoardOnePull",
        "BoardMoreFiles",
        "CommentEdits",
        "Repository",
    ]
    .map(Op::of);
    (table, operations_file(&ops))
}

/// The laws' table, loaded for the laws' repository.
pub(super) fn loaded() -> Table {
    let (table, ops) = sample();
    Table::load(table.as_bytes(), Some(ops.as_bytes()), None, Some(REPO)).expect("the table loads")
}

/// The typed values of a call: each name with its values.
pub(super) fn given(values: &[(&str, &[&str])]) -> impl Fn(&str) -> Option<Vec<String>> {
    let values: Vec<(String, Vec<String>)> = values
        .iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect();
    move |name| {
        values
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

/// Every value any call of the sample's methods takes.
fn every_value() -> impl Fn(&str) -> Option<Vec<String>> {
    given(&[
        ("number", &["7"]),
        ("files", &["Y3Vyc29y"]),
        ("ids", &["IC_1", "IC_2"]),
    ])
}

/// Why the table of `table` and `ops` is refused, for the laws' repository.
fn refused(table: &str, ops: &str) -> String {
    match Table::load(table.as_bytes(), Some(ops.as_bytes()), None, Some(REPO)) {
        Ok(_) => panic!("the table loads:\n{table}\n{ops}"),
        Err(why) => why,
    }
}

/// A wire that is never asked: the laws below begin calls and send none.
struct Unasked;

impl Wire for Unasked {
    fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
        panic!("a law that begins a call sent a request")
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// Every operation of the plugin's `dist/operations.json` is sent by a
/// route of a port method's call, and the gate, granted the table's
/// origins and the instance's repository, begins that call.
#[test]
fn every_operation_of_the_plugins_list_reaches_a_route_the_gate_begins() {
    let (_, ops) = sample();
    let listed = operations::read(ops.as_bytes()).expect("the list reads");
    let t = loaded();
    let grant = Grant::new(t.origins.clone(), &[], &[]).expect("the grant is made");
    for o in &listed.operations {
        let calls: Vec<Call> = t
            .methods
            .keys()
            .filter_map(|m| t.call(m, &every_value()))
            .filter(|c| {
                c.routes.iter().any(|r| {
                    r.persisted
                        .as_ref()
                        .is_some_and(|p| *p == persisted_of(&o.name))
                })
            })
            .collect();
        assert_eq!(calls.len(), 1, "{}: one method sends it", o.name);
        let mut gate = Gate::new(
            "p",
            "i",
            t.repository.as_deref(),
            grant.clone(),
            limits(),
            Unasked,
            Desk::new(limits().renew),
        );
        let begun = gate.begin(
            calls[0].clone(),
            Instant::now() + Duration::from_secs(30),
            None,
        );
        assert_eq!(begun, Ok(()), "{}: the gate begins its call", o.name);
        gate.end();
    }
}

/// The operation the gate would make of the corpus's own text and sha256.
fn persisted_of(name: &str) -> Operation {
    let (text, sha256) = held(name);
    Operation::new(name, Kind::Query, &sha256, &text).expect("the corpus's own text")
}

/// Each persisted operation is the gate's, of the corpus's sha256: the
/// route sends that text, with the body cap of a persisted operation.
#[test]
fn a_persisted_route_sends_the_corpus_operation_under_the_persisted_cap() {
    let call = loaded()
        .call("board.open_change", &every_value())
        .expect("the method is routed");
    assert_eq!(call.routes.len(), 1);
    let r = &call.routes[0];
    assert_eq!(r.persisted, Some(persisted_of("BoardOnePull")));
    assert_eq!(r.body, Some(PERSISTED_BODY));
    assert_eq!(PERSISTED_BODY, 20480);
    assert_eq!(
        (r.origin.as_str(), r.method.as_str(), r.path.as_str()),
        ("api", "POST", ENDPOINT)
    );
    assert!(!r.write && r.idempotent && r.query.is_empty());
}

/// The plugin's own sha256 is never taken: its file may write any, and
/// the corpus's text loads all the same.
#[test]
fn the_plugins_own_sha256_is_never_taken() {
    let (table, _) = sample();
    let mut ops = [
        "BoardOnePull",
        "BoardMoreFiles",
        "CommentEdits",
        "Repository",
    ]
    .map(Op::of);
    for o in &mut ops {
        o.sha256 = "0".repeat(64);
    }
    let t = Table::load(
        table.as_bytes(),
        Some(operations_file(&ops).as_bytes()),
        None,
        Some(REPO),
    );
    assert!(t.is_ok(), "{:?}", t.err());
}

/// A text whose sha256 is not the one the corpus gives its name is refused
/// when the table is loaded, even where the plugin wrote that text's own
/// sha256 beside it.
#[test]
fn a_text_whose_sha256_is_not_the_corpus_one_is_refused_at_load() {
    let (table, _) = sample();
    let mut ops = [
        "BoardOnePull",
        "BoardMoreFiles",
        "CommentEdits",
        "Repository",
    ]
    .map(Op::of);
    ops[0].text = ops[0].text.replace("title", "title body");
    ops[0].sha256 = tehas_core::sum::sha256_hex(ops[0].text.as_bytes());
    let why = refused(&table, &operations_file(&ops));
    assert!(
        why.contains("BoardOnePull: the text is not of its sha256"),
        "{why}"
    );
}

/// A table whose operation text differs from the corpus text by one byte
/// is refused when it is loaded.
#[test]
fn a_text_one_byte_off_the_corpus_text_is_refused_at_load() {
    let (table, _) = sample();
    let mut ops = [
        "BoardOnePull",
        "BoardMoreFiles",
        "CommentEdits",
        "Repository",
    ]
    .map(Op::of);
    let at = ops[1]
        .text
        .find("additions")
        .expect("the text names additions");
    ops[1].text.replace_range(at..at + 1, "A");
    assert_eq!(ops[1].text.len(), Op::of("BoardMoreFiles").text.len());
    let why = refused(&table, &operations_file(&ops));
    assert!(
        why.contains("BoardMoreFiles: the text is not of its sha256"),
        "{why}"
    );
}

/// A table that names an operation the corpus does not name is refused
/// when it is loaded, whatever text and sha256 the plugin gives it.
#[test]
fn an_operation_the_corpus_does_not_name_is_refused_at_load() {
    let (text, _) = held("Repository");
    let text = text.replacen("Repository", "RepositoryOwn", 1);
    let own = Op {
        name: "RepositoryOwn".to_string(),
        sha256: tehas_core::sum::sha256_hex(text.as_bytes()),
        text,
    };
    let repo = [
        ("owner", "text(100)", "instance"),
        ("name", "text(100)", "instance"),
    ];
    let table = table_file(
        &[persisted("RepositoryOwn", &repo)],
        &[("code-host.repository", &["RepositoryOwn"])],
    );
    let why = refused(&table, &operations_file(&[own]));
    assert!(
        why.contains("RepositoryOwn: an operation the host's corpus does not name"),
        "{why}"
    );
}

/// A route variable of no source, or a source of no variable, is refused
/// when the table is loaded: on a persisted route against the variables
/// its text declares, on any other against its path.
#[test]
fn a_variable_of_no_source_or_a_source_of_no_variable_is_refused_at_load() {
    let ops = operations_file(&[Op::of("BoardOnePull")]);
    let method: &[(&str, &[&str])] = &[("board.open_change", &["BoardOnePull"])];
    let repo = [
        ("owner", "text(100)", "instance"),
        ("name", "text(100)", "instance"),
    ];
    let unsourced = table_file(&[persisted("BoardOnePull", &repo)], method);
    let why = refused(&unsourced, &ops);
    assert!(
        why.contains("a variable of the operation with no source"),
        "{why}"
    );
    let mut extra = repo.to_vec();
    extra.extend([
        ("number", "number", "argument"),
        ("extra", "number", "argument"),
    ]);
    let unused = table_file(&[persisted("BoardOnePull", &extra)], method);
    let why = refused(&unused, &ops);
    assert!(
        why.contains("a source of no variable of the operation"),
        "{why}"
    );
    let rest = |vars: &str| {
        let route = format!(
            "{{\"operation\": \"items.get\", \"kind\": \"rest\", \"method\": \"GET\", \"path\": \"/repos/acme/{{repo}}/items/{{item}}\", \"origin\": \"api\", \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": [{vars}]}}"
        );
        table_file(&[route], &[("tickets.item", &["items.get"])])
    };
    let repo = "{\"name\": \"repo\", \"ty\": \"label\", \"source\": \"instance\"}";
    let item = "{\"name\": \"item\", \"ty\": \"number\", \"source\": \"argument\"}";
    let other = "{\"name\": \"other\", \"ty\": \"number\", \"source\": \"argument\"}";
    let no_ops = |t: &str| Table::load(t.as_bytes(), None, None, Some(REPO));
    assert!(no_ops(&rest(&format!("{repo}, {item}"))).is_ok());
    let why = no_ops(&rest(repo)).expect_err("the path's item has no source");
    assert!(why.contains("item has no source"), "{why}");
    let why = no_ops(&rest(&format!("{repo}, {item}, {other}"))).expect_err("other is no variable");
    assert!(why.contains("a source of no variable"), "{why}");
}

/// The instance's words fill a route's repository from the instance, and
/// the call's typed arguments the rest, each of its port type: a value, a
/// null where the ty takes one, or a list. A route whose value the call
/// does not give is left out of the call.
#[test]
fn the_instance_and_the_calls_arguments_fill_the_variables() {
    let t = loaded();
    let vars = |m: &str, args: &dyn Fn(&str) -> Option<Vec<String>>| {
        let call = t.call(m, args).expect("the method is routed");
        call.routes.into_iter().map(|r| r.vars).next()
    };
    let s = |v: &str| v.to_string();
    let repo = vec![
        (s("owner"), Var::Instance(s("acme"))),
        (s("name"), Var::Instance(s("widgets"))),
    ];
    let with = |more: Vec<(String, Var)>| {
        let mut all = repo.clone();
        all.extend(more);
        Some(all)
    };
    assert_eq!(
        vars("board.open_change", &given(&[("number", &["7"])])),
        with(vec![(
            s("number"),
            Var::Argument(Type::Number, Some(s("7")))
        )])
    );
    assert_eq!(
        vars("board.more_files", &given(&[("number", &["7"])])),
        with(vec![
            (s("number"), Var::Argument(Type::Number, Some(s("7")))),
            (s("files"), Var::Argument(Type::Text(255), None)),
        ])
    );
    assert_eq!(
        vars(
            "tickets.comment_edits",
            &given(&[("ids", &["IC_1", "IC_2"])])
        ),
        with(vec![(
            s("ids"),
            Var::Arguments(Type::Text(64), vec![s("IC_1"), s("IC_2")])
        )])
    );
    assert_eq!(vars("code-host.repository", &given(&[])), with(vec![]));
    assert_eq!(
        vars("board.open_change", &given(&[])),
        None,
        "no number, no route"
    );
    assert_eq!(
        vars("board.open_change", &given(&[("number", &["7", "8"])])),
        None,
        "two numbers for one"
    );
    assert!(
        t.call("tickets.unknown", &given(&[])).is_none(),
        "no method, no call"
    );
}

/// A repository's locator from the port call is the gate's refusal, so a
/// table that sources one so is refused when it is loaded.
#[test]
fn a_locator_from_the_call_is_refused_at_load() {
    let route = persisted(
        "Repository",
        &[
            ("owner", "text(100)", "instance"),
            ("name", "text(100)", "argument"),
        ],
    );
    let table = table_file(&[route], &[("code-host.repository", &["Repository"])]);
    let why = refused(&table, &operations_file(&[Op::of("Repository")]));
    assert!(why.contains("a repository's from the instance"), "{why}");
}

/// The route cases of the locator law: each with whether it loads.
const LOCATORS: &str = include_str!("../../tests/fixtures/route-locators.json");

/// The cases of the locator law of `law`, or every case for none: each
/// loads, or is refused for naming more than the instance's repository,
/// as it says, with the corpus's operation of its name where the corpus
/// names one, so core's read takes it. Gives how many cases it held.
fn locators(law: Option<&str>) -> usize {
    let all = super::replay_tests::json(LOCATORS, tehas_core::call::store_failed);
    let repository = all["repository"].as_str().expect("a repository");
    assert_eq!(repository, REPO);
    let cases = all["cases"].as_array().expect("a list of cases");
    let mut held = 0;
    for c in cases {
        if law.is_some() && c["law"].as_str() != law {
            continue;
        }
        held += 1;
        let what = c["case"].as_str().expect("a case");
        let table = table_file(&[c["route"].to_string()], &[]);
        let op = c["route"]["operation"].as_str().expect("an operation");
        let named = operations::read(CORPUS)
            .expect("the corpus reads")
            .operations
            .iter()
            .any(|o| o.name == op);
        let ops = named.then(|| operations_file(&[Op::of(op)]));
        let got = Table::load(
            table.as_bytes(),
            ops.as_deref().map(str::as_bytes),
            None,
            Some(REPO),
        );
        match (c["loads"].as_bool().expect("loads or not"), got) {
            (true, Ok(_)) => {}
            (false, Err(why)) => {
                assert!(why.contains("the instance's repository"), "{what}: {why}")
            }
            (true, Err(why)) => panic!("{what}: refused: {why}"),
            (false, Ok(_)) => panic!("{what}: loads"),
        }
    }
    held
}

/// A repository's locator comes from the instance alone, on every kind of
/// route (10.3): a rest route loads only under `/repos/` of the instance's
/// repository, each place holding the instance's own word, and a route of
/// any kind whose first segment is not a plain literal is refused. A table
/// whose route takes an owner, a repo, or the repository's name from the
/// adapter, writes another repository in its path, finds a repository by
/// its id, or has a query key named for a repository or an
/// account, is refused when it is loaded. A label's name under the
/// instance's own repository, the instance's own literal path, the two
/// account reads of exactly `/user/<account id>` and `/users/<login>`, a
/// page's keys and a sink's object name load.
#[test]
fn a_rest_locator_from_the_adapter_is_refused_at_load() {
    assert_eq!(locators(None), 65);
}

/// Under `/repos/` the owner's place takes the instance's owner alone and
/// the repo's place its repo or name alone, each by its own word: a
/// variable the instance fills in the other's place, or in both, is
/// refused, as is one of them as a user's or an organization's account.
#[test]
fn a_place_of_the_repository_takes_its_own_word_alone() {
    assert_eq!(locators(Some("place")), 7);
}

/// A route whose first segment is a variable, or any word but `repos` on a
/// rest route, is refused: the first segment is what says a path names a
/// repository at all.
#[test]
fn a_first_segment_that_is_a_variable_is_refused() {
    assert_eq!(locators(Some("first")), 7);
}

/// A repository named past the first segment, after a team, a network, a
/// star or the instance's own repository, is refused.
#[test]
fn a_repository_named_past_the_first_segment_is_refused() {
    assert_eq!(locators(Some("past")), 9);
}

/// A variable of the instance needs the instance's repository: a host that
/// knows none refuses the table that names one.
#[test]
fn an_instance_word_with_no_repository_is_refused_at_load() {
    let (table, ops) = sample();
    let why =
        Table::load(table.as_bytes(), Some(ops.as_bytes()), None, None).expect_err("no repository");
    assert!(why.contains("the host knows no repository"), "{why}");
}

/// Where the host has the vetted entry's routes hash, a table not of it
/// is refused before it is read.
#[test]
fn a_table_not_of_the_vetted_routes_hash_is_refused_at_load() {
    let (table, ops) = sample();
    let own = tehas_core::sum::sha256_hex(table.as_bytes());
    let load = |h: &str| Table::load(table.as_bytes(), Some(ops.as_bytes()), Some(h), Some(REPO));
    assert!(load(&own).is_ok());
    let why = load(&"0".repeat(64)).expect_err("another hash");
    assert!(
        why.contains("not the route table of the vetted entry's sha256"),
        "{why}"
    );
}

/// What core's read refuses, the host refuses with core's reason: the
/// table is never parsed twice.
#[test]
fn a_table_core_refuses_is_refused_with_cores_reason() {
    let (table, ops) = sample();
    let bad = table.replace("\"mapping\": 1", "\"mapping\": 2");
    let why = refused(&bad, &ops);
    assert!(why.starts_with("dist/routes.json: mapping is 1"), "{why}");
}

/// The laws' route table of write routes shared by tickets, blueprints
/// and changes, under the instance's repository, each binding the item
/// by the intent word `no`, and the port methods on them, each one write
/// with the intent `no`.
const SHARED: &str = include_str!("../../tests/fixtures/shared-write-routes.json");

/// The shared table, loaded for the laws' repository.
fn bound_table() -> Table {
    Table::load(SHARED.as_bytes(), None, None, Some(REPO)).expect("the table loads")
}

/// The method and path template of the shared table's route `op`.
fn shared_route_of(op: &str) -> (String, String) {
    let t = super::replay_tests::json(SHARED, tehas_core::call::store_failed);
    let r = t["routes"]
        .as_array()
        .expect("a list of routes")
        .iter()
        .find(|r| r["operation"] == op)
        .unwrap_or_else(|| panic!("the table routes {op}"));
    let text = |k: &str| r[k].as_str().expect("a text").to_string();
    (text("method"), text("path"))
}

/// A wire that answers every request and keeps the path of each.
struct Kept(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Wire for Kept {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(out.url.path().to_string());
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// A write the laws below ask of the port.
#[derive(Clone, Copy, Debug)]
enum Asked {
    Mark,
    Unmark,
    Note,
    Close,
    Edit,
    BlueprintComment,
    ChangeMark,
}

/// The paths that left the host when the port asks `asked` of ticket
/// `key` (blueprint or change 7 for theirs), and the adapter asks the
/// host's `http` one request of its shared route with `args`.
fn sent_by(
    asked: Asked,
    key: &tehas_ports::TicketKey,
    args: &'static [(&'static str, &'static str)],
) -> Vec<String> {
    use super::sent_tests::common::{full, shim, Kind, C};
    use tehas_ports::{BlueprintNo, ChangeNo, CloseReason, Mark, MarkerEdit, Revision, Site as _};
    let (method, path) = shared_route_of(match asked {
        Asked::Mark | Asked::ChangeMark => "issue_labels.add",
        Asked::Unmark => "issue_labels.remove",
        Asked::Note | Asked::BlueprintComment => "issues.comment",
        Asked::Close | Asked::Edit => "issues.update",
    });
    let kept = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let data = super::Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(std::sync::Arc::new(bound_table())),
        Box::new(Kept(kept.clone())),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    let kind = Kind::Rest { method, path, args };
    let (_engine, adapter) = shim(data, kind);
    let by = full();
    let seven = || BlueprintNo::new(7).expect("a number");
    match asked {
        Asked::Mark | Asked::Unmark | Asked::Note | Asked::Close | Asked::Edit => {
            let mut h = adapter.ticket_writes(&by, C).expect("the handle opens");
            let _ = match asked {
                Asked::Mark => h.mark(key, &Mark::Epic).err(),
                Asked::Unmark => h.unmark(key, &Mark::Epic).err(),
                Asked::Note => h.note(key, "body", &[]).err(),
                Asked::Close => h.close(key, &CloseReason::Done).err(),
                _ => h
                    .edit(
                        key,
                        Some("title"),
                        None,
                        &MarkerEdit::default(),
                        &Revision::new("r1"),
                    )
                    .err(),
            };
        }
        Asked::BlueprintComment => {
            let mut h = adapter.blueprint_writes(&by, C).expect("the handle opens");
            let _ = h.comment(seven(), "body", &[]);
        }
        Asked::ChangeMark => {
            let mut h = adapter.code_host_writes(&by, C).expect("the handle opens");
            let _ = h.mark_change(ChangeNo::new(7).expect("a number"), &Mark::Epic);
        }
    }
    let paths = kept.lock().unwrap_or_else(|p| p.into_inner()).clone();
    paths
}

/// Issue 7, as the adapter names it, with a label where its route asks one.
const SEVEN: &[(&str, &str)] = &[("no", "7")];
const SEVEN_LABEL: &[(&str, &str)] = &[("no", "7"), ("label", "x")];
/// Issue 8, as the adapter names it, with a label where its route asks one.
const EIGHT: &[(&str, &str)] = &[("no", "8")];
const EIGHT_LABEL: &[(&str, &str)] = &[("no", "8"), ("label", "x")];
/// No issue named by the adapter, so the host fills it from the call.
const UNNAMED: &[(&str, &str)] = &[];
const UNNAMED_LABEL: &[(&str, &str)] = &[("label", "x")];

/// The args of one write: the adapter naming issue 7, issue 8, or none.
type Args = [&'static [(&'static str, &'static str)]; 3];

/// The ticket writes of the laws below, each with its args and the path
/// issue 7's request leaves the host on.
const TICKET_WRITES: [(Asked, Args, &str); 5] = [
    (
        Asked::Mark,
        [SEVEN, EIGHT, UNNAMED],
        "/repos/acme/widgets/items/7/marks",
    ),
    (
        Asked::Unmark,
        [SEVEN_LABEL, EIGHT_LABEL, UNNAMED_LABEL],
        "/repos/acme/widgets/items/7/marks/x",
    ),
    (
        Asked::Note,
        [SEVEN, EIGHT, UNNAMED],
        "/repos/acme/widgets/items/7/notes",
    ),
    (
        Asked::Close,
        [SEVEN, EIGHT, UNNAMED],
        "/repos/acme/widgets/items/7",
    ),
    (
        Asked::Edit,
        [SEVEN, EIGHT, UNNAMED],
        "/repos/acme/widgets/items/7",
    ),
];

fn ticket(n: u64) -> tehas_ports::TicketKey {
    tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).expect("a number"))
}

/// A ticket write names its issue as the intent word `no`, so a shared
/// route that binds `no` sends a mark, an unmark, a note, a close and an
/// edit of ticket 7 to issue 7, whether the adapter names issue 7 or
/// leaves it to the host.
#[test]
fn a_ticket_write_binds_its_issue_on_a_shared_route() {
    for (asked, [seven, _, unnamed], path) in TICKET_WRITES {
        assert_eq!(sent_by(asked, &ticket(7), seven), [path], "{asked:?}");
        assert_eq!(sent_by(asked, &ticket(7), unnamed), [path], "{asked:?}");
    }
}

/// A ticket write of ticket 7 whose adapter asks issue 8 is refused at
/// the gate with nothing sent.
#[test]
fn a_ticket_write_to_another_issue_is_refused_with_nothing_sent() {
    for (asked, [_, eight, _], _) in TICKET_WRITES {
        assert_eq!(
            sent_by(asked, &ticket(7), eight),
            Vec::<String>::new(),
            "{asked:?}"
        );
    }
}

/// A blueprint comment and a change mark bind `no` as before: issue 7
/// is sent, issue 8 is refused with nothing sent.
#[test]
fn a_blueprint_comment_and_a_change_mark_bind_their_number() {
    for (asked, path) in [
        (Asked::BlueprintComment, "/repos/acme/widgets/items/7/notes"),
        (Asked::ChangeMark, "/repos/acme/widgets/items/7/marks"),
    ] {
        assert_eq!(sent_by(asked, &ticket(7), SEVEN), [path], "{asked:?}");
        assert_eq!(
            sent_by(asked, &ticket(7), EIGHT),
            Vec::<String>::new(),
            "{asked:?}"
        );
    }
}

/// A ticket key of a tracker of its own names no issue number, so it
/// gives no `no`: a route that binds `no` is left out of its call, and
/// its request is refused with nothing sent, whether the adapter names
/// an issue or leaves it to the host.
#[test]
fn a_ticket_key_of_no_number_is_refused_where_its_route_binds_no() {
    let key = tehas_ports::TicketKey::Key(tehas_ports::KeyText::new("ABC-12").expect("a key"));
    for (asked, [seven, _, unnamed], _) in TICKET_WRITES {
        for args in [seven, unnamed] {
            assert_eq!(
                sent_by(asked, &key, args),
                Vec::<String>::new(),
                "{asked:?} {args:?}"
            );
        }
    }
}

/// A rest route of `operation` sending `method` to `path`, under the
/// instance's repository: its owner written, its `{repo}` the instance's,
/// each query key of `keys` with its ty.
pub(super) fn rest(operation: &str, method: &str, path: &str, keys: &[(&str, &str)]) -> String {
    let keys: Vec<String> = keys
        .iter()
        .map(|(k, ty)| format!("[\"{k}\", \"{ty}\"]"))
        .collect();
    format!(
        "{{\"operation\": \"{operation}\", \"kind\": \"rest\", \"method\": \"{method}\", \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [{}], \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": [{{\"name\": \"repo\", \"ty\": \"text(100)\", \"source\": \"instance\"}}]}}",
        keys.join(", ")
    )
}

/// The port method the laws' rest tables route operation `op` alone to.
pub(super) fn port(op: &str) -> String {
    format!("tickets.{}", op.to_lowercase().replace('.', "_"))
}

/// A route table of `routes` on the origin `api`, each route its own port
/// method (`port`), with a write for each.
pub(super) fn rest_table(routes: &[String]) -> String {
    let methods: Vec<String> = routes
        .iter()
        .map(|r| {
            let op = super::replay_tests::json(r, tehas_core::call::store_failed)["operation"]
                .as_str()
                .expect("an operation")
                .to_string();
            format!(
                "\"{}\": {{\"credential\": \"none\", \"writes\": 1, \"operations\": [{}]}}",
                port(&op),
                quoted(&op)
            )
        })
        .collect();
    format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        methods.join(", ")
    )
}

/// The path of issue 7's comments, under the instance's repository.
pub(super) const COMMENTS: &str = "/repos/acme/{repo}/issues/7/comments";

/// The path of comment 9, under the instance's repository. The gate holds
/// every write of it but the PATCH of the edit call, so a law that tests
/// a write of its verb and not its path goes elsewhere.
pub(super) const COMMENT: &str = "/repos/acme/{repo}/issues/comments/9";

/// The path of issue 7's lock, under the instance's repository: a write
/// shape the comment rule does not hold.
pub(super) const LOCK: &str = "/repos/acme/{repo}/issues/7/lock";

/// The laws' table of rest writes and reads: a comment posted, edited and
/// put, the comments read, a comment deleted, a lock put and released,
/// and a persisted read.
pub(super) fn writes_table() -> Table {
    let routes = vec![
        rest("comments.create", "POST", COMMENTS, &[]),
        rest("comments.edit", "PATCH", COMMENT, &[]),
        rest("lock.put", "PUT", LOCK, &[]),
        rest("comments.list", "GET", COMMENTS, &[]),
        rest("comments.delete", "DELETE", COMMENT, &[]),
        rest("lock.delete", "DELETE", LOCK, &[]),
        persisted(
            "BoardOnePull",
            &[
                ("owner", "text(100)", "instance"),
                ("name", "text(100)", "instance"),
                ("number", "number", "argument"),
            ],
        ),
    ];
    let table = rest_table(&routes);
    let ops = operations_file(&[Op::of("BoardOnePull")]);
    Table::load(table.as_bytes(), Some(ops.as_bytes()), None, Some(REPO)).expect("the table loads")
}

/// The loaded route of operation `op` of table `t`.
fn route_of(t: &Table, op: &str) -> tehas_adapter_api::http::grant::Route {
    t.methods[&port(op)].routes[0].route.clone()
}

/// A rest write takes a body up to the write cap, 512 KiB: a GitHub
/// comment of 65536 characters is at most 256 KiB as UTF-8, and the JSON
/// around it fits the rest. A rest read takes none, and a persisted read
/// keeps its own cap.
#[test]
fn a_rest_write_takes_the_write_cap_and_a_read_none() {
    assert_eq!(REST_WRITE_BODY, 524_288);
    let t = writes_table();
    for op in ["comments.create", "comments.edit", "lock.put"] {
        assert_eq!(route_of(&t, op).body, Some(REST_WRITE_BODY), "{op}");
    }
    assert_eq!(route_of(&t, "comments.list").body, None);
    assert_eq!(route_of(&t, "BoardOnePull").body, Some(PERSISTED_BODY));
}

/// A rest DELETE is a write too, so it may carry a body up to the write
/// cap; one with none is sent as before.
#[test]
fn a_rest_delete_takes_the_write_cap() {
    let t = writes_table();
    assert_eq!(route_of(&t, "comments.delete").body, Some(REST_WRITE_BODY));
}

/// An origin is granted a body bounded at the largest cap of its loaded
/// routes: the write cap beside a persisted read, the persisted cap alone,
/// and no body where its routes take none.
#[test]
fn an_origin_is_granted_the_largest_cap_of_its_routes() {
    let body = |t: &Table| t.origins.iter().find(|o| o.id == "api").map(|o| o.body);
    assert_eq!(body(&writes_table()), Some(Body::Bounded(REST_WRITE_BODY)));
    assert_eq!(body(&loaded()), Some(Body::Bounded(PERSISTED_BODY)));
    let reads = rest_table(&[rest("comments.list", "GET", COMMENTS, &[])]);
    let t = Table::load(reads.as_bytes(), None, None, Some(REPO)).expect("the table loads");
    assert_eq!(body(&t), Some(Body::None));
}

/// The rest route of the account reads: of `operation`, sending `method`
/// to `path` on the origin `api`, with `vars`, each `(name, ty, source)`.
/// The located rule's two account paths are a GET to exactly
/// `/user/<account id>` and a GET to exactly `/users/<login>`; the
/// plugin's resolves give each the variable shape, and the laws give the
/// literal ones.
fn account_route(operation: &str, method: &str, path: &str, vars: &[(&str, &str, &str)]) -> String {
    let vars: Vec<String> = vars
        .iter()
        .map(|(n, ty, src)| {
            format!("{{\"name\": \"{n}\", \"ty\": \"{ty}\", \"source\": \"{src}\"}}")
        })
        .collect();
    format!(
        "{{\"operation\": \"{operation}\", \"kind\": \"rest\", \"method\": \"{method}\", \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [], \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": [{}]}}",
        vars.join(", ")
    )
}

/// A table of the account reads `routes`, each named to its port method,
/// loaded for the laws' repository: a refusal names itself.
fn account_table(routes: &[String], methods: &[(&str, &[&str])]) -> Table {
    let table = table_file(routes, methods);
    Table::load(table.as_bytes(), None, None, Some(REPO))
        .unwrap_or_else(|why| panic!("the table loads: {why}"))
}

/// The located rule admits a read of the account of a number by its
/// account id (tehas-app/tehas-factory#4889): a rest read of exactly
/// `/user/<account id>`, GET alone, the id a literal of decimal digits or
/// a single variable the adapter gives, held to its type, each shape a
/// read the gate begins.
#[test]
fn the_located_rule_admits_a_read_of_the_account_of_an_id() {
    let literal = account_route("AccountOfId", "GET", "/user/42", &[]);
    let held = account_route(
        "AccountOfIdVar",
        "GET",
        "/user/{id}",
        &[("id", "bigid", "argument")],
    );
    let t = account_table(
        &[literal, held],
        &[
            ("code-host.account_of_id", &["AccountOfId"]),
            ("code-host.account_of_id_var", &["AccountOfIdVar"]),
        ],
    );
    let routes = |m: &str| {
        t.call(m, &given(&[]))
            .expect("the method is routed")
            .routes
    };
    for (m, path) in [
        ("code-host.account_of_id", "/user/42"),
        ("code-host.account_of_id_var", "/user/{id}"),
    ] {
        let r = routes(m);
        assert_eq!(r.len(), 1, "{m}");
        let r = &r[0];
        assert_eq!(
            (r.origin.as_str(), r.method.as_str(), r.path.as_str()),
            ("api", "GET", path),
            "{m}"
        );
        assert!(
            !r.write && r.idempotent && r.body.is_none() && r.query.is_empty() && r.persisted.is_none(),
            "{m}: a read of no body"
        );
    }
    assert!(
        routes("code-host.account_of_id")[0].vars.is_empty(),
        "a literal names no variable"
    );
    assert_eq!(
        routes("code-host.account_of_id_var")[0].vars,
        vec![("id".to_string(), Var::Adapter(Type::BigId))],
        "the id of the call, held to its type"
    );
    let grant = Grant::new(t.origins.clone(), &[], &[]).expect("the grant is made");
    let mut gate = Gate::new(
        "p",
        "i",
        t.repository.as_deref(),
        grant,
        limits(),
        Unasked,
        Desk::new(limits().renew),
    );
    for m in ["code-host.account_of_id", "code-host.account_of_id_var"] {
        let call = t.call(m, &given(&[])).expect("the method is routed");
        assert_eq!(
            gate.begin(call, Instant::now() + Duration::from_secs(30), None),
            Ok(()),
            "{m}: the gate begins the read"
        );
        gate.end();
    }
}

/// The located rule admits a read of the account of a name by its login:
/// a rest read of exactly `/users/<login>`, GET alone, the login a plain
/// literal or a single variable the adapter gives, held to its type, each
/// shape a read the gate begins.
#[test]
fn the_located_rule_admits_a_read_of_the_account_of_a_login() {
    let literal = account_route("AccountOfLogin", "GET", "/users/octocat", &[]);
    let held = account_route(
        "AccountOfLoginVar",
        "GET",
        "/users/{login}",
        &[("login", "login", "argument")],
    );
    let t = account_table(
        &[literal, held],
        &[
            ("code-host.account_of_login", &["AccountOfLogin"]),
            ("code-host.account_of_login_var", &["AccountOfLoginVar"]),
        ],
    );
    let routes = |m: &str| {
        t.call(m, &given(&[]))
            .expect("the method is routed")
            .routes
    };
    for (m, path) in [
        ("code-host.account_of_login", "/users/octocat"),
        ("code-host.account_of_login_var", "/users/{login}"),
    ] {
        let r = routes(m);
        assert_eq!(r.len(), 1, "{m}");
        let r = &r[0];
        assert_eq!(
            (r.origin.as_str(), r.method.as_str(), r.path.as_str()),
            ("api", "GET", path),
            "{m}"
        );
        assert!(
            !r.write && r.idempotent && r.body.is_none() && r.query.is_empty() && r.persisted.is_none(),
            "{m}: a read of no body"
        );
    }
    assert!(
        routes("code-host.account_of_login")[0].vars.is_empty(),
        "a literal names no variable"
    );
    assert_eq!(
        routes("code-host.account_of_login_var")[0].vars,
        vec![("login".to_string(), Var::Adapter(Type::Login))],
        "the login of the call, held to its type"
    );
    let grant = Grant::new(t.origins.clone(), &[], &[]).expect("the grant is made");
    let mut gate = Gate::new(
        "p",
        "i",
        t.repository.as_deref(),
        grant,
        limits(),
        Unasked,
        Desk::new(limits().renew),
    );
    for m in ["code-host.account_of_login", "code-host.account_of_login_var"] {
        let call = t.call(m, &given(&[])).expect("the method is routed");
        assert_eq!(
            gate.begin(call, Instant::now() + Duration::from_secs(30), None),
            Ok(()),
            "{m}: the gate begins the read"
        );
        gate.end();
    }
}

/// The rule still refuses everything else with the rest branch's own
/// words: a write to either account path, anything deeper than the
/// account segment, bare `/user` and `/users`, an account spelled with a
/// percent escape or in capitals, a segment of two variables, and
/// `/repositories/1` keeps its own refusal of a repository by its id.
#[test]
fn the_located_rule_still_refuses_writes_and_depths() {
    let none: &[(&str, &str, &str)] = &[];
    let id = [("id", "bigid", "argument")];
    let login = [("login", "login", "argument")];
    let pair = [
        ("first", "text(100)", "argument"),
        ("last", "text(100)", "argument"),
    ];
    for (what, method, path, vars) in [
        ("a write of an account's id", "POST", "/user/42", none),
        ("a write of an account's login", "POST", "/users/octocat", none),
        ("a repository named past the login", "GET", "/users/x/repos/y", none),
        ("an id one segment deeper", "GET", "/user/1/x", none),
        ("a variable id one segment deeper", "GET", "/user/{id}/x", &id),
        ("a login past its segment", "GET", "/users/{login}/repos", &login),
        ("bare users", "GET", "/users", none),
        ("bare user", "GET", "/user", none),
        ("users with a trailing slash", "GET", "/users/", none),
        ("user with a trailing slash", "GET", "/user/", none),
        ("an id percent escaped", "GET", "/user/%34%32", none),
        ("a login percent escaped", "GET", "/users/%6Fctocat", none),
        ("the account of an id in capitals", "GET", "/User/42", none),
        ("the account of a login in capitals", "GET", "/USERS/octocat", none),
        ("two variables for one account", "GET", "/users/{first}{last}", &pair),
        ("a repository by its id", "GET", "/repositories/1", none),
    ] {
        let route = account_route("AccountRefused", method, path, vars);
        let table = table_file(&[route], &[]);
        let got = Table::load(table.as_bytes(), None, None, Some(REPO));
        match got {
            Ok(_) => panic!("{what}: {path} {method} loads"),
            Err(why) => assert!(
                why.contains(
                    "a rest path is under /repos/ of the instance's repository alone, each place its own word"
                ),
                "{what}: {why}"
            ),
        }
    }
}

/// The table of the credential law: one origin of `credential`, its host
/// the laws' own, and the three reads of the repository and the two
/// accounts, each method of `credential` too and of no writes.
fn credentialed_reads(credential: &str) -> Table {
    let route = |op: &str, path: &str, vars: &str| {
        format!(
            "{{\"operation\": \"{op}\", \"kind\": \"rest\", \"method\": \"GET\", \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [], \"pools\": [\"calls\"], \"credential\": \"{credential}\", \"variables\": [{vars}]}}"
        )
    };
    let routes = vec![
        route(
            "RepositoryRead",
            "/repos/acme/{repo}/issues",
            "{\"name\": \"repo\", \"ty\": \"text(100)\", \"source\": \"instance\"}",
        ),
        route(
            "AccountOfId",
            "/user/{id}",
            "{\"name\": \"id\", \"ty\": \"bigid\", \"source\": \"argument\"}",
        ),
        route(
            "AccountOfLogin",
            "/users/{login}",
            "{\"name\": \"login\", \"ty\": \"login\", \"source\": \"argument\"}",
        ),
    ];
    let methods = [
        ("code-host.repository_read", "RepositoryRead"),
        ("code-host.account_of_id", "AccountOfId"),
        ("code-host.account_of_login", "AccountOfLogin"),
    ]
    .map(|(m, op)| {
        format!("\"{m}\": {{\"credential\": \"{credential}\", \"writes\": 0, \"operations\": [\"{op}\"]}}")
    });
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"{credential}\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        methods.join(", ")
    );
    Table::load(table.as_bytes(), None, None, Some(REPO))
        .unwrap_or_else(|why| panic!("the table loads: {why}"))
}

/// What the credential gate does: the first hop to a credentialed origin
/// carries the call's credential, and a credential the call cannot have
/// holds the request unsent and answers `unavailable` with nothing sent.
/// The two account reads stand under that gate exactly as the repository
/// read does: the same refusal of a host that holds no token, and the
/// same three requests on an origin that carries no credential.
#[test]
fn the_credential_gate_holds_the_account_read_unsent_as_it_holds_a_repository_read() {
    use super::loaded_tests::{data, Seen};
    use super::{now_secs, Data};
    use tehas_adapter_api::bindings::tehas::adapter::{http as wh, outcome as w};
    use tehas_ports::At;
    let ask = |method: &str, path: &str, args: &[(&str, &str)]| wh::Outbound {
        origin: "api".to_string(),
        method: method.to_string(),
        path: path.to_string(),
        args: args
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    };
    let no = given(&[]);
    let ask_under = |d: &mut Data, method: &str, req: wh::Outbound| {
        d.enter(
            Some((method, &no as &dyn Fn(&str) -> Option<Vec<String>>)),
            At::new(now_secs() + 30),
        );
        wh::Host::request(d, req)
    };
    let refused = Err(wh::Error::Unavailable(w::Sent::No));
    let seen = Seen::default();
    let mut d = data(Some(credentialed_reads("factory")), &seen);
    let repo = ask_under(
        &mut d,
        "code-host.repository_read",
        ask("GET", "/repos/acme/{repo}/issues", &[]),
    );
    let by_id = ask_under(
        &mut d,
        "code-host.account_of_id",
        ask("GET", "/user/{id}", &[("id", "42")]),
    );
    let by_login = ask_under(
        &mut d,
        "code-host.account_of_login",
        ask("GET", "/users/{login}", &[("login", "octocat")]),
    );
    assert_eq!(
        repo, refused,
        "the repository read is held by a credential the host cannot have"
    );
    assert_eq!(
        by_id, refused,
        "the account of an id answers as the refused repository read"
    );
    assert_eq!(
        by_login, refused,
        "the account of a login answers as the refused repository read"
    );
    assert!(seen.all().is_empty(), "nothing left the host");
    let seen = Seen::default();
    let mut d = data(Some(credentialed_reads("none")), &seen);
    for (method, req) in [
        ("code-host.repository_read", ask("GET", "/repos/acme/{repo}/issues", &[])),
        ("code-host.account_of_id", ask("GET", "/user/{id}", &[("id", "42")])),
        (
            "code-host.account_of_login",
            ask("GET", "/users/{login}", &[("login", "octocat")]),
        ),
    ] {
        let got = ask_under(&mut d, method, req);
        assert!(got.is_ok(), "{method}: the read of no credential sends: {got:?}");
    }
    let paths: Vec<String> = seen.all().into_iter().map(|(url, _)| url).collect();
    assert_eq!(
        paths,
        [
            "https://api.example.com/repos/acme/widgets/issues",
            "https://api.example.com/user/42",
            "https://api.example.com/users/octocat",
        ],
        "each read leaves the host on its own path"
    );
}
