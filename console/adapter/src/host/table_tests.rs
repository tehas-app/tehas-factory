//! The route table the host loads (tehas-app/tehas-factory#4569): each
//! port method's call the gate begins, made from core's read of the
//! installed adapter's `dist/routes.json` and `dist/operations.json`,
//! fit inside the reach and held to the documents of the vetted entry.
//! The entry is the one source of every word beside the files: the
//! documents by their held sha256, the origins the gate is granted, and
//! the reach the table fits and the gate judges. A table the entry's
//! reach does not hold, or that breaks one of the load laws, is refused
//! when it is loaded, never at a call.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tehas_adapter_api::http::grant::{Body, Call, Grant, Kind, Operation, Type, Var};
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::lend::Desk;
use tehas_core::plugin::dist::operations;
use tehas_core::plugin::vetted;

use super::{limits, FromEntry, Table, PERSISTED_BODY, REST_WRITE_BODY};

/// The repository of the laws' instance.
pub(super) const REPO: &str = "acme/widgets";

/// The path the laws' persisted routes send to.
pub(super) const ENDPOINT: &str = super::sent_tests::common::GRAPHQL;

/// The host's own word of the instance's repository, as the laws'
/// provider root binds it.
const OWNER: &str = "owner";
const REPO_WORD: &str = "repo";

/// A persisted read route of the table's schema, its operation, path and
/// variables to fill.
const ROUTE: &str = include_str!("../../tests/fixtures/persisted-route.json");

/// The laws' list of persisted documents: each operation of the corpus
/// the first provider ships, with its text and its sha256. The laws give
/// it to their entry as the documents it holds; the plugin's own list
/// beside a table is a copy a law may edit, and the entry's is the one
/// the load reads.
const LAWS_OPS: &[u8] = include_bytes!("../../tests/fixtures/laws-operations.json");

/// The path and document shapes the table's laws write into their tables
/// and reaches: one list keyed by name, beside the table files the host
/// loads. The instance's words stand as `{%OWNER%}` and `{%REPO%}` until
/// a read fills them; the holes a caller fills stand as `{%VARS%}`,
/// `{%SOURCE%}`, `{%METHOD%}` and `{%WRITES%}`.
const LAWS_PATHS: &str = include_str!("../../tests/fixtures/laws-paths.json");

/// The laws' shape named `key`, the instance's words filled in.
pub(super) fn laws_doc(key: &str) -> String {
    static SHAPES: OnceLock<serde_json::Value> = OnceLock::new();
    let shapes =
        SHAPES.get_or_init(|| serde_json::from_str(LAWS_PATHS).expect("the laws' shapes are JSON"));
    shapes[key]
        .as_str()
        .expect("the laws' shapes name the key")
        .replace("{%OWNER%}", OWNER)
        .replace("{%REPO%}", REPO_WORD)
}

/// One plain word of the laws' shapes, unfilled: the laws hold it as
/// their own text, not the instance's.
pub(super) fn laws_word(key: &str) -> &'static str {
    static SHAPES: OnceLock<serde_json::Value> = OnceLock::new();
    let shapes =
        SHAPES.get_or_init(|| serde_json::from_str(LAWS_PATHS).expect("the laws' shapes are JSON"));
    shapes[key].as_str().expect("the laws' shapes name the key")
}

/// Every operation of the laws' list, by the sha256 the list gives it:
/// the documents a law's vetted entry holds.
pub(super) fn all_ops() -> BTreeMap<String, String> {
    operations::read(LAWS_OPS)
        .expect("the laws' list reads")
        .operations
        .into_iter()
        .map(|o| (o.name, o.sha256))
        .collect()
}

/// The list's text and sha256 of operation `name`.
pub(super) fn held(name: &str) -> (String, String) {
    let list = operations::read(LAWS_OPS).expect("the laws' list reads");
    let o = list
        .operations
        .into_iter()
        .find(|o| o.name == name)
        .unwrap_or_else(|| panic!("the laws' list names {name}"));
    (o.text, o.sha256)
}

/// The origins a law's vetted entry grants: the laws' one origin, at
/// the host's example address, flagged for credentials so a table may
/// carry one (H12 holds the table's origins to these).
pub(super) fn laws_origins() -> Vec<vetted::Origin> {
    vec![vetted::Origin {
        id: "api".to_string(),
        host: "api.example.com".to_string(),
        credential: true,
    }]
}

/// The search rule the laws' entry holds for the origin: the words the
/// documents' searches qualify by. `Operation::new` judges every
/// operation's search against the entry's rule, so the laws load their
/// tables on this one.
pub(super) fn corpus_search() -> tehas_ports::Search {
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    tehas_ports::Search {
        scope: "repo".to_string(),
        plain: words(&["is", "label", "sort", "in", "state", "no"]),
        dated: words(&["closed", "created", "updated"]),
        refused: vec![],
        field: Some("search".to_string()),
        argument: Some("query".to_string()),
        key: Some("q".to_string()),
        order: Some(
            [
                ("sort".to_string(), words(&["created", "updated"])),
                ("order".to_string(), words(&["asc", "desc"])),
            ]
            .into_iter()
            .collect(),
        ),
    }
}

/// The comment path of the laws, under their root, its id the component
/// gives: the authored shape the edit writes back.
pub(super) fn comment_path() -> String {
    laws_doc("comment")
}

/// The laws' provider: the reach their entry holds for the origin their
/// tables ask. It is data of the laws, a first provider's own shape
/// written out: one root naming the instance's repository, the document
/// at its path, the search rule, the authored comment, and the rows and
/// chosen writes the laws' tables ask. `credential` is the class every
/// exact row serves, as the credential laws need it of their routes.
pub(super) fn provider(credential: tehas_ports::Class) -> tehas_ports::Reach {
    let var = |ty: &str, source: tehas_ports::Source| tehas_ports::Var {
        ty: ty.to_string(),
        source,
        after: None,
    };
    let keys = |list: &[(&str, &str)]| {
        list.iter()
            .map(|(k, ty)| (k.to_string(), ty.to_string()))
            .collect::<BTreeMap<_, _>>()
    };
    tehas_ports::Reach {
        roots: vec![tehas_ports::Root {
            origin: "api".to_string(),
            path: laws_doc("root"),
            barred: vec!["repos".to_string(), "networks".to_string()],
        }],
        locators: vec!["nameWithOwner".to_string()],
        exact: vec![
            tehas_ports::Exact {
                origin: "api".to_string(),
                method: "GET".to_string(),
                path: laws_doc("account_of_id"),
                vars: [("id".to_string(), var("bigid", tehas_ports::Source::Adapter))]
                    .into_iter()
                    .collect(),
                keys: keys(&[]),
                body: None,
                credential,
                search: None,
                methods: vec![
                    "code-host.account_of_id".to_string(),
                    "code-host.account_of_id_var".to_string(),
                ],
                at: None,
                answer: None,
                app: None,
                grants: None,
                needs: None,
                pages: None,
                form: None,
            },
            tehas_ports::Exact {
                origin: "api".to_string(),
                method: "GET".to_string(),
                path: laws_doc("account_of_who"),
                vars: [(
                    "who".to_string(),
                    var("login", tehas_ports::Source::Adapter),
                )]
                .into_iter()
                .collect(),
                keys: keys(&[]),
                body: None,
                credential,
                search: None,
                methods: vec![
                    "code-host.account_of_login".to_string(),
                    "code-host.account_of_login_var".to_string(),
                ],
                at: None,
                answer: None,
                app: None,
                grants: None,
                needs: None,
                pages: None,
                form: None,
            },
            tehas_ports::Exact {
                origin: "api".to_string(),
                method: "GET".to_string(),
                path: "/search/issues".to_string(),
                vars: BTreeMap::new(),
                keys: keys(&[
                    ("q", "text(256)"),
                    ("sort", "text(8)"),
                    ("order", "text(4)"),
                    ("per_page", "number"),
                    ("page", "number"),
                ]),
                body: None,
                credential,
                search: Some(true),
                methods: vec!["code-host.delta".to_string()],
                at: None,
                answer: None,
                app: None,
                grants: None,
                needs: None,
                pages: None,
                form: None,
            },
        ],
        chosen: vec![
            tehas_ports::Chosen {
                method: "PATCH".to_string(),
                path: comment_path(),
                carried: None,
            },
            tehas_ports::Chosen {
                method: "DELETE".to_string(),
                path: comment_path(),
                carried: None,
            },
            tehas_ports::Chosen {
                method: "DELETE".to_string(),
                path: laws_doc("unmark"),
                carried: None,
            },
        ],
        persisted: Some(tehas_ports::Persisted {
            origin: "api".to_string(),
            path: ENDPOINT.to_string(),
        }),
        search: Some(corpus_search()),
        authored: Some(tehas_ports::Authored {
            path: comment_path(),
            write: "PATCH".to_string(),
            id: vec!["id".to_string()],
            author: vec!["user".to_string(), "id".to_string()],
            kind: Some(vec!["user".to_string(), "type".to_string()]),
            own: Some("Bot".to_string()),
        }),
        answers: Some(super::shipped_answers()),
        headers: Default::default(),
    }
}

/// The reach the laws' entry holds.
pub(super) fn corpus_reach() -> tehas_ports::Reach {
    provider(tehas_ports::Class::None)
}

/// The reach of the changes laws' entry: the provider's, whose search
/// order the delta page asks: its `sort` of the update time, its `order`
/// oldest or newest first.
pub(super) fn changes_reach() -> tehas_ports::Reach {
    provider(tehas_ports::Class::None)
}

/// The table of `table` and `ops`, loaded against an entry holding
/// `reach` for the instance whose repository is `repository`.
pub(super) fn load(
    table: &str,
    ops: Option<&str>,
    reach: &tehas_ports::Reach,
    repository: Option<&str>,
) -> Result<Table, String> {
    let documents = all_ops();
    let origins = laws_origins();
    load_at(
        table,
        ops.map(str::as_bytes),
        &documents,
        &origins,
        reach,
        repository,
    )
}

/// As [`load`], on an entry of the caller's own documents and origins.
pub(super) fn load_at(
    table: &str,
    ops: Option<&[u8]>,
    documents: &BTreeMap<String, String>,
    origins: &[vetted::Origin],
    reach: &tehas_ports::Reach,
    repository: Option<&str>,
) -> Result<Table, String> {
    let entry = FromEntry {
        documents,
        origins,
        reach,
    };
    Table::load(table.as_bytes(), ops, &entry, repository)
}

/// As [`load`], expecting the table.
pub(super) fn loaded_with(table: &str, ops: Option<&str>, reach: &tehas_ports::Reach) -> Table {
    load(table, ops, reach, Some(REPO)).unwrap_or_else(|why| panic!("the table is refused: {why}"))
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
    /// The laws' list's own operation `name`, as a plugin carries it.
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
    format!("{{\"corpus\": 2, \"operations\": [{}]}}", each.join(", "))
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
    loaded_with(&table, Some(&ops), &corpus_reach())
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
    match load(table, Some(ops), &corpus_reach(), Some(REPO)) {
        Ok(_) => panic!("the table loads:\n{table}\n{ops}"),
        Err(why) => why,
    }
}

/// A wire that is never asked, nor answered within time: the laws
/// below begin calls and send none.
struct Unasked;

impl Wire for Unasked {
    fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
        panic!("a law that begins a call sent a request")
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The gate, granted the table's origins and the entry's reach, begins
/// the call `call`: the load only takes a table the gate begins whole.
fn begins_whole(t: &Table, call: Call) {
    let grant = Grant::with_reach(
        t.origins.clone(),
        &[],
        &[],
        t.reach.clone().expect("the reach"),
    )
    .expect("the grant is made");
    let mut gate = Gate::new(
        "p",
        "i",
        t.repository.as_deref(),
        grant,
        limits(),
        Unasked,
        Desk::new(limits().renew),
    );
    assert_eq!(
        gate.begin(call, Instant::now() + Duration::from_secs(30), None),
        Ok(()),
        "the gate begins its call"
    );
    gate.end();
}

/// Every operation of the plugin's `dist/operations.json` is sent by a
/// route of a port method's call, and the gate, granted the table's
/// origins and the entry's reach, begins that call.
#[test]
fn every_operation_of_the_plugins_list_reaches_a_route_the_gate_begins() {
    let (_, ops) = sample();
    let listed = operations::read(ops.as_bytes()).expect("the list reads");
    let t = loaded();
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
        begins_whole(&t, calls[0].clone());
    }
}

/// The operation the gate would make of the laws' own text and the sha256
/// their entry holds for its name.
fn persisted_of(name: &str) -> Operation {
    let (text, sha256) = held(name);
    Operation::new(name, Kind::Query, &sha256, &text, &corpus_search()).expect("the laws' own text")
}

/// Each persisted operation is the gate's, of the entry's sha256: the
/// route sends that text, with the body cap of a persisted operation, to
/// the path the reach gives its document.
#[test]
fn a_persisted_route_sends_the_entrys_operation_under_the_persisted_cap() {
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
    assert!(loaded().persists("api", "POST", ENDPOINT));
    assert!(
        !loaded().persists("api", "POST", &laws_doc("persisted_probe")),
        "a path not ending on the document's word is not the document"
    );
    assert!(
        !loaded().persists("api", "GET", ENDPOINT),
        "the document is asked by POST alone"
    );
    // The reader the load answers persistence by is raw: an escaped
    // spelling of the word is no spelling of it, whatever a decoded
    // reading of the same table made of it at load.
    assert!(
        !loaded().persists("api", "POST", "/%67raphql"),
        "the raw reader knows the document word by its plain spelling alone"
    );
}

/// The load answers persistence and the gate binds the request by the
/// path's RAW spelling (`Table::persists` reads its last segment with no
/// decoding), while the fit read it as a server would, decoded whole: a
/// table that spelled the document word escaped, or with a trailing
/// slash, or on a dot word, fitted under the decoded reading and went
/// out under the raw one, and the identity walk that cuts or holds a
/// persisted answer naming another repository found no persisted request
/// at all (tehas-app/tehas-factory#5173, the desk's finding). The fit
/// therefore holds the persisted route's last segment plain, and these
/// spellings never load; the plain word stands in any case.
#[test]
fn a_persisted_route_of_no_plain_final_segment_is_refused_at_load() {
    let (table, ops) = sample();
    let from = format!("\"path\": \"{ENDPOINT}\"");
    assert_eq!(
        table.matches(&from).count(),
        4,
        "the laws' table spells the document path on its four persisted routes"
    );
    let at = |spelling: &str| table.replace(&from, &format!("\"path\": \"{spelling}\""));
    for spelling in [
        "/%67raphql",
        "/%47RAPHQL",
        "/graphql/",
        "/graphql//",
        "/graphql/.",
        "/graphql/%2E",
    ] {
        let t = at(spelling);
        let why = load(&t, Some(&ops), &corpus_reach(), Some(REPO))
            .err()
            .unwrap_or_else(|| panic!("{spelling}: the table loaded"));
        assert!(
            why.contains("ends on the document word plain"),
            "{spelling}: {why}"
        );
    }
    // The plain word stands in any case: only an escape, an empty or a
    // dot in the last segment asks the refusal.
    for spelling in [ENDPOINT, "/GraphQL", "/GRAPHQL"] {
        let t = at(spelling);
        load(&t, Some(&ops), &corpus_reach(), Some(REPO))
            .unwrap_or_else(|why| panic!("{spelling}: the plain table refused: {why}"));
    }
}

/// The plugin's own sha256 is never taken: its file may write any, and
/// the entry's text loads all the same.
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
    let t = load(
        &table,
        Some(&operations_file(&ops)),
        &corpus_reach(),
        Some(REPO),
    );
    assert!(t.is_ok(), "{:?}", t.err());
}

