//! The person rule: the methods a person is served, over the
//! committed table of the staged release, each opened with the desk
//! lending a person and `serves_person` holding. The rule is an allow:
//! a route lies with the instance when it stands under one of the
//! reach's roots and reads only the instance's own words. With person
//! rows the call goes on those and the allowed rows alone; without them
//! the method goes whole while every planned route and every entry row
//! of another class naming it lies with the instance, one that does not
//! refusing it whole. A person row with vars or keys refuses the method
//! whole. The leant factory token stands on no request. Each law stands
//! aside unstaged.
pub(super) mod laws {
    use super::super::pinworld_laws::{staged, tree_reach, Script, REPO};
    use super::super::{left_host, limits, mount, now_secs, Data, Held, Runtime, Table};
    use std::collections::BTreeMap;
    use std::num::NonZeroU64;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use tehas_adapter_api::http::grant::Credential;
    use tehas_adapter_api::http::wire::{Decision, Fault, Incoming, Outgoing, Record, Wire};
    use tehas_adapter_api::lend::Desk;
    use tehas_adapter_api::words::Stamp;
    use tehas_adapter_api::Adapter;
    use tehas_ports::{self as p, At, Secret, TicketWrites, Token};
    type A = (&'static str, &'static str, &'static str);
    type Seen = Vec<(String, String, Option<String>, Credential)>;
    type Out = (Seen, Vec<String>, Option<Arc<Table>>);
    type Law = (&'static str, &'static [A], fn(&Adapter<Data>));
    const PERSON: &str = "law-person-42";
    /// The wire's shape of every persisted document.
    pub(in super::super) const DOCUMENT: &str = "POST /graphql";
    const REPO_BODY: &str = r#"{"id":1,"name":"tehas-factory","full_name":"tehas-app/tehas-factory","html_url":"https://github.com/tehas-app/tehas-factory","owner":{"login":"tehas-app","id":2,"type":"Organization"},"default_branch":"main","private":false}"#;
    const ISSUE: &str = r#"{"number":7,"id":107,"node_id":"I_107","title":"t","body":"b","state":"open","html_url":"https://github.com/tehas-app/tehas-factory/issues/7","user":{"login":"tehas-person","id":77,"type":"User"},"labels":[],"assignees":[],"comments":0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T00:00:00Z"}"#;
    const ISSUE8: &str = r#"{"number":8,"id":108,"node_id":"I_108","title":"c","body":"b","state":"open","html_url":"https://github.com/tehas-app/tehas-factory/issues/8","user":{"login":"tehas-person","id":77,"type":"User"},"labels":[],"assignees":[],"comments":0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T00:00:00Z"}"#;
    pub(in super::super) const COMMENT: &str = r#"{"id":500,"node_id":"C_500","body":"n","html_url":"https://github.com/tehas-app/tehas-factory/issues/7#issuecomment-500","user":{"login":"tehas-person","id":77,"type":"User"},"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"}"#;
    pub(in super::super) const PULL: &str = r#"{"number":9,"id":909,"node_id":"PR_9","title":"t","body":"b","state":"open","draft":false,"merged":false,"mergeable":true,"mergeable_state":"clean","html_url":"https://github.com/tehas-app/tehas-factory/pull/9","head":{"label":"tehas-app:law-arm-entry","ref":"law-arm-entry","sha":"0123456789abcdef0123456789abcdef01234567"},"base":{"label":"tehas-app:main","ref":"main","sha":"0123456789abcdef0123456789abcdef01234567","repo":{"id":1,"name":"tehas-factory","full_name":"tehas-app/tehas-factory"}},"user":{"login":"tehas-person","id":77,"type":"User"}}"#;
    const PERSON_BODY: &str = r#"{"id":77,"login":"tehas-person","type":"User"}"#;
    const LABELS: &str = r#"["state:refined"]"#;
    const MILE: &str = r#"{"id":30,"node_id":"M_30","number":3,"title":"m","state":"open"}"#;
    const NOT_FOUND: &str = r#"{"message":"Not Found"}"#;
    const REVISION: &str = "e3b98a4da31a127d4bde6e43033f66ba274cab0eb7eb1c70ec41402bf6273dd8:3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d";
    const ISSUE_MARKED: &str = r#"{"number":7,"id":107,"node_id":"I_107","title":"t","body":"b","state":"open","html_url":"https://github.com/tehas-app/tehas-factory/issues/7","user":{"login":"tehas-person","id":77,"type":"User"},"labels":["tehas:refined"],"assignees":[],"comments":1,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T00:00:00Z"}"#;
    const ISSUE_CLOSED: &str = r#"{"number":7,"id":107,"node_id":"I_107","title":"t","body":"b","state":"closed","state_reason":"completed","closed_at":"2026-01-02T00:00:00Z","html_url":"https://github.com/tehas-app/tehas-factory/issues/7","user":{"login":"tehas-person","id":77,"type":"User"},"labels":["tehas:refined"],"assignees":[],"comments":1,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T00:00:00Z"}"#;
    const LABELS_OFF: &str = "[]";
    const ISSUE_EDITED: &str = r#"{"number":7,"id":107,"node_id":"I_107","title":"law title","body":"law body","state":"open","html_url":"https://github.com/tehas-app/tehas-factory/issues/7","user":{"login":"tehas-person","id":77,"type":"User"},"labels":[],"assignees":[],"comments":0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T00:00:00Z"}"#;
    const FILE: &[u8] = b"2.0.0\n";
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    /// The refusal of an industry's gateway that does not know the query. A
    /// law that scripts it stands behind such a gateway.
    pub(in super::super) const NOT_TAKEN: &str =
        "the body is not one released query of the entry on the factory's own project\n";
    /// The refusal of an industry's gateway, of 2.3 on, of a stored query that its
    /// own release does not have. It names it with a word of its own.
    pub(in super::super) const NOT_KNOWN: &str = "the query is not one of this release\n";
    /// The word beside a refusal of the gateway, and none beside any other answer.
    fn gateway_word(body: &str) -> Option<&'static str> {
        match body {
            NOT_TAKEN => Some("board"),
            NOT_KNOWN => Some("unknown-query"),
            _ => None,
        }
    }
    struct Code {
        answers: BTreeMap<String, (u16, String)>,
        headers: &'static [(&'static str, &'static str)],
        seen: Arc<Mutex<Seen>>,
    }
    impl Wire for Code {
        fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
            let (m, path) = (out.method.to_string(), out.url.path().to_string());
            let secret = out.credential.map(|t| t.secret.expose().to_string());
            self.seen
                .lock()
                .expect("one lock")
                .push((m.clone(), path.clone(), secret, out.class));
            let key = format!("{m} {path}");
            let got = self.answers.get(&key).or_else(|| {
                self.answers
                    .get(&format!("{m} {}", path.replace("%3A", ":")))
            });
            // A law may answer one document by its name, and no other.
            let got = got.or_else(|| {
                let body: serde_json::Value = serde_json::from_slice(out.body?).ok()?;
                self.answers.get(body["operationName"].as_str()?)
            });
            let answer = got.unwrap_or_else(|| {
                let asked = out.body.map(String::from_utf8_lossy).unwrap_or_default();
                let name = asked.split("operationName").nth(1).unwrap_or_default();
                let name: String = name.chars().take(60).collect();
                panic!("the law was asked an unscripted request: {key} {name}")
            });
            let word = gateway_word(&answer.1).map(|word| ("tehas-upstream-error", word));
            let headers = [("content-type", "application/json")]
                .iter()
                .chain(word.iter())
                .chain(self.headers)
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            Ok(Incoming {
                status: answer.0,
                headers,
                body: answer.1.clone().into_bytes(),
                peer: None,
            })
        }
        fn upstream(&self) -> bool {
            self.answers.values().any(|a| gateway_word(&a.1).is_some())
        }
    }
    /// One call: the staged component under `reach`, the desk lending both a
    /// person and a factory token; `ask` opens the handle and calls the method.
    pub(in super::super) fn run(
        dir: &Path,
        answers: &[A],
        reach: p::Reach,
        lend: bool,
        ask: impl FnOnce(&Adapter<Data>),
    ) -> Out {
        run_at(dir, REPO, answers, reach, lend, ask)
    }
    /// [`run`] for an instance of the repository `repo`.
    pub(in super::super) fn run_at(
        dir: &Path,
        repo: &str,
        answers: &[A],
        reach: p::Reach,
        lend: bool,
        ask: impl FnOnce(&Adapter<Data>),
    ) -> Out {
        run_at_with(dir, repo, answers, &[], reach, lend, ask)
    }
    /// As [`run`], with `headers` on every answer of the wire.
    pub(in super::super) fn run_with(
        dir: &Path,
        answers: &[A],
        headers: &'static [(&'static str, &'static str)],
        reach: p::Reach,
        lend: bool,
        ask: impl FnOnce(&Adapter<Data>),
    ) -> Out {
        run_at_with(dir, REPO, answers, headers, reach, lend, ask)
    }
    /// [`run_at`] with `headers` on every answer of the wire.
    fn run_at_with(
        dir: &Path,
        repo: &str,
        answers: &[A],
        headers: &'static [(&'static str, &'static str)],
        reach: p::Reach,
        lend: bool,
        ask: impl FnOnce(&Adapter<Data>),
    ) -> Out {
        let mut code = Code {
            answers: Script::whole().table_at(repo),
            headers,
            seen: Arc::new(Mutex::new(Vec::new())),
        };
        for (s, c, b) in answers {
            code.answers
                .insert(s.to_string(), (c.parse().expect("a status"), b.to_string()));
        }
        let seen = code.seen.clone();
        let rt = Runtime::open_held(
            &dir.join("adapter.wasm"),
            "i",
            &[],
            Some(repo),
            Held::Rig {
                reach: Box::new(reach),
            },
        )
        .expect("the engine starts");
        assert!(
            rt.held().is_none() && rt.table.is_some(),
            "the law's entry holds: {:?}",
            rt.held()
        );
        let (until, fac, per) = (
            At::new(now_secs() + 3_600),
            Secret::new("law-factory"),
            Secret::new(PERSON),
        );
        let desk = Desk::new(limits().renew);
        desk.open(
            1,
            Some((7, Token::new(fac, until))),
            None,
            None,
            Stamp {
                request: Some([9; 16]),
                scope: Some(p::Scope::Full),
                port: None,
                resolved: vec![("up.example".into(), vec![[192, 0, 2, 1].into()])],
            },
            lend.then(|| Token::new(per, until)),
        );
        let table = rt.table.clone();
        let data = Data::with_wire(
            &rt.plugin,
            &rt.instance,
            Vec::new(),
            table.clone(),
            Box::new(code),
            &rt.site_hosts,
            desk.clone(),
        )
        .expect("the pass starts");
        let adapter = mount(&rt, data, &desk).expect("the component answers");
        ask(&adapter);
        let refused = adapter.with_data_mut(|d| {
            d.gate
                .records()
                .iter()
                .filter(is_refused)
                .map(|r| format!("{} {} {:?}", r.call, r.path, r.decision))
                .collect()
        });
        let went = seen.lock().expect("one lock").clone();
        (went, refused, table)
    }
    fn is_refused(r: &&Record) -> bool {
        matches!(r.decision, Decision::Refused(_)) && !left_host(&r.decision)
    }
    fn by() -> p::Actor {
        p::Actor::Person(p::PersonKey::new("law-person"))
    }
    fn c() -> p::Caller {
        p::Caller::new("law.person")
    }
    fn k(n: u64) -> p::TicketKey {
        p::TicketKey::Number(NonZeroU64::new(n).expect("a number"))
    }
    fn writes(a: &Adapter<Data>) -> Box<dyn TicketWrites + Send> {
        p::Site::ticket_writes(a, &by(), c()).expect("the writes open")
    }
    fn user_row(class: &str, method: &str) -> serde_json::Value {
        serde_json::json!({"origin": "api", "method": "GET", "path": "/user", "vars": {}, "keys": {}, "body": null, "credential": class, "methods": [method]})
    }
    fn stored_row() -> serde_json::Value {
        serde_json::json!({"origin": "api", "method": "GET", "path": "/planted/row", "vars": {}, "keys": {"q": "text"}, "body": null, "credential": "factory", "search": true, "methods": []})
    }
    fn plant(reach: &mut p::Reach, row: serde_json::Value) {
        reach
            .exact
            .push(serde_json::from_value(row).expect("the planted row reads"));
    }
    /// The whole methods: name, the answers its routes need, the call the law makes.
    const WHOLE: &[Law] = &[
        (
            "code-host.facts",
            &[("GET /repos/tehas-app/tehas-factory", "200", REPO_BODY)],
            |a| {
                let mut h = p::Site::code_host(a, &by(), c()).expect("the host opens");
                let _ = p::CodeHost::facts(&mut *h);
            },
        ),
        (
            "ticket-writes.file",
            &[("POST /repos/tehas-app/tehas-factory/issues", "201", ISSUE)],
            |a| {
                let t = new_ticket();
                let _ = writes(a).file(&t);
            },
        ),
        (
            "ticket-writes.edit",
            &[
                ("GET /repos/tehas-app/tehas-factory/issues/7", "200", ISSUE),
                (
                    "PATCH /repos/tehas-app/tehas-factory/issues/7",
                    "200",
                    ISSUE_EDITED,
                ),
            ],
            |a| {
                let (me, rv) = (p::MarkerEdit::default(), p::Revision::new(REVISION));
                let _ = writes(a).edit(&k(7), Some("law title"), Some("law body"), &me, &rv);
            },
        ),
        (
            "ticket-writes.apply",
            &[
                (
                    "GET /repos/tehas-app/tehas-factory/issues/7",
                    "200",
                    ISSUE_MARKED,
                ),
                (
                    "POST /repos/tehas-app/tehas-factory/issues/7/comments",
                    "201",
                    COMMENT,
                ),
                (
                    "DELETE /repos/tehas-app/tehas-factory/issues/7/labels/tehas%3Aquestion",
                    "200",
                    LABELS_OFF,
                ),
                (
                    "POST /repos/tehas-app/tehas-factory/issues/7/labels",
                    "200",
                    LABELS,
                ),
                (
                    "PATCH /repos/tehas-app/tehas-factory/issues/7",
                    "200",
                    ISSUE_CLOSED,
                ),
            ],
            |a| {
                let s = new_step();
                let _ = writes(a).apply(&k(7), &s);
            },
        ),
        (
            "ticket-writes.add_part",
            &[
                ("GET /repos/tehas-app/tehas-factory/issues/8", "200", ISSUE8),
                (
                    "GET /repos/tehas-app/tehas-factory/issues/8/parent",
                    "404",
                    NOT_FOUND,
                ),
                (
                    "POST /repos/tehas-app/tehas-factory/issues/7/sub_issues",
                    "200",
                    r#"{"state":"success"}"#,
                ),
            ],
            |a| {
                let _ = writes(a).add_part(&k(7), &k(8));
            },
        ),
        (
            "ticket-writes.set_target",
            &[
                ("GET /repos/tehas-app/tehas-factory/issues/7", "200", ISSUE),
                (
                    "PATCH /repos/tehas-app/tehas-factory/issues/7",
                    "200",
                    ISSUE,
                ),
            ],
            |a| {
                let t = p::TargetId::new("3");
                let _ = writes(a).set_target(&k(7), Some(&t));
            },
        ),
        (
            "ticket-writes.edit_target",
            &[(
                "PATCH /repos/tehas-app/tehas-factory/milestones/3",
                "200",
                MILE,
            )],
            |a| {
                let t = p::TargetId::new("3");
                let _ = writes(a).edit_target(&t, &p::TargetEdit::Due(None));
            },
        ),
        (
            "code-host-writes.propose",
            &[
                ("GET /repos/tehas-app/tehas-factory", "200", REPO_BODY),
                ("GET /repos/tehas-app/tehas-factory/pulls", "200", "[]"),
                (
                    "GET /repos/tehas-app/tehas-factory/git/ref/heads/law-arm-entry",
                    "404",
                    NOT_FOUND,
                ),
                (
                    "POST /repos/tehas-app/tehas-factory/git/trees",
                    "201",
                    r#"{"sha":"1123456789abcdef0123456789abcdef01234567"}"#,
                ),
                (
                    "POST /repos/tehas-app/tehas-factory/git/commits",
                    "201",
                    r#"{"sha":"0123456789abcdef0123456789abcdef01234567"}"#,
                ),
                (
                    "POST /repos/tehas-app/tehas-factory/git/refs",
                    "201",
                    r#"{"ref":"refs/heads/law-arm-entry","object":{"sha":"0123456789abcdef0123456789abcdef01234567"}}"#,
                ),
                ("POST /repos/tehas-app/tehas-factory/pulls", "201", PULL),
            ],
            |a| {
                let mut h = p::Site::code_host_writes(a, &by(), c()).expect("the writes open");
                let pr = proposal();
                let _ = h.propose(&pr, &One);
            },
        ),
        (
            "code-host-writes.merge",
            &[
                ("GET /repos/tehas-app/tehas-factory/pulls/9", "200", PULL),
                (
                    "PUT /repos/tehas-app/tehas-factory/pulls/9/merge",
                    "200",
                    r#"{"state":"success","merged":true,"sha":"0123456789abcdef0123456789abcdef01234567"}"#,
                ),
            ],
            |a| {
                let mut h = p::Site::code_host_writes(a, &by(), c()).expect("the writes open");
                let (head, no) = (
                    p::CommitId::new(SHA).expect("a commit"),
                    p::ChangeNo::new(9).expect("a number"),
                );
                let _ = p::CodeHostWrites::merge(&mut *h, no, &head, p::MergeHow::Squash);
            },
        ),
    ];
    struct One;
    impl p::Blobs for One {
        fn open(&self, _sum: &p::Sum) -> Option<Box<dyn std::io::Read + '_>> {
            Some(Box::new(FILE))
        }
    }
    fn file_sum() -> p::Sum {
        use sha2::Digest as _;
        let d = sha2::Sha256::digest(FILE);
        let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
        p::Sum {
            sha256: p::Sha256::new(hex).expect("a sum"),
            len: FILE.len() as u64,
        }
    }
    fn new_ticket() -> p::NewTicket {
        let (text, prio) = (p::Body::Text("b".into()), p::Priority::Normal);
        p::NewTicket {
            title: "t".into(),
            text,
            markers: vec![],
            marks: vec![],
            kind: None,
            priority: prio,
            target: None,
            parent: None,
        }
    }
    fn new_step() -> p::Step {
        let (off, on) = (
            p::Mark::State(p::State::Question),
            p::Mark::State(p::State::Refined),
        );
        p::Step {
            note: Some("law note".into()),
            markers: vec![],
            unmark: vec![off],
            mark: vec![on],
            close: Some(p::CloseReason::Done),
        }
    }
    fn proposal() -> p::Proposal {
        let (arm, main) = (
            p::Branch::new("law-arm-entry").expect("a branch"),
            p::Branch::new("main").expect("a branch"),
        );
        let change = p::NewChange {
            head: arm.clone(),
            base: main,
            title: "Arm".into(),
            body: p::Body::Text("Arm the entry.".into()),
            draft: false,
            closes: vec![],
        };
        let (base, path) = (
            p::CommitId::new(SHA).expect("a commit"),
            p::RepoPath::new("VERSION").expect("a path"),
        );
        p::Proposal {
            base,
            branch: arm,
            files: vec![(path, file_sum())],
            message: "Arm the entry.".into(),
            change,
            takeover: p::Takeover::Never,
        }
    }
    /// The whole laws: exactly the scripted routes went, each once, under the
    /// person's token and class: the token law over all, none on the factory's.
    fn went(law: &str, went: &Seen, want: &[&str]) {
        let mut got: Vec<String> = went.iter().map(|(m, p, _, _)| format!("{m} {p}")).collect();
        got.sort();
        got.dedup();
        let mut want: Vec<String> = want.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(got, want, "{law}: the routes that went out");
        assert!(!went.is_empty(), "{law}: the call asked the wire");
        for (_, _, secret, class) in went {
            assert_eq!(*class, Credential::Person, "{law}: the class on the wire");
            assert_eq!(
                secret.as_deref(),
                Some(PERSON),
                "{law}: the factory token stands on no call of a lent handle"
            );
        }
    }
    fn refused_whole(law: &str, out: &Out, word: &str) {
        assert!(
            out.0.is_empty(),
            "{law}: a refused method sends nothing: {:?}",
            out.0
        );
        assert!(
            out.1.iter().any(|m| m.starts_with(word)),
            "{law}: the refusal words name the method: {:?}",
            out.1
        );
    }
    /// The rows the host lets through, by name: the whole set.
    fn ruled_plan(name: &str) -> Option<&'static [(&'static str, &'static str)]> {
        match name {
            "ticket-writes.apply" => Some(&[
                ("GET", "/repos/{owner}/{repo}/issues/{number}"),
                ("POST", "/repos/{owner}/{repo}/issues/{no}/comments"),
                ("GET", "/repos/{owner}/{repo}/issues/{number}/comments"),
                ("DELETE", "/repos/{owner}/{repo}/issues/{no}/labels/{name}"),
                ("POST", "/repos/{owner}/{repo}/issues/{no}/labels"),
                ("PATCH", "/repos/{owner}/{repo}/issues/{no}"),
            ]),
            "ticket-writes.add_part" => Some(&[
                ("GET", "/repos/{owner}/{repo}/issues/{number}"),
                ("GET", "/repos/{owner}/{repo}/issues/{number}/parent"),
                ("POST", "/repos/{owner}/{repo}/issues/{no}/sub_issues"),
            ]),
            _ => None,
        }
    }
    fn whole_law(name: &str) -> Option<Arc<Table>> {
        let dir = staged();
        let (n, answers, ask) = WHOLE.iter().find(|w| w.0 == name).expect("a law");
        let want: Vec<&str> = answers.iter().map(|(s, _, _)| *s).collect();
        let out = run(&dir, answers, tree_reach(), true, ask);
        assert!(out.1.is_empty(), "{name}: the gate refused: {:?}", out.1);
        if let Some(rows) = ruled_plan(name) {
            let table = out.2.clone().expect("the table loaded");
            let mut got: Vec<String> = table
                .methods
                .get(name)
                .expect("the method stands in the table")
                .routes
                .iter()
                .map(|p| format!("{} {}", p.route.method, p.route.path))
                .collect();
            got.sort();
            let mut want: Vec<String> = rows.iter().map(|(m, p)| format!("{m} {p}")).collect();
            want.sort();
            assert_eq!(got, want, "{name}: the rows the host lets through");
        }
        went(n, &out.0, &want);
        out.2
    }
    fn refused_law(word: &str, answers: &[A], reach: p::Reach, ask: impl FnOnce(&Adapter<Data>)) {
        let dir = staged();
        refused_whole(word, &run(&dir, answers, reach, true, ask), word);
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_code_host_facts_go_whole_under_the_person() {
        whole_law("code-host.facts");
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_filed_ticket_goes_whole_under_the_person() {
        whole_law("ticket-writes.file");
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_ticket_edit_goes_whole_under_the_person() {
        whole_law("ticket-writes.edit");
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_applied_step_goes_whole_under_the_person() {
        whole_law("ticket-writes.apply");
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_added_part_goes_whole_under_the_person() {
        whole_law("ticket-writes.add_part");
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_set_target_goes_whole_under_the_person() {
        whole_law("ticket-writes.set_target");
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_edited_target_goes_whole_under_the_person() {
        whole_law("ticket-writes.edit_target");
    }
    /// The proposal goes whole on the staged entry of #304: the
    /// component asks no blob upload, so the call sends seven routes and
    /// leaves the blob ask unasked beside the compare and the ref
    /// update. The rest is read off the staged table the entry lets
    /// through: the method keeps the read of the repository and the nine
    /// rest rows of the entry's set, the whole set standing the allow
    /// test together at the table check, where one refused row would
    /// have held the method out of the call.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_proposal_keeps_all_nine_of_its_rest_rows() {
        let table = whole_law("code-host-writes.propose").expect("the table loaded");
        let read = format!("GET {}", tree_reach().roots[0].path);
        let rows: Vec<String> = table
            .methods
            .get("code-host-writes.propose")
            .expect("the method stands in the table")
            .routes
            .iter()
            .map(|r| format!("{} {}", r.route.method, r.route.path))
            .collect();
        assert!(
            rows.contains(&read),
            "the proposal keeps the read of the repository: {rows:?}"
        );
        assert_eq!(
            rows.iter().filter(|s| **s != read).count(),
            9,
            "the nine rest rows stand beside the read: {rows:?}"
        );
    }
    /// Nobody calls the merge yet; the law asks the handle directly.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_merge_goes_whole_though_no_caller_stands_yet() {
        whole_law("code-host-writes.merge");
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_board_item_is_refused_whole_where_its_documents_fall() {
        refused_law("board.work_item", &[], tree_reach(), |a| {
            let mut h = p::Site::board(a, &by(), c()).expect("the board opens");
            let d = p::Depth::Cut { notes: 0 };
            let _ = p::Board::work_item(&mut *h, &k(7), &p::BoardAsk::new(d));
        });
    }
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_what_is_is_refused_whole_on_its_one_stored_row() {
        refused_law("tickets.what_is", &[], tree_reach(), |a| {
            let mut h = p::Site::tickets(a, &by(), c()).expect("the tickets open");
            let _ = p::Tickets::what_is(&mut *h, NonZeroU64::new(7).expect("a number"));
        });
    }
    /// The entry's row of the account names the method and stands under no
    /// root of the reach: it lies with no instance, the method goes refused.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_filed_by_is_refused_whole_where_the_account_row_falls() {
        refused_law("tickets.filed_by", &[], tree_reach(), |a| {
            let mut h = p::Site::tickets(a, &by(), c()).expect("the tickets open");
            let (who, b) = (p::AccountId::new("77"), p::Bound::new(5).expect("a bound"));
            let _ = p::Tickets::filed_by(&mut *h, &who, At::new(0), b);
        });
    }
    /// The reach's search word hitting a planted row of the method falls it.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_search_word_refuses_the_step_whole_too() {
        let mut reach = tree_reach();
        let mut row = stored_row();
        row["path"] = serde_json::json!("/search/tickets");
        row["search"] = serde_json::json!(null);
        row["keys"] = serde_json::json!({});
        row["methods"] = serde_json::json!(["ticket-writes.apply"]);
        plant(&mut reach, row);
        let (_, answers, ask) = WHOLE
            .iter()
            .find(|w| w.0 == "ticket-writes.apply")
            .expect("a law");
        refused_law("ticket-writes.apply", answers, reach, ask);
    }
    /// The person's `me` over the staged entry: the committed table gives
    /// the method the Viewer document and the account row of the entry,
    /// and the document falls the person's call: no persisted document is
    /// read with a person's credential, so the call keeps the row alone
    /// and `me` goes out whole on it, one request, `GET /user`, under
    /// the person's credential with the person's own token on it, the
    /// document unasked and nothing refused. The factory's `me` still
    /// asks the document under its own credential, as the law beside it
    /// proves.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_person_me_leaves_the_document_and_goes_on_the_row() {
        let dir = staged();
        let out = run(
            &dir,
            &[("GET /user", "200", PERSON_BODY)],
            tree_reach(),
            true,
            |a| {
                let mut h = p::Site::identity(a, &by(), c()).expect("the identity opens");
                let _ = p::Identity::me(&mut *h);
            },
        );
        assert!(
            out.1.is_empty(),
            "the me law: the gate refused: {:?}",
            out.1
        );
        went("the me law", &out.0, &["GET /user"]);
        let table = out.2.expect("the table loaded");
        let doc = tree_reach()
            .persisted
            .expect("the entry persists its document");
        let mut got: Vec<String> = table
            .methods
            .get("identity.me")
            .expect("the method stands in the table")
            .routes
            .iter()
            .map(|r| format!("{} {}", r.route.method, r.route.path))
            .collect();
        got.sort();
        assert_eq!(
            got,
            ["GET /user".to_string(), format!("POST {}", doc.path)],
            "the table gives the method the document and the row, and the person's call kept the row alone"
        );
    }
    /// Beside it, untouched: the factory handle still asks the Viewer.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_factory_me_still_asks_the_viewer_over_the_document() {
        let dir = staged();
        let viewer = r#"{"data":{"viewer":{"id":"MDQ6VXNlcjE=","login":"tehas-factory"}}}"#;
        let out = run(
            &dir,
            &[(DOCUMENT, "200", viewer)],
            tree_reach(),
            false,
            |a| {
                let who = p::Actor::Ours(p::Scope::Full);
                let mut h = p::Site::identity(a, &who, c()).expect("the identity opens");
                let _ = p::Identity::me(&mut *h);
            },
        );
        let asked = out
            .0
            .iter()
            .any(|(m, p, _, _)| m == "POST" && p == "/graphql");
        assert!(
            asked,
            "the factory me still reads the stored query: {:?}",
            out.0
        );
    }
    /// Planted beside each whole method: one stored row of the document
    /// naming the method falls, and the method goes refused with nothing sent.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn a_planted_stored_row_refuses_the_method_whole() {
        let dir = staged();
        for (name, _, ask) in WHOLE {
            let mut reach = tree_reach();
            let mut row = stored_row();
            row["methods"] = serde_json::json!([name]);
            plant(&mut reach, row);
            refused_whole(name, &run(&dir, &[], reach, true, ask), name);
        }
    }
    /// The pair of `/user` rows of the staged entry, in both orders: the
    /// class arm of the template gives the person row to `me`, and `me`
    /// goes out on it whole, once, under the person's credential and the
    /// person's own token, never asking the document. The taken row
    /// stands for its own credential call alone and enters no person's
    /// call. Turning the pair of rows in the entry changes nothing.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_two_user_rows_keep_their_own_call_in_both_orders() {
        let dir = staged();
        for reverse in [false, true] {
            let mut reach = tree_reach();
            let pair: Vec<usize> = reach
                .exact
                .iter()
                .enumerate()
                .filter(|(_, r)| r.path == "/user")
                .map(|(n, _)| n)
                .collect();
            if reverse && pair.len() == 2 {
                reach.exact.swap(pair[0], pair[1]);
            }
            let out = run(
                &dir,
                &[("GET /user", "200", PERSON_BODY)],
                reach.clone(),
                true,
                |a| {
                    let mut h = p::Site::identity(a, &by(), c()).expect("the identity opens");
                    let _ = p::Identity::me(&mut *h);
                },
            );
            assert!(
                out.1.is_empty(),
                "the pair law: the gate refused: {:?}",
                out.1
            );
            went("the pair law", &out.0, &["GET /user"]);
            let words = format!(
                "{:?}",
                reach
                    .template("api", "GET", "/user", p::Class::Person)
                    .expect("the place fits")
            );
            assert!(
                words.contains("identity.me"),
                "the class arm gives the person row, reverse {reverse}"
            );
            let table = out.2.clone().expect("the table loaded");
            let signed_in = table
                .credential_call("credentials.signed_in")
                .expect("the sign-in call plans");
            let mut places: Vec<String> = signed_in.routes.iter().map(|r| r.path.clone()).collect();
            places.sort();
            assert_eq!(
                places,
                ["/login/oauth/access_token", "/user"],
                "the taken row stands for the sign-in call, reverse {reverse}"
            );
            for other in [
                "credentials.app",
                "credentials.is_group",
                "credentials.mint",
                "credentials.app_made",
            ] {
                assert!(
                    !table
                        .credential_call(other)
                        .is_some_and(|c| c.routes.iter().any(|r| r.path == "/user")),
                    "the taken row stands for no other credential call, reverse {reverse}"
                );
            }
            assert!(
                reach
                    .exact
                    .iter()
                    .any(|r| r.path == "/user" && r.credential == p::Class::Taken),
                "the taken row stands under its own credential, reverse {reverse}"
            );
        }
    }
    /// The allow test over the rows of the entry: a planted row of another
    /// class lies under a root and names the method, yet reads an account
    /// word from the wire: not the instance's own, the method goes refused.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn a_planted_row_from_the_wire_refuses_the_method_whole() {
        for word in ["username", "repoLogin", "nameWithOwner"] {
            let mut reach = tree_reach();
            let mut row = user_row("factory", "code-host.facts");
            row["path"] = serde_json::json!("/repos/{owner}/{name}/law/row");
            row["vars"] = serde_json::json!({"owner": {"ty": "login", "source": "instance"}, "name": {"ty": "tag", "source": "instance"}, (word): {"ty": "login", "source": "argument"}});
            plant(&mut reach, row);
            let (_, answers, ask) = WHOLE
                .iter()
                .find(|w| w.0 == "code-host.facts")
                .expect("a law");
            refused_law("code-host.facts", answers, reach, ask);
        }
    }
    /// The hole the plan alone cannot see: the gate's route of a person
    /// row holds no variable and no key, so a row carrying either, even
    /// one planted beside the account row of the entry itself, refuses
    /// the method whole, until a real row needs them.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn a_person_row_with_vars_or_keys_refuses_the_method_whole() {
        for hole in ["vars", "keys"] {
            let mut reach = tree_reach();
            let mut row = user_row("person", "identity.me");
            row["path"] = serde_json::json!("/law/person/row");
            row[hole] = if hole == "vars" {
                serde_json::json!({"page": {"ty": "login", "source": "argument"}})
            } else {
                serde_json::json!({"page": "login"})
            };
            plant(&mut reach, row);
            refused_law(
                "identity.me",
                &[("GET /user", "200", PERSON_BODY)],
                reach,
                |a| {
                    let mut h = p::Site::identity(a, &by(), c()).expect("the identity opens");
                    let _ = p::Identity::me(&mut *h);
                },
            );
        }
    }
    /// The positive case, the plan alone: the staged entry gives the
    /// method the document and the account row, and `Data::person_call`
    /// gives `identity.me` exactly one route, `GET /user`, on the
    /// person's credential, no write: both table routes are dropped, the
    /// read lies under no root of the reach and no document is read with
    /// a person's credential, and the row of the entry goes whole.
    /// `Data` opens only over the staged table, so the staged gate
    /// stands: the law proves the plan, not a send.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_person_me_goes_whole_on_its_person_row_alone() {
        let dir = staged();
        let reach = tree_reach();
        let rt = Runtime::open_held(
            &dir.join("adapter.wasm"),
            "i",
            &[],
            Some(REPO),
            Held::Rig {
                reach: Box::new(reach),
            },
        )
        .expect("the engine starts");
        let code = Code {
            answers: BTreeMap::new(),
            headers: &[],
            seen: Arc::new(Mutex::new(Vec::new())),
        };
        let data = Data::with_wire(
            &rt.plugin,
            &rt.instance,
            Vec::new(),
            rt.table.clone(),
            Box::new(code),
            &rt.site_hosts,
            Desk::new(limits().renew),
        )
        .expect("the pass starts");
        let call = data
            .person_call("identity.me", &|_| None)
            .expect("the method plans");
        assert_eq!(
            (call.credential, call.writes),
            (Credential::Person, 0),
            "the plan rides the person's credential and writes nothing"
        );
        let got: Vec<String> = call
            .routes
            .iter()
            .map(|r| format!("{} {}", r.method, r.path))
            .collect();
        assert_eq!(
            got,
            ["GET /user"],
            "the planned call is the person row alone"
        );
    }
}