/// A text whose sha256 is not the one the entry gives its name is refused
/// when the table is loaded, even where the plugin wrote that text's own
/// sha256 beside it.
#[test]
fn a_text_whose_sha256_is_not_the_entrys_one_is_refused_at_load() {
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

/// A table whose operation text differs from the entry's text by one byte
/// is refused when it is loaded.
#[test]
fn a_text_one_byte_off_the_entrys_text_is_refused_at_load() {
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

/// A table that names an operation the entry does not name is refused
/// when it is loaded, whatever text and sha256 the plugin gives it.
#[test]
fn an_operation_the_entry_does_not_name_is_refused_at_load() {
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
        why.contains("RepositoryOwn: an operation the vetted entry does not name"),
        "{why}"
    );
}

/// A persisted operation whose search the entry's rule cannot judge does
/// not load: an entry of no search rule loads no operation, and a rule
/// that judges no search of the entry is refused beside its own name.
#[test]
fn an_operation_of_no_or_refusing_search_rule_is_refused_at_load() {
    let (table, ops) = sample();
    let no_rule = tehas_ports::Reach {
        search: None,
        ..corpus_reach()
    };
    let why = load(&table, Some(&ops), &no_rule, Some(REPO)).expect_err("no search rule");
    assert!(
        why.contains("BoardOnePull: the vetted entry declares no search rule"),
        "{why}"
    );
    let no_search = tehas_ports::Reach {
        search: Some(tehas_ports::Search {
            field: None,
            ..corpus_search()
        }),
        ..corpus_reach()
    };
    let why =
        load(&table, Some(&ops), &no_search, Some(REPO)).expect_err("a rule that judges no search");
    assert!(
        why.contains("BoardOnePull: a search whose query is not one variable"),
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
        let route = laws_doc("items_get").replace("{%VARS%}", vars);
        table_file(&[route], &[("tickets.item", &["items.get"])])
    };
    let owner = "{\"name\": \"owner\", \"ty\": \"text(100)\", \"source\": \"instance\"}";
    let repo = "{\"name\": \"repo\", \"ty\": \"text(100)\", \"source\": \"instance\"}";
    let item = "{\"name\": \"item\", \"ty\": \"number\", \"source\": \"adapter\"}";
    let other = "{\"name\": \"other\", \"ty\": \"number\", \"source\": \"adapter\"}";
    let no_ops = |t: &str| load(t, None, &corpus_reach(), Some(REPO));
    assert!(no_ops(&rest(&format!("{owner}, {repo}, {item}"))).is_ok());
    let why =
        no_ops(&rest(&format!("{owner}, {repo}"))).expect_err("the path's item has no source");
    assert!(why.contains("item has no source"), "{why}");
    let why = no_ops(&rest(&format!("{owner}, {repo}, {item}, {other}")))
        .expect_err("other is no variable");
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

/// The words rows turn each word of the call into the site's word, by the
/// row and in the table's order, and a word no row names leaves the route
/// out of the call, as a value the call does not give does. A variable of
/// no rows fills verbatim, as it always did; a null needs no row.
#[test]
fn the_words_rows_turn_the_call_s_words_into_the_site_s() {
    let s = |v: &str| v.to_string();
    let list = |rows: &str| {
        format!(
            r#"{{"name": "types", "ty": "list(text(32))", "source": "argument"{}}}"#,
            rows
        )
    };
    let history_table = |types: &str, cursor: &str| {
        let route = persisted(
            "IssueEvents",
            &[
                ("owner", "text(255)", "instance"),
                ("name", "text(255)", "instance"),
                ("number", "number", "argument"),
                ("cursor", "text(255)?", "argument"),
                ("types", "list(text(32))", "argument"),
            ],
        )
        .replace(
            r#"{"name": "types", "ty": "list(text(32))", "source": "argument"}"#,
            &list(types),
        )
        .replace(
            r#"{"name": "cursor", "ty": "text(255)?", "source": "argument"}"#,
            &format!(
                r#"{{"name": "cursor", "ty": "text(255)?", "source": "argument"{}}}"#,
                cursor
            ),
        );
        let table = table_file(&[route], &[("tickets.history", &["IssueEvents"])]);
        let ops = operations_file(&[Op::of("IssueEvents")]);
        load(&table, Some(&ops), &corpus_reach(), Some(REPO)).expect("the table loads")
    };
    // The table's order is the order asked of it, whatever the call's.
    let rows = r#", "words": [
        {"kind": "targeted", "word": "MILESTONED_EVENT"},
        {"kind": "marked", "word": "LABELED_EVENT"},
        {"kind": "unmarked", "word": "UNLABELED_EVENT"},
        {"kind": "targeted", "word": "DEMILESTONED_EVENT"},
        {"kind": "closed", "word": "CLOSED_EVENT"}
    ]"#;
    let turned = history_table(rows, "");
    let types_of = |t: &Table, args: &[(&str, &[&str])]| {
        let call = t
            .call("tickets.history", &given(args))
            .expect("the method is routed");
        assert_eq!(call.routes.len(), 1, "the route is in the call");
        call.routes[0]
            .vars
            .iter()
            .find(|(n, _)| n == "types")
            .map(|(_, v)| v.clone())
    };
    let no = ("number", &["7"][..]);
    assert_eq!(
        types_of(&turned, &[no, ("types", &["closed", "marked", "targeted"])]),
        Some(Var::Arguments(
            Type::Text(32),
            [
                "MILESTONED_EVENT",
                "LABELED_EVENT",
                "DEMILESTONED_EVENT",
                "CLOSED_EVENT"
            ]
            .map(s)
            .to_vec()
        )),
        "each word turned by its row, the rows in the table's order"
    );
    let call = turned
        .call(
            "tickets.history",
            &given(&[no, ("types", &["closed", "priority"])]),
        )
        .expect("the method is routed");
    assert!(
        call.routes.is_empty(),
        "a word no row names leaves the route out of the call"
    );
    let verbatim = history_table("", "");
    assert_eq!(
        types_of(&verbatim, &[no, ("types", &["closed", "targeted"])]),
        Some(Var::Arguments(
            Type::Text(32),
            ["closed", "targeted"].map(s).to_vec()
        )),
        "a variable of no rows fills verbatim"
    );
    // A word the call fills alone turns too, and its null asks no row.
    let scalar = history_table(
        "",
        r#", "words": [{"kind": "closed", "word": "SINCE_CLOSED"}]"#,
    );
    let cursor_of = |t: &Table, args: &[(&str, &[&str])]| {
        let call = t
            .call("tickets.history", &given(args))
            .expect("the method is routed");
        assert_eq!(call.routes.len(), 1, "the route is in the call");
        call.routes[0]
            .vars
            .iter()
            .find(|(n, _)| n == "cursor")
            .map(|(_, v)| v.clone())
    };
    let types = ("types", &["marked"][..]);
    assert_eq!(
        cursor_of(&scalar, &[no, types, ("cursor", &["closed"])]),
        Some(Var::Argument(Type::Text(255), Some(s("SINCE_CLOSED")))),
        "the one word turned by its row"
    );
    assert_eq!(
        cursor_of(&scalar, &[no, types]),
        Some(Var::Argument(Type::Text(255), None)),
        "the null needs no row"
    );
    let call = scalar
        .call(
            "tickets.history",
            &given(&[no, types, ("cursor", &["reopened"])]),
        )
        .expect("the method is routed");
    assert!(
        call.routes.is_empty(),
        "the one word no row names leaves the route out too"
    );
}

/// A happened kind the caller's words law does not spell is refused at
/// the fill, fail closed: the loader admits a priority row, but it turns
/// no call, and neither does the empty word a newer kind of the ports
/// answers. The unknown, which a ticket's move comes as, turns by its own
/// row, and is refused where the table has none.
#[test]
fn the_fill_refuses_a_happened_kind_the_words_law_does_not_spell() {
    let s = |v: &str| v.to_string();
    let history_table = |rows: &str| {
        let route = persisted(
            "IssueEvents",
            &[
                ("owner", "text(255)", "instance"),
                ("name", "text(255)", "instance"),
                ("number", "number", "argument"),
                ("cursor", "text(255)?", "argument"),
                ("types", "list(text(32))", "argument"),
            ],
        )
        .replace(
            r#"{"name": "types", "ty": "list(text(32))", "source": "argument"}"#,
            &format!(
                r#"{{"name": "types", "ty": "list(text(32))", "source": "argument", "words": {rows}}}"#,
            ),
        );
        let table = table_file(&[route], &[("tickets.history", &["IssueEvents"])]);
        let ops = operations_file(&[Op::of("IssueEvents")]);
        load(&table, Some(&ops), &corpus_reach(), Some(REPO)).expect("the table loads")
    };
    let t = history_table(
        r#"[{"kind": "closed", "word": "CLOSED_EVENT"},
            {"kind": "unknown", "word": "GHOST_EVENT"},
            {"kind": "priority", "word": "PRIORITY_EVENT"}]"#,
    );
    let types_of = |t: &Table, types: &[&str]| {
        t.call(
            "tickets.history",
            &given(&[("number", &["7"]), ("types", types)]),
        )
        .expect("the method is routed")
        .routes
        .first()
        .and_then(|r| {
            r.vars
                .iter()
                .find(|(n, _)| n == "types")
                .map(|(_, v)| v.clone())
        })
    };
    assert_eq!(
        types_of(&t, &["unknown"]),
        Some(Var::Arguments(Type::Text(32), vec![s("GHOST_EVENT")])),
        "the unknown turns by its row"
    );
    let older = history_table(r#"[{"kind": "closed", "word": "CLOSED_EVENT"}]"#);
    assert_eq!(
        types_of(&older, &["closed", "unknown"]),
        None,
        "a table with no row for it leaves the route out"
    );
    assert_eq!(
        types_of(&t, &[""]),
        None,
        "a newer kind's word turns no call"
    );
    assert_eq!(
        types_of(&t, &["closed", "priority"]),
        None,
        "a row of the priority's word turns no call either"
    );
    assert_eq!(
        types_of(&t, &["closed"]),
        Some(Var::Arguments(Type::Text(32), vec![s("CLOSED_EVENT")])),
        "a spelled kind of a row still turns as before"
    );
}

/// The contract lists the kind words of a variable's ty once, in the
/// sentence that opens "A variable's `ty` is one of"
/// (host/docs/contract.md). This law takes the words out of that very
/// sentence, so a word the contract lists must be known by all three
/// houses or the law is red: the reader of the table, the gate's type of
/// the word, and the reach's check of the kind. `filename` had reached
/// the contract, the schemas and the ports while the reader and the gate
/// had not learned it, and the vet of a plugin rode red on the gap the
/// law would have caught (tehas-app/tehas-factory#5600). The four words
/// `word`, `client`, `code` and `link` are the named exceptions of the
/// gate: the gate reads them from the table and the host fills them,
/// so no kind check of the gate answers for them.
#[test]
fn the_reader_the_gate_and_the_reach_know_every_kind_word_of_the_contract() {
    // The contract's own list: the backticked plain words of its one
    // sentence, the shapes among them kept (`text(max)`), the punctuation
    // and the file names inside its rule leaves dropped.
    let contract = include_str!("../../../../host/docs/contract.md");
    let opens = "A variable's `ty` is one of ";
    let from = contract
        .find(opens)
        .expect("the contract names its one list of kind words")
        + opens.len();
    let body = &contract[from..];
    let closed = body
        .find("and `list(ty)`")
        .expect("the one sentence closes upon the lists of them");
    let mut words: Vec<&str> = Vec::new();
    for word in body[..closed].split('`').skip(1).step_by(2) {
        let plain = !word.is_empty()
            && word.bytes().any(|b| b.is_ascii_lowercase())
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'_' || b == b'(' || b == b')');
        if plain && !words.contains(&word) {
            words.push(word);
        }
    }
    assert!(
        words.contains(&"filename"),
        "the contract still lists the filename kind: {words:?}"
    );
    // The reader's leg, through the door the host and the vetting tool
    // share: one table on the laws' operation, the word worn by the
    // variable the gate reads it from (the instance's variables are of
    // the instance, the rest of the call).
    let read = |name: &str, word: &str| {
        let owner = if name == "owner" { word } else { "text(100)" };
        let number = if name == "number" { word } else { "number" };
        let route = persisted(
            "BoardOnePull",
            &[
                ("owner", owner, "instance"),
                ("name", "text(100)", "instance"),
                ("number", number, "argument"),
            ],
        );
        let table = table_file(&[route], &[("board.open_change", &["BoardOnePull"])]);
        let ops = operations_file(&[Op::of("BoardOnePull")]);
        tehas_core::plugin::dist::read_adapter(table.as_bytes(), Some(ops.as_bytes()), None)
    };
    // The words, in the contracts own order, each with one value its
    // kind takes. A new word the contract lists without a value of its
    // kind here is red at the panic, not red in the vet.
    let good = |word: &str| match word {
        "number" => "7",
        "bigid" => "42",
        "sha" => "0123456789abcdef0123456789abcdef01234567",
        "ref" => "main",
        "tag" => "v1.0.0",
        "filename" => "Cargo.lock",
        "label" => "kind:bug",
        "login" => "octo-cat",
        "datetime" => "2026-12-19T08:00:00Z",
        "bool" => "true",
        "cursor" => "abc-123",
        "text(max)" => "abcd",
        _ => panic!("the law knows no value of the listed kind {word}"),
    };
    let named = ["word", "client", "code", "link"];
    let mut exceptions = Vec::new();
    for word in &words {
        if named.contains(word) {
            exceptions.push(*word);
            // A credential word stands on the instance, which the gate
            // reads from the table without a kind check.
            let on = "owner";
            assert!(read(on, word).is_ok(), "the reader refuses {word}");
            assert!(
                super::typed(word).is_err(),
                "{word} is the gate's named exception, read from the table"
            );
            let holds = match *word {
                "word" => Some("acme"),
                "client" => Some("Iv1.abc123"),
                "code" => Some("abc123"),
                "link" => Some("https://example.com/a"),
                _ => None,
            };
            if let Some(value) = holds {
                assert!(
                    tehas_ports::reach::kind_holds_value(word, value),
                    "the reach refuses a {word} of {value:?}"
                );
            }
            continue;
        }
        // The bounded text is one word of the list and any bound of it
        // is the same kind; one bound stands for it at the gate.
        let gate = if word.starts_with("text(") {
            "text(4)"
        } else {
            word
        };
        assert!(read("number", gate).is_ok(), "the reader refuses {word}");
        let (_, null, list) = super::typed(gate)
            .unwrap_or_else(|why| panic!("the gate has no type of the listed kind {word}: {why}"));
        assert!(!null && !list, "{word} is the bare word");
        let value = good(word);
        assert!(
            tehas_ports::reach::kind_ok(gate, value),
            "the reach refuses a {word} of {value:?}"
        );
    }
    // The named exceptions are the four and no other: were the contract
    // to hand the gate a fifth word this law would carry it among the
    // typed, and the gates refusal would end the law red.
    assert_eq!(
        exceptions.len(),
        named.len(),
        "the gate's exceptions: {exceptions:?}"
    );
    for word in named {
        assert!(exceptions.contains(&word), "{word} is not named");
    }
}

/// The two manifest pages speak their variable kind in one pattern of
/// words and one sentence beside it: this walks the page and gathers the
/// alternation of that pattern and the sentence, the two the law reads.
fn hunt_kind_page(text: &str, kinds: &mut Vec<String>, sentence: &mut String) {
    let doc: serde_json::Value = serde_json::from_str(text).expect("a manifest page reads as JSON");
    let mut todo = vec![&doc];
    while let Some(value) = todo.pop() {
        match value {
            serde_json::Value::Object(map) => todo.extend(map.values()),
            serde_json::Value::Array(list) => todo.extend(list.iter()),
            serde_json::Value::String(s) => {
                if s.starts_with("^(") && s.contains("|number|") && s.contains("|text|") {
                    let inner = s[2..]
                        .split(")(")
                        .next()
                        .expect("the alternation closes upon its bound");
                    for w in inner.split('|').filter(|w| !w.is_empty()) {
                        if !kinds.contains(&w.to_string()) {
                            kinds.push(w.to_string());
                        }
                    }
                }
                if s.starts_with("The kind, one of the contract words") {
                    *sentence = s.clone();
                }
            }
            _ => {}
        }
    }
}

/// The same kind words of a variable stand in six places: the contract
/// sentence, the variable type of the adapter routes page, the variable
/// kind of the two manifest pages, the tables reader and the reach list
/// of the kinds the host knows. This law reads the five pages at their
/// own words and asks the two doors, so no word stands in one list alone
/// (the gap of tehas-app/tehas-factory#5600, the sibling law above). The
/// scope word is the one the two manifest pages and the reach hold for
/// the rows of the credential ports, and the law names it, the only word
/// it names; a word entering or leaving one place alone ends this red.
#[test]
fn the_contract_the_three_pages_the_reader_and_the_reach_name_the_same_kind_words() {
    // The contract own list, as the sibling takes it, the bound of the
    // text word aside.
    let contract = include_str!("../../../../host/docs/contract.md");
    let opens = "A variable's `ty` is one of ";
    let from = contract
        .find(opens)
        .expect("the contract names its one list of kind words")
        + opens.len();
    let body = &contract[from..];
    let closed = body
        .find("and `list(ty)`")
        .expect("the one sentence closes upon the lists of them");
    let mut words: Vec<String> = Vec::new();
    for word in body[..closed].split('`').skip(1).step_by(2) {
        let plain = !word.is_empty()
            && word.bytes().any(|b| b.is_ascii_lowercase())
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'_' || b == b'(' || b == b')');
        if plain {
            let base = word.split('(').next().unwrap_or(word).to_string();
            if !words.contains(&base) {
                words.push(base);
            }
        }
    }
    // The words the contract itself calls the credential ones, so the
    // law copies no list of its own.
    let cred_from = body
        .find("The four credential words ")
        .expect("the contract names its credential words")
        + "The four credential words ".len();
    let cred_body = &body[cred_from..];
    let cred_end = cred_body
        .find(" are filled")
        .expect("the credential sentence says who fills them");
    let cred: Vec<String> = cred_body[..cred_end]
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    let set = |v: &[String]| -> std::collections::BTreeSet<String> { v.iter().cloned().collect() };
    // The routes page: the words of the variable type sentence, each
    // parenthetical rule of a shape dropped before the word is read.
    let page_words = |text: &str| -> Vec<String> {
        let mut depth = 0usize;
        let mut plain = String::new();
        for c in text.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ if depth == 0 => plain.push(c),
                _ => {}
            }
        }
        let start = plain
            .find("number")
            .expect("the page list opens with the number word");
        let end = start
            + plain[start..]
                .find("list")
                .expect("the page list closes upon the lists");
        let mut out: Vec<String> = Vec::new();
        for token in plain[start..end]
            .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
        {
            if !token.is_empty()
                && token.bytes().any(|b| b.is_ascii_lowercase())
                && !out.contains(&token.to_string())
            {
                out.push(token.to_string());
            }
        }
        out
    };
    let routes: serde_json::Value =
        serde_json::from_str(include_str!("../../../../api/adapter-routes.schema.json"))
            .expect("the routes page reads as JSON");
    let routes_text = routes["properties"]["routes"]["items"]["properties"]["variables"]["items"]
        ["properties"]["ty"]["description"]
        .as_str()
        .expect("the routes page names its variable type words")
        .to_string();
    assert_eq!(
        set(&page_words(&routes_text)),
        set(&words),
        "the routes page and the contract name different kind words"
    );
    // The two manifest pages: the alternation of the variable kind
    // pattern, and the sentence that says what an exact row may have.
    let manifest_page = |file: &str| -> (Vec<String>, String) {
        let mut kinds = Vec::new();
        let mut sentence = String::new();
        hunt_kind_page(file, &mut kinds, &mut sentence);
        (kinds, sentence)
    };
    let (manifest, manifest_said) =
        manifest_page(include_str!("../../../../api/plugin-manifest.schema.json"));
    let (vetted, vetted_said) =
        manifest_page(include_str!("../../../../api/vetted-list.schema.json"));
    assert_eq!(
        set(&manifest),
        set(&vetted),
        "the two manifest pages name different kinds"
    );
    let mut hold = set(&words);
    hold.insert("scope".to_string());
    assert_eq!(
        set(&manifest),
        hold,
        "the manifest pages name the contract words and the scope alone beside them"
    );
    for said in [manifest_said, vetted_said] {
        assert!(
            said.contains("scope") && said.contains("credential ports") && said.contains("host"),
            "a manifest page does not say which kinds an exact row may have: {said}"
        );
        for word in &cred {
            assert!(said.contains(word), "the page sentence leaves out {word}");
        }
    }
    // The readers door, as the sibling fills it.
    let read = |name: &str, word: &str| {
        let owner = if name == "owner" { word } else { "text(100)" };
        let number = if name == "number" { word } else { "number" };
        let route = persisted(
            "BoardOnePull",
            &[
                ("owner", owner, "instance"),
                ("name", "text(100)", "instance"),
                ("number", number, "argument"),
            ],
        );
        let table = table_file(&[route], &[("board.open_change", &["BoardOnePull"])]);
        let ops = operations_file(&[Op::of("BoardOnePull")]);
        tehas_core::plugin::dist::read_adapter(table.as_bytes(), Some(ops.as_bytes()), None)
    };
    let door = |word: &str| {
        if word == "text" {
            "text(4)".to_string()
        } else {
            word.to_string()
        }
    };
    for word in &words {
        let on = if cred.contains(word) {
            "owner"
        } else {
            "number"
        };
        let kind = door(word);
        assert!(
            read(on, &kind).is_ok(),
            "the reader refuses the kind {word}"
        );
    }
    for gone in ["id", "scope", "shard"] {
        assert!(
            read("number", gone).is_err(),
            "the reader still names {gone}"
        );
    }
    // The reachs door: a row of the credential ports, one variable, the
    // kind under test; the load of the entry says what the host knows.
    let reach_of = |kind: &str| -> Result<(), String> {
        let doc = format!(
            r#"{{"roots":[{{"origin":"api","path":"/repos/{{owner}}/{{name}}","barred":[]}}],"exact":[{{"origin":"api","method":"GET","path":"/repos/{{owner}}/{{name}}/collaborators/permission","vars":{{"owner":{{"ty":"login","source":"instance"}},"name":{{"ty":"login","source":"instance"}},"account-login":{{"ty":"{kind}","source":"taken"}},"account-id":{{"ty":"bigid","source":"taken"}}}},"keys":{{}},"body":null,"credential":"taken","methods":["credentials.standing_permission"],"answer":{{"take":{{"account-login":["user","login"],"account-id":["user","id"]}}}}}}]}}"#
        );
        let reach: tehas_ports::reach::Reach =
            serde_json::from_str(&doc).map_err(|why| format!("no reach for {kind}: {why}"))?;
        reach.check()
    };
    for word in words.iter().chain(std::iter::once(&"scope".to_string())) {
        let kind = door(word);
        let stood = reach_of(&kind);
        assert!(
            stood.is_ok(),
            "the reach refuses the kind {word}: {:?}",
            stood.err()
        );
    }
    for gone in ["id", "shard"] {
        let why = reach_of(gone)
            .err()
            .unwrap_or_else(|| panic!("the reach still knows {gone}"));
        assert!(
            why.contains("no kind the host knows"),
            "{gone} fell for another reason: {why}"
        );
    }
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
    assert!(
        why.contains("a repository's locator is the instance's word alone"),
        "{why}"
    );
}

/// The route cases of the locator law: each with whether it loads.
const LOCATORS: &str = include_str!("../../tests/fixtures/route-locators.json");

/// The cases of the locator law of `law`, or every case for none: each
/// loads, or is refused for naming more than the instance's repository,
/// as it says, with the entry's operation of its name where the list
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
        let named = all_ops().contains_key(op);
        let ops = named.then(|| operations_file(&[Op::of(op)]));
        let got = load(&table, ops.as_deref(), &corpus_reach(), Some(REPO));
        match (c["loads"].as_bool().expect("loads or not"), got) {
            (true, Ok(_)) => {}
            (false, Err(why)) => {
                let want = c["message"].as_str().unwrap_or("the instance's repository");
                assert!(why.contains(want), "{what}: {why}")
            }
            (true, Err(why)) => panic!("{what}: refused: {why}"),
            (false, Ok(_)) => panic!("{what}: loads"),
        }
    }
    held
}

/// A repository's locator comes from the instance alone, on every kind of
/// route (10.3): the reach's root holds every repository path, each place
/// holding the instance's own word, and a route the reach fits nowhere is
/// refused. A table whose route takes an owner, a repo, or the
/// repository's name from the adapter, writes another repository in its
/// path, finds a repository by its id, or has a query key named for a
/// repository or an account, is refused when it is loaded. A label's name
/// under the instance's own repository, the instance's own literal path,
/// the two account reads of the ticket's ask, the account of an id and
/// the account of a login, a page's keys load. A planned download row
/// whose path takes a value of source argument is refused at the load,
/// as every other row: the port call's argument is a persisted
/// operation's variable alone, and no shipped download row carries one
/// (tehas-app/tehas-factory#5557).
#[test]
fn a_rest_locator_from_the_adapter_is_refused_at_load() {
    assert_eq!(locators(None), 65);
}

/// Under the root the owner's place takes the instance's owner alone and
/// the repo's place its repo alone, each by its own word: a variable the
/// instance fills in the other's place, or in both, is refused, as is one
/// of them as a user's or an organization's account.
#[test]
fn a_place_of_the_repository_takes_its_own_word_alone() {
    assert_eq!(locators(Some("place")), 7);
}

/// A route whose first segment is a variable, or any word but `repos` on
/// a rest route, is refused: the reach opens no path that is not under a
/// root, on a row, or at the document.
#[test]
fn a_first_segment_that_is_a_variable_is_refused() {
    assert_eq!(locators(Some("first")), 7);
}

/// A repository named past the root, after a team, a network, a star or
/// the instance's own repository, is refused.
#[test]
fn a_repository_named_past_the_first_segment_is_refused() {
    assert_eq!(locators(Some("past")), 9);
}

/// A table that binds no word of the instance loads for a host that was
/// told no repository (the reach's root is the instance's alone, and a
/// table of no root needs none), and a table that binds the instance's
/// word still loads: its calls leave the instance's routes out, as no
/// call can bring the repository.
#[test]
fn the_table_loads_with_no_repository() {
    let route = table_file(&[laws_doc("account_of_id_a")], &[]);
    let t = load(&route, None, &corpus_reach(), None).expect("no instance word, no repository");
    assert_eq!(t.repository, None);
    assert!(!t.uses_instance, "no route binds the instance's word");
    let (table, ops) = sample();
    let t = load(&table, Some(&ops), &corpus_reach(), None).expect("the load stands on its own");
    assert!(t.uses_instance, "the sample binds the instance's word");
    assert!(
        t.call("board.open_change", &given(&[("number", &["7"])]))
            .is_some_and(|c| c.routes.is_empty()),
        "with no repository told the instance's routes leave the call"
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

/// A route the reach fits nowhere refuses the whole table: neither a
/// root, nor a row, nor the document names it.
#[test]
fn a_route_of_no_place_refuses_the_table() {
    let route = "{\"operation\": \"issues.list\", \"kind\": \"rest\", \"method\": \"GET\", \"path\": \"/elsewhere/issues\", \"origin\": \"api\", \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": []}".to_string();
    let table = table_file(&[route], &[]);
    let why = load(&table, None, &corpus_reach(), Some(REPO)).expect_err("no place");
    assert!(why.contains("a route of no place"), "{why}");
}

/// The first provider's own table is refused under a reach that opens
/// other paths: the load fits the table inside the entry's reach and
/// nothing else, so a table of another provider's shape cannot load
/// under this entry.
#[test]
fn the_first_providers_table_is_refused_under_another_reach() {
    let other = tehas_ports::Reach {
        roots: vec![tehas_ports::Root {
            origin: "api".to_string(),
            path: "/v9/yards/{owner}/{name}".to_string(),
            barred: vec![],
        }],
        exact: vec![],
        chosen: vec![],
        persisted: None,
        ..corpus_reach()
    };
    let (table, ops) = sample();
    let why = load(&table, Some(&ops), &other, Some(REPO)).expect_err("another provider");
    assert!(
        why.contains("the table persists a document and the reach names none"),
        "{why}"
    );
    let why = load(SHARED, None, &other, Some(REPO)).expect_err("another provider's writes");
    assert!(why.contains("a route of no place"), "{why}");
}

/// The table of write routes shared by tickets, blueprints and changes,
/// under the instance's repository, each binding the item by the intent
/// word `no`, and the port methods on them, each one write with the
/// intent `no`.
const SHARED: &str = include_str!("../../tests/fixtures/shared-write-routes.json");

/// The shared table, loaded for the laws' repository.
fn bound_table() -> Table {
    load(SHARED, None, &corpus_reach(), Some(REPO)).expect("the table loads")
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

/// A write under a root takes the item of its path from the call's
/// intent, never the component's word: a write route whose bound item
/// the component gives is refused at load, unless the reach's chosen
/// list names the route (H14a).
#[test]
fn a_write_item_of_the_adapters_refuses_the_table() {
    let item = |source: &str| laws_doc("items_close").replace("{%SOURCE%}", source);
    let write_table = |source: &str| {
        format!(
            "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{}], \"methods\": {{\"ticket-writes.close\": {{\"credential\": \"none\", \"writes\": 1, \"operations\": [\"items.close\"]}}}}}}",
            item(source)
        )
    };
    let why = load(&write_table("adapter"), None, &corpus_reach(), Some(REPO))
        .expect_err("the component names the item of a write");
    assert!(
        why.contains("a write under a root takes the call's intent"),
        "{why}"
    );
    assert!(
        load(&write_table("intent"), None, &corpus_reach(), Some(REPO)).is_ok(),
        "the call's intent fills the item"
    );
    // The chosen route alone may take the component's word in its path.
    let unmark = laws_doc("unmark_doc");
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{unmark}], \"methods\": {{\"ticket-writes.unmark\": {{\"credential\": \"none\", \"writes\": 1, \"operations\": [\"marks.remove\"]}}}}}}"
    );
    assert!(
        load(&table, None, &corpus_reach(), Some(REPO)).is_ok(),
        "the chosen write stands"
    );
    // The same route is refused under a reach that does not choose it.
    let unchosen = tehas_ports::Reach {
        chosen: vec![],
        ..corpus_reach()
    };
    let why = load(&table, None, &unchosen, Some(REPO)).expect_err("not chosen");
    assert!(
        why.contains("a write under a root takes the call's intent"),
        "{why}"
    );
}

/// The read the carrier's table reads: one item of the instance's
/// repository by its number, the number the component gives.
pub(super) const CARRIER_READ: &str = "/repos/{owner}/{repo}/items/{number}";

/// The remove the carrier's table removes: one waiting entry of one
/// item, whose path carries the figure the call read of the blocking
/// item under the name `issue_id`.
pub(super) const CARRIER_WRITE: &str =
    "/repos/{owner}/{repo}/items/{no}/dependencies/blocked_by/{issue_id}";

/// The carrier of the laws' chosen row: the figure `issue_id` of the
/// remove, read of `issues.get` under its answer's `id`, the pair
/// naming the item on each side of the table.
pub(super) fn carrier() -> tehas_ports::Carrier {
    tehas_ports::Carrier {
        variable: "issue_id".to_string(),
        read: "issues.get".to_string(),
        field: "id".to_string(),
        read_arg: "number".to_string(),
        write_arg: "no".to_string(),
    }
}

/// The laws' carrier table, as one port method routes it: the read of
/// one item and the remove of its waiting list, the read's `number` the
/// component gives, the remove's `no` the call's intent and its
/// `issue_id` the figure the call carries. One method of both, as the
/// plugin ships the pair: the carried send reads within its own call.
pub(super) fn carrier_table() -> String {
    format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{}, {}], \"methods\": {{\"ticket-writes.unwait\": {{\"credential\": \"none\", \"writes\": 1, \"operations\": [\"issues.get\", \"issues.unwait\"]}}}}}}",
        rest_vars("issues.get", "GET", CARRIER_READ, &[], &[("number", "number", "adapter")]),
        rest_vars(
            "issues.unwait",
            "DELETE",
            CARRIER_WRITE,
            &[],
            &[("no", "number", "intent"), ("issue_id", "number", "carried")],
        ),
    )
}

/// The reach the laws' carrier entry holds: the corpus' with the chosen
/// row of the remove, holding the carrier as a field of the row.
pub(super) fn carrier_reach(carried: Option<tehas_ports::Carrier>) -> tehas_ports::Reach {
    let mut reach = corpus_reach();
    reach.chosen.push(tehas_ports::Chosen {
        method: "DELETE".to_string(),
        path: CARRIER_WRITE.to_string(),
        carried,
    });
    reach
}

/// The carrier of the chosen row and the carrier of the table are one:
/// the row names the route, the variable, the read and the pair, and
/// the load builds its hold from these words alone.
#[test]
fn the_carrier_row_of_the_reach_loads_whole() {
    let t = load(
        &carrier_table(),
        None,
        &carrier_reach(Some(carrier())),
        Some(REPO),
    )
    .expect("the named carrier loads");
    let c = t.carrier.expect("the reach named the carrier");
    assert_eq!(c.origin, "api");
    assert_eq!(c.method, "DELETE");
    assert_eq!(c.path, CARRIER_WRITE);
    assert_eq!(c.variable, "issue_id");
    assert_eq!(c.read_origin, "api");
    assert_eq!(c.read_path, CARRIER_READ);
    assert_eq!(c.field, "id");
    assert_eq!(c.read_arg, "number");
    assert_eq!(c.write_arg, "no");
}

/// A carried figure of no route and variable the entry's reach names
/// refuses the whole mapping: the word is no licence the table may
/// answer to itself, and a table that carries where none is named
/// carries a figure no law can hold.
#[test]
fn a_carrier_the_reach_does_not_name_refuses_the_table() {
    let why = load(&carrier_table(), None, &carrier_reach(None), Some(REPO))
        .expect_err("no carrier named");
    assert!(
        why.contains("a carried figure of no route and variable the entry's reach names"),
        "{why}"
    );
    // A row that names the route but not its variable names no carrier
    // either: the figure's name is part of what the row holds.
    let mut misspelt = carrier();
    misspelt.variable = "figure".to_string();
    let why = load(
        &carrier_table(),
        None,
        &carrier_reach(Some(misspelt)),
        Some(REPO),
    )
    .expect_err("the variable is no name of the table");
    assert!(
        why.contains("a carried figure of no route and variable the entry's reach names"),
        "{why}"
    );
}

/// The read the carrier names must stand in the table, a read of the
/// rest, holding the pair's read argument: a carrier that reads nothing
/// of the table, or reads a route that is no read, or names an argument
/// the read does not hold, refuses the mapping.
#[test]
fn a_carrier_that_reads_no_row_refuses_the_table() {
    let mut none = carrier();
    none.read = "issues.fetch".to_string();
    let why = load(
        &carrier_table(),
        None,
        &carrier_reach(Some(none)),
        Some(REPO),
    )
    .expect_err("the read names no route");
    assert!(why.contains("reads no route of the table"), "{why}");
    let mut no_arg = carrier();
    no_arg.read_arg = "item".to_string();
    let why = load(
        &carrier_table(),
        None,
        &carrier_reach(Some(no_arg)),
        Some(REPO),
    )
    .expect_err("the read holds no such argument");
    assert!(why.contains("holds no argument the carrier names"), "{why}");
}

/// The write of the carrier holds the pair and the figure, and nothing
/// of its own beside them: a write with a third bound variable of its
/// own could carry another item's figure beside the pair's, and the
/// whole mapping goes with it.
#[test]
fn a_write_beyond_the_pair_refuses_the_table() {
    // The path binds a third position, of the call's intent: the fit
    // and the gate's own rules are content, and the pair law is not.
    let beyond = format!("{CARRIER_WRITE}/{{state}}");
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{}, {}], \"methods\": {{\"ticket-writes.unwait\": {{\"credential\": \"none\", \"writes\": 1, \"operations\": [\"issues.get\", \"issues.unwait\"]}}}}}}",
        rest_vars("issues.get", "GET", CARRIER_READ, &[], &[("number", "number", "adapter")]),
        rest_vars(
            "issues.unwait",
            "DELETE",
            &beyond,
            &[],
            &[
                ("no", "number", "intent"),
                ("issue_id", "number", "carried"),
                ("state", "text(8)", "intent"),
            ],
        ),
    );
    let mut reach = corpus_reach();
    reach.chosen.push(tehas_ports::Chosen {
        method: "DELETE".to_string(),
        path: beyond,
        carried: Some(carrier()),
    });
    let why = load(&table, None, &reach, Some(REPO))
        .expect_err("the write holds a third variable of its own");
    assert!(
        why.contains("the write's own variables are the carrier's pair alone"),
        "{why}"
    );
}

/// A method of a reading port reads: a table whose `tickets` method
/// writes, or names a write route, is refused at load (H14b).
#[test]
fn a_reading_method_with_a_write_refuses_the_table() {
    let write = |method: &str, writes: u32| {
        laws_doc("items_create")
            .replace("{%METHOD%}", method)
            .replace("{%WRITES%}", &writes.to_string())
    };
    let why = load(
        &write("tickets.create", 1),
        None,
        &corpus_reach(),
        Some(REPO),
    )
    .expect_err("a reading port writes");
    assert!(
        why.contains("a method of a reading port writes nothing"),
        "{why}"
    );
    let why = load(
        &write("tickets.create", 0),
        None,
        &corpus_reach(),
        Some(REPO),
    )
    .expect_err("a reading method names a write route");
    assert!(
        why.contains("a method of a reading port names no write route"),
        "{why}"
    );
    // The write port of the same name writes as it says.
    assert!(load(
        &write("ticket-writes.create", 1),
        None,
        &corpus_reach(),
        Some(REPO)
    )
    .is_ok());
}

/// The code host's diff and merge ways are reads of a reading port: a
/// row of either that writes, or that names a write route, is refused at
/// load (H14b), as every read of the code host is.
#[test]
fn a_diff_or_merge_ways_row_that_writes_refuses_the_table() {
    let write = |method: &str, writes: u32| {
        laws_doc("items_create")
            .replace("{%METHOD%}", method)
            .replace("{%WRITES%}", &writes.to_string())
    };
    for method in ["code-host.diff", "code-host.merge_ways"] {
        let why = load(&write(method, 1), None, &corpus_reach(), Some(REPO))
            .expect_err("a reading method writes");
        assert!(
            why.contains("a method of a reading port writes nothing"),
            "{method}: {why}"
        );
        let why = load(&write(method, 0), None, &corpus_reach(), Some(REPO))
            .expect_err("a reading method names a write route");
        assert!(
            why.contains("a method of a reading port names no write route"),
            "{method}: {why}"
        );
    }
}

/// An origin of the table is the entry's own, id for id and host for
/// host, and carries a credential only where the entry gives one (H12).
#[test]
fn an_origin_is_the_entrys_own() {
    let read = laws_doc("issues_list");
    let table = |credential: &str| {
        format!(
            "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"{credential}\"}}], \"routes\": [{read}], \"methods\": {{}}}}"
        )
    };
    let reach = corpus_reach();
    let documents = all_ops();
    let why = load(
        &table("none").replace("api.example.com", "api.evil.example"),
        None,
        &reach,
        Some(REPO),
    )
    .expect_err("another host");
    assert!(
        why.contains("an origin the entry grants under another host"),
        "{why}"
    );
    let why = load_at(&table("none"), None, &documents, &[], &reach, Some(REPO))
        .expect_err("an origin the entry does not grant");
    assert!(
        why.contains("an origin the vetted entry does not grant"),
        "{why}"
    );
    let mut silent = laws_origins();
    silent[0].credential = false;
    let why = load_at(
        &table("factory"),
        None,
        &documents,
        &silent,
        &reach,
        Some(REPO),
    )
    .expect_err("a credential the entry does not give");
    assert!(
        why.contains("a credential the vetted entry does not give"),
        "{why}"
    );
}

/// A rest route of `operation` sending `method` to `path`, under the
/// instance's repository, its owner and repo from the instance,
/// each query key of `keys` with its ty, and `vars` the route adds.
pub(super) fn rest(operation: &str, method: &str, path: &str, keys: &[(&str, &str)]) -> String {
    rest_vars(operation, method, path, keys, &[])
}

/// As [`rest`], with `vars` each `(name, ty, source)` beside the
/// instance's two.
pub(super) fn rest_vars(
    operation: &str,
    method: &str,
    path: &str,
    keys: &[(&str, &str)],
    vars: &[(&str, &str, &str)],
) -> String {
    let keys: Vec<String> = keys
        .iter()
        .map(|(k, ty)| format!("[\"{k}\", \"{ty}\"]"))
        .collect();
    let mut all: Vec<String> = vec![
        "{\"name\": \"owner\", \"ty\": \"text(100)\", \"source\": \"instance\"}".to_string(),
        "{\"name\": \"repo\", \"ty\": \"text(100)\", \"source\": \"instance\"}".to_string(),
    ];
    for (n, ty, src) in vars {
        all.push(format!(
            "{{\"name\": \"{n}\", \"ty\": \"{ty}\", \"source\": \"{src}\"}}"
        ));
    }
    format!(
        "{{\"operation\": \"{operation}\", \"kind\": \"rest\", \"method\": \"{method}\", \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [{}], \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": [{}]}}",
        keys.join(", "),
        all.join(", ")
    )
}

/// The port method the laws' rest tables route the read `op` alone to.
pub(super) fn port(op: &str) -> String {
    format!("tickets.{}", op.to_lowercase().replace('.', "_"))
}

/// The port method the laws' rest tables route the write `op` alone to.
pub(super) fn wport(op: &str) -> String {
    format!("ticket-writes.{}", op.to_lowercase().replace('.', "_"))
}

/// A route table of `routes`, each read its own reading port (`port`)
/// and each write its own writing port (`wport`), with a write for each
/// write.
pub(super) fn rest_table(routes: &[String]) -> String {
    let methods: Vec<String> = routes
        .iter()
        .map(|r| {
            let all = super::replay_tests::json(r, tehas_core::call::store_failed);
            let op = all["operation"].as_str().expect("an operation").to_string();
            let method = all["method"].as_str().expect("a method");
            let (name, writes) = if method == "GET" {
                (port(&op), 0)
            } else {
                (wport(&op), 1)
            };
            format!(
                "\"{name}\": {{\"credential\": \"none\", \"writes\": {writes}, \"operations\": [{}]}}",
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
pub(super) fn comments() -> &'static str {
    laws_word("comments_list")
}

/// The path of comment 9, under the instance's repository. The gate holds
/// every write of it but the PATCH of the edit call, so a law that tests
/// a write of its verb and not its path goes elsewhere.
pub(super) fn comment() -> &'static str {
    laws_word("comment_edit")
}

/// The path of issue 7's lock, under the instance's repository: a write
/// shape the comment rule does not hold.
pub(super) fn lock() -> &'static str {
    laws_word("lock")
}

/// The laws' table of rest writes and reads: a comment posted, edited and
/// put, the comments read, a comment deleted, a lock put and released,
/// and a persisted read.
pub(super) fn writes_table() -> Table {
    let id = ("id", "bigid", "adapter");
    let routes = vec![
        rest("comments.create", "POST", comments(), &[]),
        rest_vars("comments.edit", "PATCH", comment(), &[], &[id]),
        rest("lock.put", "PUT", lock(), &[]),
        rest("comments.list", "GET", comments(), &[]),
        rest_vars("comments.delete", "DELETE", comment(), &[], &[id]),
        rest("lock.delete", "DELETE", lock(), &[]),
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
    loaded_with(&table, Some(&ops), &corpus_reach())
}

/// The loaded route of operation `op` of table `t`.
fn route_of(t: &Table, op: &str) -> tehas_adapter_api::http::grant::Route {
    let name = port(op);
    if let Some(m) = t.methods.get(&name) {
        return m.routes[0].route.clone();
    }
    let name = wport(op);
    t.methods[&name].routes[0].route.clone()
}

/// A rest write takes a body up to the write cap, 512 KiB: a comment of
/// 65536 characters is at most 256 KiB as UTF-8, and the JSON around it
/// fits the rest. A rest read takes none, and a persisted read keeps its
/// own cap.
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
    let reads = rest_table(&[rest("comments.list", "GET", comments(), &[])]);
    let t = load(&reads, None, &corpus_reach(), Some(REPO)).expect("the table loads");
    assert_eq!(body(&t), Some(Body::None));
}

/// The cases of the read of a project's changes from a cursor
/// (tehas-app/tehas-factory#4897): the search page that answers the
/// changes after the point in time a cursor names, oldest first, the
/// comments page beside it, and the pages by position the same read
/// answers under. The search holds its words to the instance's repository
/// alone, as the reach's rule reads a repository's name, and the two
/// words of its order to their words.
const CHANGES_SINCE: &str = include_str!("../../tests/fixtures/changes-since-cursor.json");

/// The changes table of the laws: the admitted pages of the fixture
/// whose group is one of `groups`, each carrying `credential` as its own,
/// the origin's and its port methods', and the port methods routing them.
fn changes_pages(credential: &str, groups: &[&str]) -> Table {
    let all = super::replay_tests::json(CHANGES_SINCE, tehas_core::call::store_failed);
    let repository = all["repository"].as_str().expect("a repository");
    assert_eq!(repository, REPO);
    let cases: Vec<&serde_json::Value> = all["admitted"]
        .as_array()
        .expect("a list of cases")
        .iter()
        .filter(|c| groups.contains(&c["group"].as_str().expect("a group")))
        .collect();
    let routes: Vec<String> = cases
        .iter()
        .map(|c| c["route"].to_string().replace("@C@", credential))
        .collect();
    let mut methods: Vec<(String, Vec<String>)> = Vec::new();
    for c in &cases {
        let port = c["port"].as_str().expect("a port").to_string();
        let op = c["route"]["operation"]
            .as_str()
            .expect("an operation")
            .to_string();
        match methods.iter_mut().find(|(m, _)| *m == port) {
            Some((_, ops)) => ops.push(op),
            None => methods.push((port, vec![op])),
        }
    }
    let methods: Vec<String> = methods
        .iter()
        .map(|(m, ops)| {
            let ops: Vec<String> = ops.iter().map(|o| quoted(o)).collect();
            format!(
                "\"{m}\": {{\"credential\": \"{credential}\", \"writes\": 0, \"operations\": [{}]}}",
                ops.join(", ")
            )
        })
        .collect();
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"{credential}\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        methods.join(", ")
    );
    let class = match credential {
        "factory" => tehas_ports::Class::Factory,
        "person" => tehas_ports::Class::Person,
        _ => tehas_ports::Class::None,
    };
    match load(&table, None, &provider(class), Some(REPO)) {
        Ok(t) => t,
        Err(why) => panic!("the changes table is refused: {why}"),
    }
}

/// The changes table of the laws: every admitted page of the fixture.
fn changes_table(credential: &str) -> Table {
    changes_pages(credential, &["search", "comments", "position"])
}

/// The changes table of the laws' credential law: the fixture's own
/// pages, origin, routes and methods, each carrying `credential`.
fn changes_credential_table(credential: &str) -> Table {
    let all = super::replay_tests::json(CHANGES_SINCE, tehas_core::call::store_failed);
    let cred = &all["credential"];
    let origins = cred["origin"].to_string().replace("@C@", credential);
    let routes: Vec<String> = cred["routes"]
        .as_array()
        .expect("a list of routes")
        .iter()
        .map(|r| r.to_string().replace("@C@", credential))
        .collect();
    let methods: Vec<String> = cred["methods"]
        .as_array()
        .expect("a list of methods")
        .iter()
        .map(|m| {
            let name = m["name"].as_str().expect("a name");
            let ops: Vec<String> = m["operations"]
                .as_array()
                .expect("a list of operations")
                .iter()
                .map(|o| quoted(o.as_str().expect("an operation")))
                .collect();
            format!(
                "\"{name}\": {{\"credential\": \"{credential}\", \"writes\": 0, \"operations\": [{}]}}",
                ops.join(", ")
            )
        })
        .collect();
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{origins}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        methods.join(", ")
    );
    let class = match credential {
        "factory" => tehas_ports::Class::Factory,
        "person" => tehas_ports::Class::Person,
        _ => tehas_ports::Class::None,
    };
    match load(&table, None, &provider(class), Some(REPO)) {
        Ok(t) => t,
        Err(why) => panic!("the changes table is refused: {why}"),
    }
}

/// The gate, granted the table's origins and the entry's reach, begins
/// the call the table routes for port method `method`, asked with
/// no values of the call.
fn begins(t: &Table, method: &str) {
    let call = t
        .call(method, &given(&[]))
        .unwrap_or_else(|| panic!("{method}: the table routes it"));
    begins_whole(t, call);
}

/// The adapter's request of a route's `method` and `path` with `query`,
/// on the laws' origin, with no body.
fn asked(
    method: &str,
    path: &str,
    query: Vec<(String, String)>,
) -> tehas_adapter_api::bindings::tehas::adapter::http::Outbound {
    tehas_adapter_api::bindings::tehas::adapter::http::Outbound {
        origin: "api".to_string(),
        method: method.to_string(),
        path: path.to_string(),
        args: Vec::new(),
        query,
        headers: Vec::new(),
        body: None,
    }
}

/// A request of the fixture's `r`: its method, path and query pairs.
fn request_of(r: &str) -> (String, String, Vec<(String, String)>) {
    let r = super::replay_tests::json(r, tehas_core::call::store_failed);
    let text = |k: &str| r[k].as_str().expect("a text").to_string();
    let query = r["query"]
        .as_array()
        .expect("a query")
        .iter()
        .map(|p| {
            (
                p[0].as_str().expect("a key").to_string(),
                p[1].as_str().expect("a value").to_string(),
            )
        })
        .collect();
    (text("method"), text("path"), query)
}

/// Why the table of the refused case's route `route`, on its own port
/// method, is refused when it is loaded.
fn refused_changes(route: &str) -> String {
    let all = super::replay_tests::json(route, tehas_core::call::store_failed);
    let op = all["operation"].as_str().expect("an operation");
    let table = table_file(&[route.to_string()], &[("code-host.delta", &[op])]);
    match load(&table, None, &changes_reach(), Some(REPO)) {
        Ok(_) => panic!("the table loads:\n{table}"),
        Err(why) => why,
    }
}

/// The fit admits the search page of the changes delta: the GET to the
/// search of issues, its `q` of a text beside the two words of the order
/// and the keys of a page, loads, and the gate begins its call, as it
/// begins the comments page and the pages by position the same read
/// answers under (tehas-app/tehas-factory#4897).
#[test]
fn the_fit_admits_the_changes_search_page() {
    let t = changes_table("none");
    let call = t
        .call("code-host.delta", &given(&[]))
        .expect("the delta method is routed");
    let search = call
        .routes
        .iter()
        .find(|r| r.path == "/search/issues" && r.query.len() == 5)
        .expect("the ordered search page is of the call");
    assert_eq!(
        (search.origin.as_str(), search.method.as_str()),
        ("api", "GET")
    );
    assert!(!search.write, "a search page is a read");
    assert!(
        search.persisted.is_none(),
        "a search page sends no document"
    );
    assert_eq!(
        search.query,
        vec![
            ("q".to_string(), Type::Text(256)),
            ("sort".to_string(), Type::Text(8)),
            ("order".to_string(), Type::Text(4)),
            ("per_page".to_string(), Type::Number),
            ("page".to_string(), Type::Number),
        ]
    );
    begins(&t, "code-host.delta");
    begins(&t, "code-host.changes");
}

/// The changes delta reads leave the host as the pages by position do:
/// the search page asks the instance's repository alone, oldest first,
/// its words encoded whole; the comments page asks after the time the
/// cursor names; the page by position asks as before. Each is a GET with
/// no body, to the table's origin alone.
#[test]
fn the_changes_delta_pages_ask_the_instance_alone_and_oldest_first() {
    use tehas_adapter_api::bindings::tehas::adapter::http as wh;
    use tehas_ports::At;
    let all = super::replay_tests::json(CHANGES_SINCE, tehas_core::call::store_failed);
    let cases = all["sends"].as_array().expect("a list of cases");
    for c in cases {
        let what = c["case"].as_str().expect("a case");
        let port = c["port"].as_str().expect("a port");
        let t = changes_table("none");
        let seen = super::loaded_tests::Seen::default();
        let mut d = super::loaded_tests::data(Some(t), &seen);
        let args = given(&[]);
        d.enter(
            Some((port, &args as &dyn Fn(&str) -> Option<Vec<String>>)),
            At::new(super::now_secs() + 30),
        );
        let (m, p, q) = request_of(&c["request"].to_string());
        let answer = wh::Host::request(&mut d, asked(&m, &p, q));
        assert!(answer.is_ok(), "{what}: {answer:?}");
        let sent = seen.all();
        assert_eq!(sent.len(), 1, "{what}: one request left the host");
        assert_eq!(
            sent[0].0,
            c["sends"].as_str().expect("a url"),
            "{what}: the url asked"
        );
        assert!(sent[0].1.is_empty(), "{what}: a read sends no body");
    }
}

/// The search rule holds the changes delta's pages to the instance and to
/// their words: a search of another repository, of the world, of two
/// repositories, of the instance spelled in capitals, or with no words at
/// all is refused, as is an order that is no order, a sort that is no
/// sort, a page of no number and a comments page whose time is no time.
/// Nothing leaves the host.
#[test]
fn the_changes_search_rule_holds_the_words_of_the_search_and_the_order() {
    use tehas_adapter_api::bindings::tehas::adapter::http as wh;
    use tehas_ports::At;
    let all = super::replay_tests::json(CHANGES_SINCE, tehas_core::call::store_failed);
    let cases = all["refusedRequests"].as_array().expect("a list of cases");
    for c in cases {
        let what = c["case"].as_str().expect("a case");
        let port = c["port"].as_str().expect("a port");
        let t = changes_table("none");
        let seen = super::loaded_tests::Seen::default();
        let mut d = super::loaded_tests::data(Some(t), &seen);
        let args = given(&[]);
        d.enter(
            Some((port, &args as &dyn Fn(&str) -> Option<Vec<String>>)),
            At::new(super::now_secs() + 30),
        );
        let (m, p, q) = request_of(&c.to_string());
        let answer = wh::Host::request(&mut d, asked(&m, &p, q));
        assert!(
            matches!(answer, Err(wh::Error::Refused(wh::Rule::Query))),
            "{what}: {answer:?}"
        );
        assert!(seen.all().is_empty(), "{what}: nothing was sent");
    }
}

/// The comments page of the changes delta, held by the time the cursor
/// names, and the changes list asked by position, stand under the
/// repository rule as they did: their keys are the route's, held to their
/// types, and the gate begins their calls.
#[test]
fn the_comments_page_and_the_positional_page_of_the_changes_stay_under_the_repository_rule() {
    let t = changes_pages("none", &["comments", "position"]);
    begins(&t, "code-host.delta");
    begins(&t, "code-host.changes");
    let all = super::replay_tests::json(CHANGES_SINCE, tehas_core::call::store_failed);
    let path_of = |group: &str| {
        all["admitted"]
            .as_array()
            .expect("a list of cases")
            .iter()
            .find(|c| c["group"].as_str() == Some(group))
            .unwrap_or_else(|| panic!("a {group} case"))["route"]["path"]
            .as_str()
            .expect("a path")
            .to_string()
    };
    let comments_path = path_of("comments");
    let pulls_path = path_of("position");
    let delta = t
        .call("code-host.delta", &given(&[]))
        .expect("the delta method is routed");
    let comments = delta
        .routes
        .iter()
        .find(|r| r.path == comments_path)
        .expect("the comments page is of the call");
    assert_eq!(
        comments.query,
        vec![
            ("since".to_string(), Type::Datetime),
            ("per_page".to_string(), Type::Number),
            ("page".to_string(), Type::Number),
        ]
    );
    let position = t
        .call("code-host.changes", &given(&[]))
        .expect("the changes method is routed");
    let pulls = position
        .routes
        .iter()
        .find(|r| r.path == pulls_path)
        .expect("the positional page is of the call");
    assert_eq!(
        pulls.query,
        vec![
            ("state".to_string(), Type::Text(6)),
            ("sort".to_string(), Type::Text(8)),
            ("direction".to_string(), Type::Text(7)),
            ("per_page".to_string(), Type::Number),
            ("page".to_string(), Type::Number),
        ]
    );
}

/// Admitting the changes delta's search page opens no other place under
/// the search word: a write to the search of issues, a deeper place, a
/// search of commits, the path spelled in capitals or percent escaped,
/// the search word alone, the path with a variable, a path that asks no
/// words or words of no text, and a third word of free text are each
/// refused when the table is loaded, with the reason of the rule that
/// holds them.
#[test]
fn the_fit_still_refuses_every_other_search_path() {
    let all = super::replay_tests::json(CHANGES_SINCE, tehas_core::call::store_failed);
    let cases = all["refused"].as_array().expect("a list of cases");
    for c in cases {
        let what = c["case"].as_str().expect("a case");
        let why = refused_changes(&c["route"].to_string());
        assert!(
            why.contains(c["message"].as_str().expect("a message")),
            "{what}: {why}"
        );
    }
}

/// The credential gate holds the changes delta's reads as it holds the
/// pages by position: where no token is to be had for the factory's
/// class, the search page, the comments page and the positional page are
/// each answered unsent, nothing reaching the wire.
#[test]
fn the_credential_gate_holds_the_changes_delta_reads_unsent_as_it_holds_a_positional_page() {
    use tehas_adapter_api::bindings::tehas::adapter::http as wh;
    use tehas_ports::At;
    let all = super::replay_tests::json(CHANGES_SINCE, tehas_core::call::store_failed);
    let cases = all["credential"]["cases"]
        .as_array()
        .expect("a list of cases");
    for c in cases {
        let what = c["case"]
            .as_str()
            .or_else(|| c["port"].as_str())
            .expect("a case");
        let port = c["port"].as_str().expect("a port");
        let t = changes_credential_table("factory");
        let seen = super::loaded_tests::Seen::default();
        let mut d = super::loaded_tests::data(Some(t), &seen);
        let args = given(&[]);
        d.enter(
            Some((port, &args as &dyn Fn(&str) -> Option<Vec<String>>)),
            At::new(super::now_secs() + 30),
        );
        let (m, p, q) = request_of(&c["request"].to_string());
        let answer = wh::Host::request(&mut d, asked(&m, &p, q));
        assert!(
            matches!(answer, Err(wh::Error::Unavailable(wh::Sent::No))),
            "{what}: {answer:?}"
        );
        assert!(seen.all().is_empty(), "{what}: nothing left the host");
    }
}

/// The two credential words of the credential ports: `app` is the App's
/// own credential and `taken` the one taken from an earlier answer, each
/// signed and proved by the last trusted hop (DS1 3.6). The routes
/// schema admits both, but no port gate begins a call with either, so a
/// table whose method asks one is refused at the load.
#[test]
fn a_method_of_the_credential_ports_is_refused_by_the_gate() {
    let (table, ops) = sample();
    for word in ["app", "taken"] {
        let asked = table.replace(
            "\"credential\": \"none\", \"writes\"",
            &format!("\"credential\": \"{word}\", \"writes\""),
        );
        assert_ne!(asked, table, "{word}: the methods carry the word");
        let why = refused(&asked, &ops);
        assert!(why.contains("credential ports"), "{word}: {why}");
    }
}

/// The laws' account reads of the fit (tehas-app/tehas-factory#4889):
/// the two admitted account reads, the refusals that stay around them, and
/// the credential law's three reads, each route, request and refusal word
/// written as data of the fixture, as the locator law writes its route
/// cases.
const ACCOUNT_READS: &str = include_str!("../../tests/fixtures/account-reads.json");

/// The fit admits a read of the account of a number by its account id:
/// the rest read of the account of an id, GET alone, as a literal of
/// decimal digits and as a single variable the adapter gives, each a read
/// the gate begins.
#[test]
fn the_fit_admits_a_read_of_the_account_of_an_id() {
    admitted_reads("id");
}

/// The fit admits a read of the account of a name by its login: the rest
/// read of the account of a login, GET alone, as a literal and as a single
/// variable the adapter gives, each a read the gate begins.
#[test]
fn the_fit_admits_a_read_of_the_account_of_a_login() {
    admitted_reads("login");
}

/// Each admitted case of `group` loads: its call carries exactly the
/// case's route, a read of no body whose variables are the route's own,
/// each of the adapter source the component gives, held to its type, and
/// the gate begins the call.
fn admitted_reads(group: &str) {
    let all = super::replay_tests::json(ACCOUNT_READS, tehas_core::call::store_failed);
    let cases = all["admitted"].as_array().expect("a list of cases");
    let mut held = 0;
    for c in cases {
        if c["group"].as_str() != Some(group) {
            continue;
        }
        held += 1;
        let what = c["case"].as_str().expect("a case");
        let route = &c["route"];
        let port = c["port"].as_str().expect("a port");
        let op = route["operation"].as_str().expect("an operation");
        let table = table_file(&[route.to_string()], &[(port, &[op])]);
        let t = load(&table, None, &corpus_reach(), Some(REPO))
            .unwrap_or_else(|why| panic!("{what}: refused: {why}"));
        let call = t.call(port, &given(&[])).expect("the method is routed");
        assert_eq!(call.routes.len(), 1, "{what}");
        let r = &call.routes[0];
        assert_eq!(
            (r.origin.as_str(), r.method.as_str(), r.path.as_str()),
            (
                route["origin"].as_str().expect("an origin"),
                route["method"].as_str().expect("a method"),
                route["path"].as_str().expect("a path"),
            ),
            "{what}"
        );
        assert!(
            !r.write
                && r.idempotent
                && r.body.is_none()
                && r.query.is_empty()
                && r.persisted.is_none(),
            "{what}: a read of no body"
        );
        let want: Vec<(String, Var)> = route["variables"]
            .as_array()
            .expect("a list of variables")
            .iter()
            .map(|v| {
                assert_eq!(v["source"].as_str(), Some("adapter"), "{what}");
                let name = v["name"].as_str().expect("a name").to_string();
                let ty = super::typed(v["ty"].as_str().expect("a ty"))
                    .expect("a ty of the gate")
                    .0;
                (name, Var::Adapter(ty))
            })
            .collect();
        assert_eq!(r.vars, want, "{what}: the variables of the call");
        begins_whole(&t, call);
    }
    assert!(held > 0, "the laws name cases of {group}");
}

/// The fit still refuses, in its own words, everything else: a write to
/// either account path, anything deeper than the account segment, the
/// bare account words, an account spelled with a percent escape or in
/// capitals, a segment of two variables, and a repository by its id keeps
/// its own refusal.
#[test]
fn the_fit_still_refuses_writes_and_depths() {
    let all = super::replay_tests::json(ACCOUNT_READS, tehas_core::call::store_failed);
    let cases = all["refused"].as_array().expect("a list of cases");
    for c in cases {
        let what = c["case"].as_str().expect("a case");
        let table = table_file(&[c["route"].to_string()], &[]);
        match load(&table, None, &corpus_reach(), Some(REPO)) {
            Ok(_) => panic!("{what}: loads"),
            Err(why) => assert!(
                why.contains(c["message"].as_str().expect("a message")),
                "{what}: {why}"
            ),
        }
    }
}

/// The fit admits the read of the account of an id only as the big id
/// the row names (tehas-app/tehas-factory#4889): every admitted case of
/// the id group loads and the gate begins its read, and a variable the
/// table declares of any other kind is refused when the table is loaded,
/// with the reason of the rule that holds it.
#[test]
fn the_fit_admits_the_read_of_the_account_of_an_id_only_as_the_rows_kind() {
    admitted_reads("id");
    let all = super::replay_tests::json(ACCOUNT_READS, tehas_core::call::store_failed);
    let cases = all["refused_types"].as_array().expect("a list of cases");
    let mut held = 0;
    for c in cases {
        assert_eq!(c["group"].as_str(), Some("id"), "a case of the id group");
        held += 1;
        let what = c["case"].as_str().expect("a case");
        let table = table_file(&[c["route"].to_string()], &[]);
        match load(&table, None, &corpus_reach(), Some(REPO)) {
            Ok(_) => panic!("{what}: loads"),
            Err(why) => assert!(
                why.contains(c["message"].as_str().expect("a message")),
                "{what}: {why}"
            ),
        }
    }
    assert!(held > 0, "the law names refused cases of the id group");
}

/// A path variable the table never declares has no declared type, so the
/// row law refuses it on the read of the account of an id: the segment
/// stands alone in the path and the table's variables name it none, and
/// the load answers with the reason of the rule that holds it.
#[test]
fn the_fit_refuses_an_undeclared_variable_on_the_account_read_by_id() {
    let all = super::replay_tests::json(ACCOUNT_READS, tehas_core::call::store_failed);
    let cases = all["refused_undeclared"]
        .as_array()
        .expect("a list of cases");
    assert_eq!(cases.len(), 1, "the law names one undeclared case");
    for c in cases {
        assert_eq!(c["group"].as_str(), Some("id"), "a case of the id group");
        let what = c["case"].as_str().expect("a case");
        let table = table_file(&[c["route"].to_string()], &[]);
        match load(&table, None, &corpus_reach(), Some(REPO)) {
            Ok(_) => panic!("{what}: loads"),
            Err(why) => assert!(
                why.contains(c["message"].as_str().expect("a message")),
                "{what}: {why}"
            ),
        }
    }
}

/// An exact route equals its row, and one named by a port method outside
/// every row of its place is refused: the rows are the routes the method
/// may send, and a method naming a route no row of the place carries
/// leaves the table refused with the method named.
#[test]
fn an_exact_route_is_refused_outside_its_methods() {
    let route = laws_doc("account_of_id_b");
    let table = table_file(&[route], &[("code-host.other", &["AccountOfId"])]);
    let why = load(&table, None, &corpus_reach(), Some(REPO)).expect_err("outside the row");
    assert!(why.contains("gives no row to code-host.other"), "{why}");
}

/// The table of the credential law: one origin of `credential`, its host
/// the data's own, and the three reads of the repository and the two
/// accounts, each method of `credential` too and of no writes.
fn credentialed_reads(credential: &str) -> Table {
    let all = super::replay_tests::json(ACCOUNT_READS, tehas_core::call::store_failed);
    let held = &all["credential"];
    let routes: Vec<String> = held["routes"]
        .as_array()
        .expect("a list of routes")
        .iter()
        .map(|r| r.to_string().replace("@C@", credential))
        .collect();
    let methods: Vec<String> = held["methods"]
        .as_array()
        .expect("a list of methods")
        .iter()
        .map(|m| {
            format!(
                "\"{}\": {{\"credential\": \"{credential}\", \"writes\": 0, \"operations\": [\"{}\"]}}",
                m["name"].as_str().expect("a port"),
                m["operation"].as_str().expect("an operation")
            )
        })
        .collect();
    let origin = &held["origin"];
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"{}\", \"host\": \"{}\", \"credential\": \"{credential}\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        origin["id"].as_str().expect("an id"),
        origin["host"].as_str().expect("a host"),
        routes.join(", "),
        methods.join(", ")
    );
    let class = match credential {
        "factory" => tehas_ports::Class::Factory,
        "person" => tehas_ports::Class::Person,
        _ => tehas_ports::Class::None,
    };
    load(&table, None, &provider(class), Some(REPO))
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
    let all = super::replay_tests::json(ACCOUNT_READS, tehas_core::call::store_failed);
    let held = &all["credential"];
    let cases = held["cases"].as_array().expect("a list of cases");
    let no = given(&[]);
    let ask_under = |d: &mut Data, port: &str, req: wh::Outbound| {
        d.enter(
            Some((port, &no as &dyn Fn(&str) -> Option<Vec<String>>)),
            At::new(now_secs() + 30),
        );
        wh::Host::request(d, req)
    };
    let outbound = |c: &serde_json::Value| {
        let req = &c["request"];
        wh::Outbound {
            origin: held["origin"]["id"].as_str().expect("an id").to_string(),
            method: req["method"].as_str().expect("a method").to_string(),
            path: req["path"].as_str().expect("a path").to_string(),
            args: req["args"]
                .as_array()
                .expect("a list of arguments")
                .iter()
                .map(|a| {
                    let a = a.as_array().expect("a pair");
                    (
                        a[0].as_str().expect("a name").to_string(),
                        a[1].as_str().expect("a value").to_string(),
                    )
                })
                .collect(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    };
    let refused = Err(wh::Error::Unavailable(w::Sent::No));
    let seen = Seen::default();
    let mut d = data(Some(credentialed_reads("factory")), &seen);
    let answers: Vec<Result<wh::Answer, wh::Error>> = cases
        .iter()
        .map(|c| ask_under(&mut d, c["port"].as_str().expect("a port"), outbound(c)))
        .collect();
    assert_eq!(
        answers[0], refused,
        "the repository read is held by a credential the host cannot have"
    );
    assert_eq!(
        answers[1], refused,
        "the account of an id answers as the refused repository read"
    );
    assert_eq!(
        answers[2], refused,
        "the account of a login answers as the refused repository read"
    );
    assert!(seen.all().is_empty(), "nothing left the host");
    let seen = Seen::default();
    let mut d = data(Some(credentialed_reads("none")), &seen);
    for c in cases {
        let got = ask_under(&mut d, c["port"].as_str().expect("a port"), outbound(c));
        assert!(got.is_ok(), "the read of no credential sends: {got:?}");
    }
    let url = format!(
        "https://{}",
        held["origin"]["host"].as_str().expect("a host")
    );
    let paths: Vec<String> = seen.all().into_iter().map(|(url, _)| url).collect();
    let want: Vec<String> = cases
        .iter()
        .map(|c| format!("{url}{}", c["sends"].as_str().expect("a path")))
        .collect();
    assert_eq!(paths, want, "each read leaves the host on its own path");
}

/// The credential ports' own row, as the published table gives it, held
/// to its five bounds by the reader: taken figures of the ports'
/// operation. Every route of a ports' operation leaves the plan with
/// it, so the method's one working route rides a component operation
/// of its own — an ordinary read the call goes on making. One table
/// for the three laws of the host's wall.
fn ports_pair() -> Table {
    let routes = vec![
        rest_vars(
            "credentials.probe",
            "GET",
            lock(),
            &[],
            &[("grant", "number", "taken"), ("code", "code", "taken")],
        ),
        rest("read.comments", "GET", comments(), &[]),
    ];
    let table = table_file(
        &routes,
        &[("credentials.probe", &["credentials.probe", "read.comments"])],
    );
    loaded_with(&table, None, &corpus_reach())
}

/// A table holding a credential ports' own row loads: the reader has
/// admitted it within its bounds, the instance law and the reach fit
/// hold it as every other row, and the host starts on it whole.
#[test]
fn a_ports_row_loads() {
    let t = ports_pair();
    assert!(
        t.methods.contains_key("credentials.probe"),
        "the method of the ports' operation stands"
    );
}

/// The host leaves such a row out of every call: it stands in no
/// method's routes, and the component's request for its path is refused
/// as one off the call's routes, the factory's credential never on it.
#[test]
fn a_ports_row_is_in_no_call() {
    let t = ports_pair();
    let hidden = lock();
    for (name, m) in &t.methods {
        assert!(
            m.routes.iter().all(|p| p.route.path != hidden),
            "{name}: a ports' row stands in no route",
        );
    }
    let call = t
        .call("credentials.probe", &given(&[]))
        .expect("the component route answers");
    assert_eq!(call.routes.len(), 1, "the component route alone");
    assert_eq!(call.routes[0].path, comments(), "the component read");
    assert_eq!(
        call.credential,
        tehas_adapter_api::http::grant::Credential::None,
        "no credential of the factory on the call",
    );
}

/// The method's component route goes on working: the call it makes is
/// whole, and the gate granted the table's origins begins it. Only a
/// ports' operation loses its routes, and this route names another.
#[test]
fn a_ports_method_keeps_its_other_route() {
    let t = ports_pair();
    let call = t
        .call("credentials.probe", &given(&[]))
        .expect("the method still calls");
    begins_whole(&t, call);
}

/// As [`cred_rest`], with `vars` each `(name, ty, source)` beside the
/// instance's two words.
fn cred_rest_vars(
    operation: &str,
    method: &str,
    path: &str,
    credential: &str,
    vars: &[(&str, &str, &str)],
) -> String {
    let mut all: Vec<String> = vec![
        "{\"name\": \"owner\", \"ty\": \"login\", \"source\": \"instance\"}".to_string(),
        "{\"name\": \"repo\", \"ty\": \"login\", \"source\": \"instance\"}".to_string(),
    ];
    for (n, ty, src) in vars {
        all.push(format!(
            "{{\"name\": \"{n}\", \"ty\": \"{ty}\", \"source\": \"{src}\"}}"
        ));
    }
    format!(
        "{{\"operation\": \"{operation}\", \"kind\": \"rest\", \"method\": \"{method}\", \
         \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [], \"pools\": [\"calls\"], \
         \"credential\": \"{credential}\", \"variables\": [{}]}}",
        all.join(", ")
    )
}

/// The whole of the credential ports' routes stand: the one asking by
/// the App's credential with a word the gate has no type of, as the
/// installation question has it, and the one naming the group question
/// with the component's word as its argument. The reader admits them,
/// the instance law and the fit hold them as every other row, and the
/// host leaves each out of the plan: no call of the component carries
/// them, the methods of the ports stand, and the component read each
/// method also names goes on working beside them — a ports' operation
/// loses every route of its own, so the working route rides another
/// operation.
#[test]
fn every_route_of_the_credential_ports_stands_out_of_the_plan() {
    // The laws' reach, not the corpus': its search rule holds a scope
    // of its own, so the instance word the rows below bind is in no
    // other list.
    let mut reach = cred_reach();
    let mut app_row = cred_row(lock(), tehas_ports::Class::App);
    app_row.methods = vec!["credentials.installation".to_string()];
    reach.exact.push(app_row);
    let routes = vec![
        cred_rest_vars(
            "credentials.installation",
            "GET",
            lock(),
            "app",
            &[("name", "word", "instance")],
        ),
        cred_rest("read.installations", "GET", comments(), "none"),
        cred_rest_vars(
            "credentials.group",
            "GET",
            lock(),
            "none",
            &[("who", "login", "argument")],
        ),
        cred_rest("read.groups", "GET", comments(), "none"),
    ];
    let table = cred_table(
        &routes,
        &[
            (
                "credentials.installation",
                "none",
                0,
                &["credentials.installation", "read.installations"],
            ),
            (
                "credentials.group",
                "none",
                0,
                &["credentials.group", "read.groups"],
            ),
        ],
    );
    let t = loaded_with(&table, None, &reach);
    for name in ["credentials.installation", "credentials.group"] {
        let m = t.methods.get(name).expect("the ports' method stands");
        assert!(
            m.routes.iter().all(|p| p.route.path != lock()),
            "{name}: the ports' route stands in no call",
        );
    }
    let call = t
        .call("credentials.group", &given(&[]))
        .expect("the component read of the group question answers");
    assert_eq!(call.routes.len(), 1, "the component route alone");
    assert_eq!(call.routes[0].path, comments(), "the component read");
}

/// A rest route of `credential` under the laws' root: the instance's
/// two words fill the path, and nothing else the route takes.
fn cred_rest(operation: &str, method: &str, path: &str, credential: &str) -> String {
    format!(
        "{{\"operation\": \"{operation}\", \"kind\": \"rest\", \"method\": \"{method}\", \
         \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [], \"pools\": [\"calls\"], \
         \"credential\": \"{credential}\", \"variables\": [{{\"name\": \"owner\", \"ty\": \
         \"login\", \"source\": \"instance\"}}, {{\"name\": \"repo\", \"ty\": \"login\", \
         \"source\": \"instance\"}}]}}"
    )
}

/// A table of `routes` on a flagged origin, its port methods each
/// `(name, credential, writes, operations)`.
fn cred_table(routes: &[String], methods: &[(&str, &str, u32, &[&str])]) -> String {
    let methods: Vec<String> = methods
        .iter()
        .map(|(m, cred, writes, ops)| {
            let ops: Vec<String> = ops.iter().map(|o| quoted(o)).collect();
            format!(
                "\"{m}\": {{\"credential\": \"{cred}\", \"writes\": {writes}, \"operations\": [{}]}}",
                ops.join(", ")
            )
        })
        .collect();
    format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \
         \"credential\": \"factory\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        methods.join(", ")
    )
}

/// A row of the credential `credential` of the GET place `path`: the
/// walk finds it by origin, method, path and word alike, and it holds
/// the instance's two words as the laws' routes give them.
fn cred_row(path: &str, credential: tehas_ports::Class) -> tehas_ports::Exact {
    let mut vars = BTreeMap::new();
    for word in ["owner", "repo"] {
        vars.insert(
            word.to_string(),
            tehas_ports::Var {
                ty: "login".to_string(),
                source: tehas_ports::Source::Instance,
                after: None,
            },
        );
    }
    tehas_ports::Exact {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        vars,
        keys: BTreeMap::new(),
        body: None,
        credential,
        search: None,
        methods: vec![],
        at: None,
        answer: None,
        app: None,
        grants: None,
        needs: None,
        pages: None,
        form: None,
    }
}

// The token rows of an origin of no credential (tehas-app/tehas-factory
// #5515): the load keeps the factory's credential on such an origin to
// its one exact row, and keeps that row a plain GET that begins with a
// fixed part, or with the project's own words filled by the host.

/// The entry of the token-row laws: the laws' one origin, given no
/// credential by the entry and none by the table.
fn none_origins() -> Vec<vetted::Origin> {
    vec![vetted::Origin {
        id: "api".to_string(),
        host: "api.example.com".to_string(),
        credential: false,
    }]
}

/// A table of `routes` on an origin the table gives no credential, its
/// port methods each `(name, credential, writes, operations)`.
fn none_table(routes: &[String], methods: &[(&str, &str, u32, &[&str])]) -> String {
    let methods: Vec<String> = methods
        .iter()
        .map(|(m, cred, writes, ops)| {
            let ops: Vec<String> = ops.iter().map(|o| quoted(o)).collect();
            format!(
                "\"{m}\": {{\"credential\": \"{cred}\", \"writes\": {writes}, \"operations\": [{}]}}",
                ops.join(", ")
            )
        })
        .collect();
    format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \
         \"credential\": \"none\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        methods.join(", ")
    )
}

/// A row of the credential `credential` of the GET place `path` on the
/// origin of no credential: `vars` are each `(name, ty, source)`.
fn none_row(
    path: &str,
    credential: tehas_ports::Class,
    methods: &[&str],
    vars: &[(&str, &str, &str)],
) -> tehas_ports::Exact {
    let mut held = BTreeMap::new();
    for (name, ty, source) in vars {
        held.insert(
            name.to_string(),
            tehas_ports::Var {
                ty: (*ty).to_string(),
                source: match *source {
                    "instance" => tehas_ports::Source::Instance,
                    "argument" => tehas_ports::Source::Argument,
                    _ => tehas_ports::Source::Adapter,
                },
                after: None,
            },
        );
    }
    tehas_ports::Exact {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        vars: held,
        keys: BTreeMap::new(),
        body: None,
        credential,
        search: None,
        methods: methods.iter().map(|m| m.to_string()).collect(),
        at: None,
        answer: None,
        app: None,
        grants: None,
        needs: None,
        pages: None,
        form: None,
    }
}

/// The empty table of the laws' origin loaded against `reach`: why it
/// is refused, or None where the rows stand.
fn rows_load(reach: &tehas_ports::Reach) -> Option<String> {
    // The schema takes one or more routes, so one plain read of no word
    // stands beside the rows under test, with its own row to carry it:
    // it speaks for none of the laws and only lets the table load.
    let mut held = reach.clone();
    held.exact.push(none_row(
        "/files/plain",
        tehas_ports::Class::None,
        &["code-host.read_assets"],
        &[],
    ));
    load_at(
        &none_table(
            &[
                "{\"operation\": \"assets.read\", \"kind\": \"rest\", \"method\": \"GET\", \
                \"path\": \"/files/plain\", \"origin\": \"api\", \"keys\": [], \
                \"pools\": [\"calls\"], \"credential\": \"none\", \"variables\": []}"
                    .to_string(),
            ],
            &[("code-host.read_assets", "none", 0, &["assets.read"])],
        ),
        None,
        &all_ops(),
        &none_origins(),
        &held,
        Some(REPO),
    )
    .err()
}

/// The route of a port method `operation` of the credential `credential`
/// at `path`, on the origin of no credential.
fn none_rest(operation: &str, path: &str, credential: &str) -> String {
    format!(
        "{{\"operation\": \"{operation}\", \"kind\": \"rest\", \"method\": \"GET\", \
         \"path\": \"{path}\", \"origin\": \"api\", \"keys\": [], \"pools\": [\"calls\"], \
         \"credential\": \"{credential}\", \"variables\": [{{\"name\": \"owner\", \"ty\": \
         \"login\", \"source\": \"instance\"}}, {{\"name\": \"repo\", \"ty\": \"login\", \
         \"source\": \"instance\"}}, {{\"name\": \"no\", \"ty\": \"number\", \"source\": \
         \"adapter\"}}]}}"
    )
}

/// The place of the token row of the laws, and the table and reach that
/// carry it: the setup the load law and the stranger law share.
const TOKEN_ROW_PATH: &str = "/repos/{owner}/{repo}/assets/{no}";

/// The token row of the laws at its place, of the word `word`, naming
/// the port methods `methods`: the host fills the project's two words,
/// the plugin's own number is the adapter's.
fn token_row(word: tehas_ports::Class, methods: &[&str]) -> tehas_ports::Exact {
    none_row(
        TOKEN_ROW_PATH,
        word,
        methods,
        &[
            ("owner", "login", "instance"),
            ("repo", "login", "instance"),
            ("no", "number", "adapter"),
        ],
    )
}

/// The laws' token-row table and the reach that carries its row.
fn token_row_laws() -> (String, tehas_ports::Reach) {
    let table = none_table(
        &[none_rest("assets.read", TOKEN_ROW_PATH, "factory")],
        &[("code-host.read_assets", "factory", 0, &["assets.read"])],
    );
    let mut reach = cred_reach();
    reach.exact.push(token_row(
        tehas_ports::Class::Factory,
        &["code-host.read_assets"],
    ));
    (table, reach)
}

/// The laws' table loaded on the laws' documents, origins and repository.
fn none_load(table: &str, reach: &tehas_ports::Reach) -> Result<Table, String> {
    load_at(table, None, &all_ops(), &none_origins(), reach, Some(REPO))
}

/// A route of the factory credential on the origin of no credential
/// loads on an exact row of its own word, and without it the load
/// refuses the table: the root law never carries that credential there.
#[test]
fn a_factory_route_of_an_origin_of_none_stands_on_its_exact_row_alone() {
    let (table, reach) = token_row_laws();
    // The row of its own word: the table loads.
    none_load(&table, &reach)
        .unwrap_or_else(|why| panic!("the row of its own word carries the route: {why}"));

    // No row at all at its place: refused.
    let reach = cred_reach();
    let why = match none_load(&table, &reach) {
        Ok(_) => panic!("the root law must not carry the route"),
        Err(why) => why,
    };
    assert!(
        why.contains("a route of the factory credential on an origin the table gives no credential has no exact row of its own"),
        "{why}"
    );

    // A row of another word at its place is no row of the route: refused
    // the same, beside its neighbour on the same origin.
    let mut reach = cred_reach();
    reach.exact.push(token_row(
        tehas_ports::Class::None,
        &["code-host.read_assets"],
    ));
    let why = match none_load(&table, &reach) {
        Ok(_) => panic!("a row of the neighbour's word carries no token"),
        Err(why) => why,
    };
    assert!(
        why.contains("a route of the factory credential on an origin the table gives no credential has no exact row of its own"),
        "{why}"
    );

    // A row at its place of the right word and path that names another
    // method of the port in its list is no row of the route either: the
    // load reads the methods, not the path alone, and the route's own
    // method stands outside it.
    let mut reach = cred_reach();
    reach.exact.push(token_row(
        tehas_ports::Class::Factory,
        &["code-host.list_assets"],
    ));
    let why = match none_load(&table, &reach) {
        Ok(_) => panic!("a row naming another method of the port carries no token for this route"),
        Err(why) => why,
    };
    // The refusal is the naming of the route, which predates this unit:
    // no row of the place names the method the route is read by, so the
    // load refuses the table before any word of the token is asked.
    assert!(
        why.contains("gives no row to code-host.read_assets"),
        "{why}"
    );
}

/// A row of the factory credential on an origin the table gives no
/// credential begins with a fixed part, or with the project's owner and
/// name filled by the host, both, in that order: a row that begins with
/// a value of the plugin, or with the host-filled owner alone, is
/// refused with the table.
#[test]
fn a_token_row_begins_fixed_or_with_the_projects_own_words() {
    let row_of = |path: &str, vars: &[(&str, &str, &str)]| {
        let mut reach = cred_reach();
        reach.exact.push(none_row(
            path,
            tehas_ports::Class::Factory,
            &["code-host.read_assets"],
            vars,
        ));
        rows_load(&reach)
    };
    // A fixed first part stands, and so do the instance's two words in
    // their order.
    for (path, vars) in [
        ("/files/{no}", vec![("no", "number", "argument")]),
        (
            "/{owner}/{repo}/assets/{no}",
            vec![
                ("owner", "login", "instance"),
                ("repo", "login", "instance"),
                ("no", "number", "argument"),
            ],
        ),
        (
            "/{owner}/{name}/assets/{no}",
            vec![
                ("owner", "login", "instance"),
                ("name", "login", "instance"),
                ("no", "number", "argument"),
            ],
        ),
    ] {
        assert_eq!(row_of(path, &vars), None, "{path} begins as the law allows");
    }
    let begins_why =
        "begins with a fixed part, or with the project's owner and name filled by the host";
    // A value of the plugin opens the row: refused.
    let why = row_of(
        "/{who}/assets/{no}",
        &[("who", "login", "argument"), ("no", "number", "argument")],
    )
    .expect("a row that opens with a value of the plugin is refused");
    assert!(why.contains(begins_why), "{why}");
    // And so is a row that opens with the host-filled owner alone.
    let why = row_of(
        "/{owner}/assets/{no}",
        &[("owner", "login", "instance"), ("no", "number", "argument")],
    )
    .expect("a row that opens with the host-filled owner alone is refused");
    assert!(why.contains(begins_why), "{why}");
    // The two places stand on their own words: the project's name is
    // not the owner, in either order, and the owner twice is no pair.
    let why = row_of(
        "/{name}/{owner}/assets/{no}",
        &[
            ("name", "login", "instance"),
            ("owner", "login", "instance"),
            ("no", "number", "argument"),
        ],
    )
    .expect("the owner's place may not be filled by the project's name");
    assert!(why.contains(begins_why), "{why}");
    let why = row_of(
        "/{owner}/{owner}/assets/{no}",
        &[("owner", "login", "instance"), ("no", "number", "argument")],
    )
    .expect("the owner's word spoken twice is no pair");
    assert!(why.contains(begins_why), "{why}");
}

/// A row of the factory credential on an origin the table gives no
/// credential is a plain GET: another method, a query key or a body
/// refuses the table.
#[test]
fn a_token_row_is_a_plain_get_of_no_key_and_no_body() {
    // Another method: the row's method alone says it, so the load
    // reads the row whole beside its own path.
    let mut reach = cred_reach();
    let mut post = none_row(
        "/files/{no}",
        tehas_ports::Class::Factory,
        &["code-host.read_assets"],
        &[("no", "number", "argument")],
    );
    post.method = "POST".to_string();
    reach.exact.push(post);
    let why = rows_load(&reach).expect("the row is refused with the table");
    assert!(why.contains("is a GET alone"), "{why}");

    let mut reach = cred_reach();
    let mut keyed = none_row(
        "/files/{no}",
        tehas_ports::Class::Factory,
        &["code-host.read_assets"],
        &[("no", "number", "argument")],
    );
    keyed.keys.insert("page".to_string(), "number".to_string());
    reach.exact.push(keyed);
    let why = rows_load(&reach).expect("the row is refused with the table");
    assert!(
        why.contains("takes no query key and carries no body"),
        "{why}"
    );

    let mut reach = cred_reach();
    let mut bodied = none_row(
        "/files/{no}",
        tehas_ports::Class::Factory,
        &["code-host.read_assets"],
        &[("no", "number", "argument")],
    );
    bodied.body = Some(tehas_ports::Shape::Map(BTreeMap::new()));
    reach.exact.push(bodied);
    let why = rows_load(&reach).expect("the row is refused with the table");
    assert!(
        why.contains("takes no query key and carries no body"),
        "{why}"
    );
}

#[derive(Clone, Default)]
struct Rode(Arc<std::sync::Mutex<Vec<(bool, tehas_adapter_api::http::grant::Credential)>>>);
impl Wire for Rode {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.0
            .lock()
            .expect("one lock")
            .push((out.credential.is_some(), out.class));
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: b"{}".to_vec(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The host bares a stranger's call before the gate sees it, and the
/// gate sends every hop of a bared call bare: driven through the host,
/// the stranger's read that fits the token row leaves bare
/// (tehas-app/tehas-factory#5515).
#[test]
fn a_strangers_read_of_the_token_row_leaves_the_host_bare() {
    use super::{now_secs, Data};
    use tehas_adapter_api::bindings::tehas::adapter::http as wh;
    use tehas_adapter_api::blobs::Given;
    use tehas_adapter_api::http::grant::Credential as Class;
    let (table, reach) = token_row_laws();
    let table = none_load(&table, &reach).expect("the table loads");
    let rode = Rode::default();
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(table)),
        Box::new(rode.clone()),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    d.stranger(true);
    let no = given(&[]);
    d.enter(
        Some((
            "code-host.read_assets",
            &no as &dyn Fn(&str) -> Option<Vec<String>>,
        )),
        tehas_ports::At::new(now_secs() + 30),
    );
    let got = wh::Host::request(
        &mut d,
        wh::Outbound {
            origin: "api".to_string(),
            method: "GET".to_string(),
            path: TOKEN_ROW_PATH.to_string(),
            args: vec![("no".to_string(), "7".to_string())],
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        },
    );
    assert!(got.is_ok(), "the stranger's read of the row sends: {got:?}");
    assert_eq!(
        rode.0.lock().expect("one lock").clone(),
        vec![(false, Class::None)],
        "the read left the host once, with no token and no factory class"
    );
}

/// The standing ask of a stranger's handle plans nothing: the host
/// begins that call with no route and no credential, so no request of
/// the pair can ever leave it (tehas-app/tehas-factory#5243).
#[test]
fn a_strangers_standing_ask_begins_with_no_plan() {
    use super::{now_secs, Data};
    use tehas_adapter_api::blobs::Given;
    use tehas_adapter_api::http::grant::Credential;
    let (account, permission) = standing_routes();
    let table = cred_table(
        &[account, permission],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_account", "identity.standing_permission"],
        )],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        STANDING_ACCOUNT_PATH,
        tehas_ports::Source::Argument,
    ));
    reach
        .exact
        .push(standing_permission_row(STANDING_PERMISSION_PATH));
    let table = load(&table, None, &reach, Some(REPO)).expect("the standing pair loads");
    let mut d = Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(table)),
        Box::new(Rode::default()),
        &[],
        Desk::new(limits().renew),
    )
    .expect("the data starts");
    d.stranger(true);
    let args = given(&[("who", &["7"])]);
    d.enter(
        Some((
            "identity.standing",
            &args as &dyn Fn(&str) -> Option<Vec<String>>,
        )),
        tehas_ports::At::new(now_secs() + 30),
    );
    let held = d.last.expect("the call is held");
    assert!(
        held.routes.is_empty(),
        "a stranger's standing ask plans no route: {held:?}"
    );
    assert_eq!(held.credential, Credential::None, "and no credential");
}

/// The reach of the credential laws: the provider's, its search rule
/// holding a scope of its own. The laws' rows bind the instance's word
/// `repo`, a word the entry's own rule keeps clear of the rows' words;
/// the rule's exemptions for the search's key and order stand as they
/// do in the corpus.
fn cred_reach() -> tehas_ports::Reach {
    let mut reach = corpus_reach();
    if let Some(s) = reach.search.as_mut() {
        s.scope = "changes".to_string();
    }
    reach
}

/// Why the table of `table` and `reach` is refused, for the laws'
/// repository, on the laws' own documents and origins.
fn refused_at(table: &str, reach: &tehas_ports::Reach) -> String {
    match load(table, None, reach, Some(REPO)) {
        Ok(_) => panic!("the table loads:\n{table}"),
        Err(why) => why,
    }
}

/// The row of a route is the row of its origin, its method, its path
/// AND its credential. A route of the factory's credential, or of the
/// person's, at a place whose rows wear no word of its own goes on to
/// the root law, as any route under a root: it never gets that row, and
/// the table loads.
#[test]
fn a_route_at_the_place_of_anothers_word_goes_on_to_the_root() {
    for word in ["factory", "person", "none"] {
        let mut reach = cred_reach();
        let row_word = if word == "factory" || word == "none" {
            tehas_ports::Class::Taken
        } else {
            tehas_ports::Class::App
        };
        let mut row = cred_row("/repos/{owner}/{repo}/preview", row_word);
        // A row of the taken or app word is a credential row: its
        // methods are credentials methods alone. The route beside it
        // wears no such word, so the row is never its row.
        row.methods = vec!["credentials.standing".to_string()];
        reach.exact.push(row);
        let table = cred_table(
            &[cred_rest(
                "issues.preview",
                "GET",
                "/repos/{owner}/{repo}/preview",
                word,
            )],
            &[("tickets.issues_preview", word, 0, &["issues.preview"])],
        );
        load(&table, None, &reach, Some(REPO))
            .unwrap_or_else(|why| panic!("the root law answers the {word} route: {why}"));
    }
}

/// A route of the App's credential or of the taken one has no row of
/// its own and is refused, under a root as elsewhere: the two words of
/// the credential ports stand on an exact row of their own word alone.
#[test]
fn an_app_or_taken_route_of_no_row_of_its_own_is_refused() {
    let reach = corpus_reach();
    let why = refused_at(
        &cred_table(
            &[cred_rest(
                "credentials.mint",
                "POST",
                "/repos/{owner}/{repo}/mint",
                "app",
            )],
            &[("credentials.mint", "app", 1, &["credentials.mint"])],
        ),
        &reach,
    );
    assert!(
        why.contains(
            "a route of the app credential has no row of its own, under a root as elsewhere"
        ),
        "{why}"
    );
    let why = refused_at(
        &cred_table(
            &[cred_rest(
                "identity.standing",
                "GET",
                "/repos/{owner}/{repo}/standing",
                "taken",
            )],
            &[(
                "identity.identity_standing",
                "taken",
                0,
                &["identity.standing"],
            )],
        ),
        &reach,
    );
    assert!(
        why.contains(
            "a route of the taken credential has no row of its own, under a root as elsewhere"
        ),
        "{why}"
    );
}

/// Where rows of the route's own credential stand at its place, one of
/// them must equal the route whole: such rows stand and none equals it,
/// the table is refused with the reason of the nearest, and no route
/// slips past a row that shares its place by taking the root law
/// instead. One row of the place equal to the route is enough, as the
/// bot row and the group row of one word each answer their own route.
#[test]
fn a_route_of_the_rows_place_must_equal_one_of_them_whole() {
    let table = cred_table(
        &[cred_rest(
            "issues.preview",
            "GET",
            "/repos/{owner}/{repo}/preview",
            "none",
        )],
        &[("tickets.issues_preview", "none", 0, &["issues.preview"])],
    );
    // A row of the route's word stands at its place and is apart on a
    // variable: the table is refused with that reason, root law unused.
    let mut reach = cred_reach();
    let mut row = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    row.vars
        .get_mut("owner")
        .expect("the row holds the word")
        .ty = "number".to_string();
    reach.exact.push(row);
    let why = refused_at(&table, &reach);
    assert!(
        why.contains("the route and the row are apart on its kind and source"),
        "{why}"
    );
    // And where one of the rows of the place equals the route whole,
    // the other may stand beside it apart: the fit found the equal row.
    let mut reach = cred_reach();
    let mut equal = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    equal.methods = vec!["tickets.issues_preview".to_string()];
    reach.exact.push(equal);
    let mut other = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    other
        .vars
        .get_mut("owner")
        .expect("the row holds the word")
        .ty = "number".to_string();
    other.methods = vec!["tickets.other".to_string()];
    reach.exact.push(other);
    load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("one whole row of the place answers: {why}"));
}

/// The passing over belongs to a route that binds a taken or holder
/// value, never to the word on the route's credential: a ticket method
/// that names a route of the app credential which holds no such value —
/// the installations place, where every word is the instance's own —
/// is refused by the fit, for the host plans and sends that route. The
/// very route with a taken figure in its path goes on: there the name
/// is passed over, and the row answers with the credentials method it
/// rests on.
#[test]
fn a_ticket_method_naming_the_installations_route_is_refused() {
    // The installations kind: an app route of no taken figure, its own
    // row, and a ticket method that names it outside the row.
    let table = cred_table(
        &[cred_rest(
            "tickets.preview",
            "GET",
            "/repos/{owner}/{repo}/preview",
            "app",
        )],
        &[("tickets.preview", "factory", 0, &["tickets.preview"])],
    );
    let mut reach = cred_reach();
    let mut row = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::App);
    row.methods = vec!["credentials.app".to_string()];
    reach.exact.push(row);
    let why = refused_at(&table, &reach);
    assert!(
        why.contains("the table is refused: api GET /repos/{owner}/{repo}/preview gives no row to tickets.preview"),
        "{why}"
    );
    // The same route with a taken figure in its path is the credential
    // ports' own: the name passes over, the row holds the route whole,
    // and the credentials method it names rests the read.
    let binds = concat!(
        r#"{"operation": "tickets.preview", "kind": "rest", "method": "GET", "#,
        r#""path": "/repos/{owner}/{repo}/preview/{account-login}", "origin": "api", "#,
        r#""keys": [], "pools": ["calls"], "credential": "taken", "#,
        r#""variables": [{"name": "owner", "ty": "login", "source": "instance"}, "#,
        r#"{"name": "repo", "ty": "login", "source": "instance"}, "#,
        r#"{"name": "account-login", "ty": "login", "source": "taken"}]}"#
    )
    .to_string();
    let table = cred_table(
        &[binds],
        &[("tickets.preview", "factory", 0, &["tickets.preview"])],
    );
    let mut reach = cred_reach();
    let mut row = cred_row(
        "/repos/{owner}/{repo}/preview/{account-login}",
        tehas_ports::Class::Taken,
    );
    row.methods = vec!["credentials.standing".to_string()];
    row.vars.insert(
        "account-login".to_string(),
        tehas_ports::Var {
            ty: "login".to_string(),
            source: tehas_ports::Source::Taken,
            after: None,
        },
    );
    reach.exact.push(row);
    load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("the name passes over for the bound kind alone: {why}"));
}

/// Every port method that names the route stands in one of the rows of
/// the route: the methods of the component are read together across the
/// rows of one place, so the standing read may ride its own row alone,
/// beside the row that holds the rest. A method none of the rows names
/// is refused with the method named.
#[test]
fn the_methods_naming_a_route_stand_across_its_rows() {
    let table = cred_table(
        &[cred_rest(
            "issues.preview",
            "GET",
            "/repos/{owner}/{repo}/preview",
            "none",
        )],
        &[
            ("tickets.issues_preview", "none", 0, &["issues.preview"]),
            ("tickets.standing", "none", 0, &["issues.preview"]),
        ],
    );
    // The rows of one place may divide the names: the standing read
    // rides its own row alone beside the row that holds the preview,
    // the variables and keys of both rows the route's own.
    let mut reach = cred_reach();
    let mut first = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    first.methods = vec!["tickets.issues_preview".to_string()];
    load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("no row of the place yet: {why}"));
    let mut alone = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    alone.methods = vec!["tickets.standing".to_string()];
    reach.exact.push(first);
    reach.exact.push(alone);
    load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("the divided rows answer together: {why}"));
    // A method of the route that no row of it names is refused with the
    // method named.
    let mut reach = cred_reach();
    let mut first = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    first.methods = vec!["tickets.issues_preview".to_string()];
    reach.exact.push(first);
    let why = refused_at(&table, &reach);
    assert!(
        why.contains("the table is refused: api GET /repos/{owner}/{repo}/preview gives no row to tickets.standing"),
        "{why}"
    );
}

/// Two rows of one place stand when their methods are apart: under one
/// credential, the standing read beside the assignable, and across two
/// credentials, each row naming its own method alone — a call finds its
/// row by its method, so methods apart answer whoever the rows wear.
/// The refusal side, one method named by two rows of one place whatever
/// their credentials, stands in the reach's own law,
/// `a_method_at_one_place_under_two_credentials_is_refused`.
#[test]
fn two_rows_of_one_place_and_one_credential_stand_apart_only() {
    // The standing row beside the assignable row stands: same place,
    // same credential, same variables, and their methods are apart.
    let mut reach = cred_reach();
    let mut first = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    first.methods = vec!["tickets.preview".to_string()];
    reach.exact.push(first);
    let mut second = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    second.methods = vec!["tickets.standing".to_string()];
    reach.exact.push(second);
    reach
        .check()
        .unwrap_or_else(|why| panic!("two rows of apart methods stand: {why}"));
    // The same place under two credentials stands when the methods are
    // apart: the read of the assignable under none's word, and the
    // standing read under the person's, each riding its row alone.
    let mut reach = cred_reach();
    let mut mine = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::None);
    mine.methods = vec!["tickets.preview".to_string()];
    reach.exact.push(mine);
    let mut theirs = cred_row("/repos/{owner}/{repo}/preview", tehas_ports::Class::Person);
    theirs.methods = vec!["tickets.standing".to_string()];
    reach.exact.push(theirs);
    reach
        .check()
        .unwrap_or_else(|why| panic!("methods apart across credentials stand: {why}"));
}

/// A route that binds a taken value is never planned. Where a method of
/// the component still names it, as `identity.standing` names the route
/// that binds the caller's standing, the fit passes that name over for
/// this kind of route alone: the row holds the route whole by every
/// other hold and must name at least one credentials method, the read
/// the route rests on. A row of no credentials method is refused.
#[test]
fn a_bound_taken_route_is_passed_over_to_a_credentials_method() {
    // The naming method stands outside the row, as in the published
    // component, and the row names the read the route rests on. The
    // route binds a taken figure in its path: that is the kind the
    // fit never plans, and whose name it passes over.
    let mut reach = cred_reach();
    let mut row = cred_row(
        "/repos/{owner}/{repo}/standing/{account-login}",
        tehas_ports::Class::Taken,
    );
    row.methods = vec!["credentials.standing".to_string()];
    row.vars.insert(
        "account-login".to_string(),
        tehas_ports::Var {
            ty: "login".to_string(),
            source: tehas_ports::Source::Taken,
            after: None,
        },
    );
    reach.exact.push(row);
    let table = cred_table(
        &[concat!(
            r#"{"operation": "identity.standing_permission", "kind": "rest", "#,
            r#""method": "GET", "path": "/repos/{owner}/{repo}/standing/{account-login}", "#,
            r#""origin": "api", "keys": [], "pools": ["calls"], "#,
            r#""credential": "taken", "variables": [{"name": "owner", "ty": "#,
            r#""login", "source": "instance"}, {"name": "repo", "ty": "login", "#,
            r#""source": "instance"}, {"name": "account-login", "ty": "login", "#,
            r#""source": "taken"}]}"#
        )
        .to_string()],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_permission"],
        )],
    );
    load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("the naming is passed over for this kind alone: {why}"));
    // The same route on a row that names no credentials method is
    // refused: a route of this kind may call only the read it rests on.
    let mut reach = cred_reach();
    let mut row = cred_row(
        "/repos/{owner}/{repo}/standing/{account-login}",
        tehas_ports::Class::Taken,
    );
    row.methods = vec!["tickets.standing".to_string()];
    row.vars.insert(
        "account-login".to_string(),
        tehas_ports::Var {
            ty: "login".to_string(),
            source: tehas_ports::Source::Taken,
            after: None,
        },
    );
    reach.exact.push(row);
    let why = refused_at(&table, &reach);
    assert!(
        why.contains(
            "a route that binds a taken or holder value rests on rows naming no credentials method"
        ),
        "{why}"
    );
}

/// The laws' reach beside a row of a tag: the corpus's, with one exact
/// read of a release by its tag word, the component giving the value.
fn tag_reach() -> tehas_ports::Reach {
    let mut reach = corpus_reach();
    reach.exact.push(tehas_ports::Exact {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: "/v9/yards/{mark}".to_string(),
        vars: [(
            "mark".to_string(),
            tehas_ports::Var {
                ty: "tag".to_string(),
                source: tehas_ports::Source::Adapter,
                after: None,
            },
        )]
        .into_iter()
        .collect(),
        keys: Default::default(),
        body: None,
        credential: tehas_ports::Class::None,
        search: None,
        methods: vec!["code-host.mark".to_string()],
        at: None,
        answer: None,
        app: None,
        grants: None,
        needs: None,
        pages: None,
        form: None,
    });
    reach
}

/// The rest read of the laws' release, its variable named of `ty`.
fn tag_route(ty: &str) -> String {
    format!(
        r#"{{"operation": "yards.one", "kind": "rest", "method": "GET", "path": "/v9/yards/{{mark}}", "origin": "api", "pools": ["calls"], "credential": "none", "variables": [{{"name": "mark", "ty": "{ty}", "source": "adapter"}}]}}"#
    )
}

/// As [`tag_route`], with the literal `seg` standing at the row's place.
fn tag_literal_route(seg: &str) -> String {
    format!(
        r#"{{"operation": "yards.one", "kind": "rest", "method": "GET", "path": "/v9/yards/{seg}", "origin": "api", "pools": ["calls"], "credential": "none", "variables": []}}"#
    )
}

/// A table of one route and the method that names it.
fn release_table(route: &str) -> String {
    table_file(&[route.to_string()], &[("code-host.mark", &["yards.one"])])
}

/// A row may name `tag` beside the nine words, and its route must name
/// it for word: the pair loads and the call carries the row's variable
/// as the gate's own type of it, while a route of another kind at the
/// row's place is apart from the row and refused at the load.
#[test]
fn a_row_and_its_route_agree_on_the_tag_word_for_word() {
    let reach = tag_reach();
    let t = load(&release_table(&tag_route("tag")), None, &reach, Some(REPO))
        .expect("the row and its route agree on the word");
    let call = t
        .call("code-host.mark", &given(&[]))
        .expect("the method is routed");
    assert_eq!(call.routes.len(), 1);
    assert_eq!(
        call.routes[0].vars,
        vec![("mark".to_string(), Var::Adapter(Type::Tag))],
        "the row's word is the gate's type of it"
    );
    match load(&release_table(&tag_route("sha")), None, &reach, Some(REPO)) {
        Ok(_) => panic!("a route of another kind loads at the tag row"),
        Err(why) => assert!(why.contains("apart on its kind"), "{why}"),
    }
}

/// The row's place of a tag takes a literal only as a whole tag word: a
/// dot word, a space, a byte no word holds or a segment over the tag's
/// length stands at no row, so its route is refused. A tag word stands
/// as the row it answers.
#[test]
fn a_literal_stands_at_a_tag_place_only_as_a_tag_word() {
    let reach = tag_reach();
    let at = |seg: &str| {
        load(
            &release_table(&tag_literal_route(seg)),
            None,
            &reach,
            Some(REPO),
        )
    };
    assert!(at("v1.2.3").is_ok(), "a whole tag word stands at its row");
    let long = "t".repeat(256);
    for (what, seg) in [
        ("two dots", "v1..2"),
        ("a space", "v1 2"),
        ("a control byte", "v1\\u00012"),
        ("over the length", long.as_str()),
    ] {
        assert!(
            at(seg).is_err(),
            "{what}: a literal that is no tag word stands at the row"
        );
    }
}

/// The host types the row's word before the call: the gate holds the
/// value the component gives for a tag to the type, and a value with a
/// slash, with two dots or none of itself is refused as a path before
/// the request is built, with nothing sent.
#[test]
fn the_gate_refuses_an_unfit_tag_value_before_the_request() {
    use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Host as _, Outbound, Rule};
    let reach = tag_reach();
    let t = load(&release_table(&tag_route("tag")), None, &reach, Some(REPO))
        .expect("the row and its route agree on the word");
    let call = t
        .call("code-host.mark", &given(&[]))
        .expect("the method is routed");
    let grant = Grant::with_reach(
        t.origins.clone(),
        &[],
        &[],
        t.reach.clone().expect("the reach"),
    )
    .expect("the grant is made");
    let mut gate = Gate::new(
        "p",
        "i",
        t.repository.as_deref(),
        grant,
        limits(),
        Unasked,
        Desk::new(limits().renew),
    );
    gate.begin(call, Instant::now() + Duration::from_secs(30), None)
        .expect("the call begins");
    for bad in ["v1/0", "v1..2", ""] {
        let got = gate
            .request(Outbound {
                origin: "api".to_string(),
                method: "GET".to_string(),
                path: "/v9/yards/{mark}".to_string(),
                args: vec![("mark".to_string(), bad.to_string())],
                query: Vec::new(),
                headers: Vec::new(),
                body: None,
            })
            .map(|_| ());
        assert_eq!(
            got,
            Err(Error::Refused(Rule::Path)),
            "{bad:?}: refused before the request is built"
        );
    }
    gate.end();
}

/// The one download row a law makes up: origin `api` of no credential,
/// its method, path, accept and expect size as the law names them (a
/// `None` leaves the word out of the row, a `Some("")` stands it empty),
/// beside the one variable `asset` the component gives. The row carries
/// `operation` alone.
pub(super) fn sink_row(
    operation: &str,
    method: Option<&str>,
    path: Option<&str>,
    accept: Option<&str>,
    size: Option<&str>,
) -> String {
    let mut fields = vec![
        format!("\"operation\": {}", quoted(operation)),
        "\"kind\": \"sink\"".to_string(),
        "\"origin\": \"api\"".to_string(),
        "\"pools\": [\"calls\"]".to_string(),
        "\"credential\": \"none\"".to_string(),
    ];
    let vars = "\"variables\": [{\"name\": \"asset\", \"ty\": \"bigid\", \"source\": \"adapter\"}]"
        .to_string();
    if let Some(m) = method {
        fields.push(format!("\"method\": {}", quoted(m)));
    }
    if let Some(p) = path {
        fields.push(format!("\"path\": {}", quoted(p)));
    }
    if let Some(a) = accept {
        fields.push(format!("\"accept\": {}", quoted(a)));
    }
    if let Some(s) = size {
        fields.push(format!("\"expect_size\": {}", quoted(s)));
    }
    fields.push(vars);
    format!("{{{}}}", fields.join(", "))
}

/// A download row names its four words whole or the table is refused at
/// the load (10.2, tehas-app/tehas-factory#5557): the GET that asks, the
/// path it asks on, the media it accepts and the size it expects. None
/// of them is passed over in silence, for silence is what hid every
/// download from every law: the row of another method, the row of no
/// path, the row of no accept or an empty one, and the row whose size is
/// no plain figure above zero each refuse the load with their missing
/// word named.
#[test]
fn a_download_row_of_a_missing_word_refuses_the_table() {
    let accept = "application/octet-stream";
    let at = "/files/blob.bin/{asset}";
    let good = sink_row(
        "BoardBlob",
        Some("GET"),
        Some(at),
        Some(accept),
        Some("4096"),
    );
    let table = table_file(&[good], &[("code-host.download", &["BoardBlob"])]);
    load(&table, None, &corpus_reach(), Some(REPO)).expect("the row of all four words loads");
    let cases: Vec<(String, &str)> = vec![
        (
            sink_row(
                "BoardBlob",
                Some("POST"),
                Some(at),
                Some(accept),
                Some("4096"),
            ),
            "asks with GET",
        ),
        (
            sink_row("BoardBlob", Some("GET"), None, Some(accept), Some("4096")),
            "names its method and its path",
        ),
        (
            sink_row("BoardBlob", Some("GET"), Some(at), None, Some("4096")),
            "names the media it accepts",
        ),
        (
            sink_row("BoardBlob", Some("GET"), Some(at), Some(""), Some("4096")),
            "names the media it accepts",
        ),
        (
            sink_row("BoardBlob", Some("GET"), Some(at), Some(accept), None),
            "names the size it expects",
        ),
        (
            sink_row("BoardBlob", Some("GET"), Some(at), Some(accept), Some("")),
            "names the size it expects",
        ),
        (
            sink_row("BoardBlob", Some("GET"), Some(at), Some(accept), Some("0")),
            "names the size it expects",
        ),
        (
            sink_row(
                "BoardBlob",
                Some("GET"),
                Some(at),
                Some(accept),
                Some("4096a"),
            ),
            "names the size it expects",
        ),
    ];
    for (route, why) in cases {
        // The row of another method stands under a port mcp does not
        // serve, so the refusal it meets is the download arm's and not
        // the reading port's own.
        let methods = if why == "asks with GET" {
            [("code-host-writes.download", ["BoardBlob"].as_slice())]
        } else {
            [("code-host.download", ["BoardBlob"].as_slice())]
        };
        let table = table_file(&[route], &methods);
        match load(&table, None, &corpus_reach(), Some(REPO)) {
            Ok(_) => panic!("the row loaded, though it {why} in nothing"),
            Err(got) => assert!(got.contains(why), "{why}: {got}"),
        }
    }
}

/// The places of the standing read's two rows on the laws' own words,
/// the words the ports' laws use for the same pair. The load opens for
/// the standing port method and names nothing of its own: no path of a
/// supplier stands in this file, and the check holds whatever place the
/// entry gives the pair (tehas-app/tehas-factory#5243).
const STANDING_ACCOUNT_PATH: &str = "/v9/users/{id}";
const STANDING_PERMISSION_PATH: &str = "/v9/yards/{owner}/sheds/{name}/permissions/{account-login}";

/// The standing pair of the entry in the plugin's shape, at the laws'
/// places (tehas-app/tehas-factory#5243): the account route asks by the id the
/// host fills from the caller's own argument, the permission route binds
/// the taken login the first read filled, and the load reads the pair
/// through the rows of the standing port method alone, leaving both
/// routes out of every plan of the component's call.
#[test]
fn the_standing_pair_of_the_entry_reads_with_the_callers_argument() {
    let (account, permission) = standing_routes();
    let table = cred_table(
        &[account, permission],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_account", "identity.standing_permission"],
        )],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        STANDING_ACCOUNT_PATH,
        tehas_ports::Source::Argument,
    ));
    reach
        .exact
        .push(standing_permission_row(STANDING_PERMISSION_PATH));
    load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("the standing pair of the entry reads: {why}"));
}

/// The rows of the standing pair grant their origin as the credential
/// rows do: the host plans and arms that pair itself, so an origin
/// standing under the pair alone keeps its methods, and the host's own
/// read meets a granted origin where it calls (tehas-app/tehas-factory#5243).
#[test]
fn the_standing_pair_grants_its_origin() {
    let (account, permission) = standing_routes();
    let table = cred_table(
        &[account, permission],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_account", "identity.standing_permission"],
        )],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        STANDING_ACCOUNT_PATH,
        tehas_ports::Source::Argument,
    ));
    reach
        .exact
        .push(standing_permission_row(STANDING_PERMISSION_PATH));
    let t = load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("the standing pair grants its origin: {why}"));
    let origin = t
        .origins
        .iter()
        .find(|o| o.id == "api")
        .expect("the standing pair's origin stands in the grant");
    assert!(!origin.methods.is_empty(), "{:?}", origin.methods);
}

/// The opening is for the standing read's one taken value and nothing
/// else: a row of the standing port method that holds a taken figure
/// beside the login is no longer the standing read's row, and the route
/// resting on it meets the old refusal, the one every other taken value
/// meets under a factory credential (tehas-app/tehas-factory#5243).
#[test]
fn a_taken_figure_beside_the_standing_login_refuses_the_read() {
    let (account, permission) = standing_routes();
    let table = cred_table(
        &[account, permission],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_account", "identity.standing_permission"],
        )],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        STANDING_ACCOUNT_PATH,
        tehas_ports::Source::Argument,
    ));
    let mut row = standing_permission_row(STANDING_PERMISSION_PATH);
    row.vars.insert(
        "login".to_string(),
        tehas_ports::Var {
            ty: "login".to_string(),
            source: tehas_ports::Source::Taken,
            after: None,
        },
    );
    reach.exact.push(row);
    let why = refused_at(&table, &reach);
    assert!(
        why.contains(
            "a route that binds a taken or holder value rests on rows naming no credentials method"
        ),
        "{why}"
    );
}

/// The taken login stands on its row and its route or nowhere: the same
/// route with the login taken under another name is no standing read,
/// and the reader refuses its factory credential as it refuses every
/// other ports' row of that word (tehas-app/tehas-factory#5243).
#[test]
fn a_taken_login_under_another_name_refuses_the_read() {
    let (account, mut permission) = standing_routes();
    permission = permission.replace("\"name\": \"account-login\"", "\"name\": \"who\"");
    let table = cred_table(
        &[account, permission],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_account", "identity.standing_permission"],
        )],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        STANDING_ACCOUNT_PATH,
        tehas_ports::Source::Argument,
    ));
    let mut row = standing_permission_row(STANDING_PERMISSION_PATH);
    let login = row
        .vars
        .remove("account-login")
        .expect("the row binds the login");
    row.vars.insert("who".to_string(), login);
    let path = row.path.replace("{account-login}", "{who}");
    row.path = path;
    reach.exact.push(row);
    let why = refused_at(&table, &reach);
    assert!(
        why.contains("a ports' row carries the factory's or the person's credential"),
        "{why}"
    );
}

/// The opening is by the standing port method and nothing else: the
/// other row of the very place, one that answers no standing port
/// method, keeps its source held to the route's word.
#[test]
fn a_standing_rows_neighbour_keeps_its_source_held() {
    let (route, _) = standing_routes();
    let route = route.replace("\"source\": \"argument\"", "\"source\": \"adapter\"");
    let table = cred_table(
        &[route],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_account"],
        )],
    );
    let mut reach = corpus_reach();
    let mut row = standing_account_row(STANDING_ACCOUNT_PATH, tehas_ports::Source::Argument);
    row.methods = vec!["code-host.account_of_id".to_string()];
    reach.exact.push(row);
    let why = refused_at(&table, &reach);
    assert!(
        why.contains("id: the route and the row are apart on its kind and source"),
        "{why}"
    );
}

/// And a row of the standing port method at another place may not move
/// its source either: only the routes that stand on the standing pair
/// itself read apart from the route's word.
#[test]
fn a_standing_row_of_another_place_keeps_its_source_held() {
    let route = r#"{"operation": "identity.standing_account", "kind": "rest", "method": "GET", "path": "/members-by-id/{id}", "origin": "api", "keys": [], "pools": ["calls"], "credential": "factory", "variables": [{"name": "id", "ty": "bigid", "source": "adapter"}]}"#.to_string();
    let table = cred_table(
        &[route],
        &[(
            "identity.standing",
            "factory",
            0,
            &["identity.standing_account"],
        )],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        "/members-by-id/{id}",
        tehas_ports::Source::Argument,
    ));
    let why = refused_at(&table, &reach);
    assert!(
        why.contains("id: the route and the row are apart on its kind and source"),
        "{why}"
    );
}

/// The place alone names no standing route: a component route that
/// shares the standing account's path is planned like any other read,
/// its first read standing beside the standing pair, whose two routes
/// alone the name of the standing method keeps out of every plan
/// (tehas-app/tehas-factory#5243).
#[test]
fn a_component_route_sharing_the_standing_place_keeps_its_plan() {
    let (account, permission) = standing_routes();
    let shared = format!(
        r#"{{"operation": "identity.user_by_id", "kind": "rest", "method": "GET", "path": "{}", "origin": "api", "keys": [], "pools": ["calls"], "credential": "factory", "variables": [{{"name": "id", "ty": "bigid", "source": "adapter"}}]}}"#,
        STANDING_ACCOUNT_PATH
    );
    let table = cred_table(
        &[account, permission, shared],
        &[
            (
                "identity.standing",
                "factory",
                0,
                &["identity.standing_account", "identity.standing_permission"],
            ),
            (
                "code-host.account_of_id",
                "factory",
                0,
                &["identity.user_by_id"],
            ),
        ],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        STANDING_ACCOUNT_PATH,
        tehas_ports::Source::Argument,
    ));
    reach
        .exact
        .push(standing_permission_row(STANDING_PERMISSION_PATH));
    let mut shared_row = standing_account_row(STANDING_ACCOUNT_PATH, tehas_ports::Source::Adapter);
    shared_row.methods = vec!["code-host.account_of_id".to_string()];
    shared_row.answer = None;
    reach.exact.push(shared_row);
    let t = load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("the route of the shared place keeps its plan: {why}"));
    let m = t
        .methods
        .get("code-host.account_of_id")
        .expect("the component method of the shared place keeps its call");
    assert!(
        m.routes
            .iter()
            .any(|p| p.route.path == STANDING_ACCOUNT_PATH),
        "the shared route stands in its method's routes",
    );
}

/// The frozen collaborator read of the released table shares its place
/// with the standing pair: the row of the pair binds the caller's taken
/// login and is never planned, so it claims that read no more than the
/// read claims it, and the read goes on under the root law as it always
/// did (tehas-app/tehas-factory#5243).
#[test]
fn a_frozen_read_sharing_the_standing_place_loads_under_the_root() {
    let (account, _) = standing_routes();
    let pair_path = "/repos/{owner}/{name}/guardians/{account-login}/reads";
    let frozen = r#"{"operation": "identity.permission", "kind": "rest", "method": "GET", "path": "/repos/{owner}/{repo}/guardians/{login}/reads", "origin": "api", "keys": [], "pools": ["calls"], "credential": "factory", "variables": [{"name": "owner", "ty": "login", "source": "instance"}, {"name": "repo", "ty": "tag", "source": "instance"}, {"name": "login", "ty": "login", "source": "adapter"}]}"#
        .to_string();
    let permission = format!(
        r#"{{"operation": "identity.standing_permission", "kind": "rest", "method": "GET", "path": "{pair_path}", "origin": "api", "keys": [], "pools": ["calls"], "credential": "factory", "variables": [{{"name": "owner", "ty": "login", "source": "instance"}}, {{"name": "name", "ty": "tag", "source": "instance"}}, {{"name": "account-login", "ty": "login", "source": "taken"}}]}}"#
    );
    let table = cred_table(
        &[account, permission, frozen.clone()],
        &[
            (
                "identity.standing",
                "factory",
                0,
                &["identity.standing_account", "identity.standing_permission"],
            ),
            (
                "code-host.may_write",
                "factory",
                0,
                &["identity.permission"],
            ),
        ],
    );
    let mut reach = corpus_reach();
    reach.exact.push(standing_account_row(
        STANDING_ACCOUNT_PATH,
        tehas_ports::Source::Argument,
    ));
    reach.exact.push(standing_permission_row(pair_path));
    let t = load(&table, None, &reach, Some(REPO))
        .unwrap_or_else(|why| panic!("the frozen read keeps its place under the root: {why}"));
    let m = t
        .methods
        .get("code-host.may_write")
        .expect("the component method of the frozen read keeps its call");
    assert!(
        m.routes
            .iter()
            .any(|p| p.route.path.contains("/guardians/")),
        "the frozen read stands in its method's routes",
    );
}

/// The two routes of the standing read in the plugin's shape, at the
/// laws' places (DS7 3.4): the account read asks by the
/// caller's own argument, the permission read binds the login the host took.
fn standing_routes() -> (String, String) {
    let account = format!(
        r#"{{"operation": "identity.standing_account", "kind": "rest", "method": "GET", "path": "{}", "origin": "api", "keys": [], "pools": ["calls"], "credential": "factory", "variables": [{{"name": "id", "ty": "bigid", "source": "argument"}}]}}"#,
        STANDING_ACCOUNT_PATH
    );
    let permission = format!(
        r#"{{"operation": "identity.standing_permission", "kind": "rest", "method": "GET", "path": "{}", "origin": "api", "keys": [], "pools": ["calls"], "credential": "factory", "variables": [{{"name": "owner", "ty": "login", "source": "instance"}}, {{"name": "name", "ty": "tag", "source": "instance"}}, {{"name": "account-login", "ty": "login", "source": "taken"}}]}}"#,
        STANDING_PERMISSION_PATH
    );
    (account, permission)
}

/// The standing read's account row at `path`, its id read from `source`:
/// the host fills the id from the argument and takes the login and the
/// id the answer gives, for the permission row and the comparison.
fn standing_account_row(path: &str, source: tehas_ports::Source) -> tehas_ports::Exact {
    use tehas_ports::reach::{Answer, Member};
    let mut vars = BTreeMap::new();
    vars.insert(
        "id".to_string(),
        tehas_ports::Var {
            ty: "bigid".to_string(),
            source,
            after: None,
        },
    );
    tehas_ports::Exact {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        vars,
        keys: BTreeMap::new(),
        body: None,
        credential: tehas_ports::Class::Factory,
        search: None,
        methods: vec!["identity.standing".to_string()],
        at: None,
        answer: Some(Answer {
            take: [
                (
                    "account-id".to_string(),
                    vec![Member::Word("id".to_string())],
                ),
                (
                    "account-login".to_string(),
                    vec![Member::Word("login".to_string())],
                ),
            ]
            .into_iter()
            .collect(),
            equal: BTreeMap::new(),
            standings: BTreeMap::new(),
            show: None,
        }),
        app: None,
        grants: None,
        needs: None,
        pages: None,
        form: None,
    }
}

/// The standing read's permission row at `path`, under the standing port
/// method alone: the host's closed table turns the level word it takes.
fn standing_permission_row(path: &str) -> tehas_ports::Exact {
    use tehas_ports::reach::{Answer, Member, StandingLevel};
    let mut vars = BTreeMap::new();
    for (name, ty, source) in [
        ("owner", "login", tehas_ports::Source::Instance),
        ("name", "tag", tehas_ports::Source::Instance),
        ("account-login", "login", tehas_ports::Source::Taken),
    ] {
        vars.insert(
            name.to_string(),
            tehas_ports::Var {
                ty: ty.to_string(),
                source,
                after: None,
            },
        );
    }
    let mut standings = BTreeMap::new();
    standings.insert("member".to_string(), StandingLevel::Read);
    standings.insert("admin".to_string(), StandingLevel::Admin);
    tehas_ports::Exact {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        vars,
        keys: BTreeMap::new(),
        body: None,
        credential: tehas_ports::Class::Factory,
        search: None,
        methods: vec!["identity.standing".to_string()],
        at: None,
        answer: Some(Answer {
            take: [
                (
                    "level".to_string(),
                    vec![Member::Word("role_name".to_string())],
                ),
                (
                    "account-id".to_string(),
                    vec![
                        Member::Word("user".to_string()),
                        Member::Word("id".to_string()),
                    ],
                ),
                (
                    "account-login".to_string(),
                    vec![
                        Member::Word("user".to_string()),
                        Member::Word("login".to_string()),
                    ],
                ),
            ]
            .into_iter()
            .collect(),
            equal: BTreeMap::new(),
            standings,
            show: None,
        }),
        app: None,
        grants: None,
        needs: None,
        pages: None,
        form: None,
    }
}

/// Each method key of the table the release pins names a port of the
/// host's by its word, `credentials` for the credential port's own rows:
/// the table the shipped default entry names by its digest is the replay
/// fixture, and every key of it reads. A refusal of a key whose port
/// word names no port (H14b) leaves the pinned plugin loading as it did.
#[test]
fn each_method_of_the_pinned_table_names_a_port() {
    use super::replay_tests::{OPERATIONS, ROUTES};
    use super::Release;
    use tehas_adapter_api::sockets::Port;
    let pin = tehas_core::features::AdapterPin::parse(Release::SHIPPED.pin)
        .expect("the release's pin parses");
    let defaults =
        vetted::parse_defaults(Release::SHIPPED.defaults).expect("the release's defaults parse");
    let entry =
        vetted::default_adapter(&defaults, &pin).expect("the release names its default adapter");
    assert_eq!(
        Some(tehas_core::sum::sha256_hex(ROUTES.as_bytes()).as_str()),
        entry.entry.routes_sha256.as_deref(),
        "the replay fixture is the table the default entry pins"
    );
    let read = tehas_core::plugin::dist::read_adapter(
        ROUTES.as_bytes(),
        Some(OPERATIONS.as_bytes()),
        None,
    )
    .expect("the pinned table reads");
    let keys: Vec<&String> = read
        .routes()
        .methods
        .iter()
        .flatten()
        .map(|(k, _)| k)
        .collect();
    assert!(!keys.is_empty(), "the pinned table names its methods");
    for key in keys {
        let word = key.split('.').next().unwrap_or(key);
        assert!(
            Port::parse(word).is_some() || word == super::CREDENTIALS,
            "{key} names no port"
        );
    }
}

/// The runs read: a table whose `runs` method writes, or names a write
/// route, is refused at load as any reading port's is (H14b).
#[test]
fn a_runs_method_with_a_write_refuses_the_table() {
    let write = |method: &str, writes: u32| {
        laws_doc("items_create")
            .replace("{%METHOD%}", method)
            .replace("{%WRITES%}", &writes.to_string())
    };
    for method in ["runs.recent", "runs.run"] {
        let why = load(&write(method, 1), None, &corpus_reach(), Some(REPO))
            .expect_err("a runs method writes");
        assert!(
            why.contains("a method of a reading port writes nothing"),
            "{method}: {why}"
        );
        let why = load(&write(method, 0), None, &corpus_reach(), Some(REPO))
            .expect_err("a runs method names a write route");
        assert!(
            why.contains("a method of a reading port names no write route"),
            "{method}: {why}"
        );
    }
}

/// A method whose port word names no port the host serves is refused at
/// load, whatever it writes: no spelling of a reading port's word slips
/// past H14b as a port of none. A key of no port's shape at all the
/// table's reader refuses first. The credential port's own word still
/// loads.
#[test]
fn a_method_of_no_port_refuses_the_table() {
    let write = |method: &str, writes: u32| {
        laws_doc("items_create")
            .replace("{%METHOD%}", method)
            .replace("{%WRITES%}", &writes.to_string())
    };
    for method in [
        "run.recent",
        "runs-writes.recent",
        "runs-reads.run",
        "ticket.create",
        "codehost.facts",
        "sites.realms",
    ] {
        for writes in [0, 1] {
            let why = load(&write(method, writes), None, &corpus_reach(), Some(REPO))
                .expect_err("a method of no port");
            assert!(
                why.contains("a method of no port the host serves"),
                "{method:?} writing {writes}: {why}"
            );
        }
    }
    for method in ["runs_runs", "Runs.runs", "runs.Run", "", ".run"] {
        let why = load(&write(method, 0), None, &corpus_reach(), Some(REPO))
            .expect_err("a key of no port's shape");
        assert!(why.contains("a port method is a-z"), "{method:?}: {why}");
    }
    assert!(load(
        &write("ticket-writes.create", 1),
        None,
        &corpus_reach(),
        Some(REPO)
    )
    .is_ok());
}
