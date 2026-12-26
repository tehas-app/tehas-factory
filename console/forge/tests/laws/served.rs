//! The lines of the compatible face, and the commands beside them, through
//! the supervisor of a cycle and an adapter host over the ports' own fake
//! site. The answers are composed: the world below, not a recording.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::{Serve, Socket};
use tehas_core::testdir::TestDir;
use tehas_forge_supervise::edge::{Edge, Held};
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_forge_supervise::merges::{Kept, Merges, Sending};
use tehas_forge_supervise::rules::{Merging, Rules};
use tehas_forge_supervise::start::{self, Running};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, At, Caller, Mark, MarkName, Secret, Token, Write};

use crate::common::{run_at, run_gh};

/// A cycle that may merge into trunk.
fn into_trunk() -> Merging {
    Merging::Into(p::Branch::new("trunk").expect("a branch"))
}

struct Lends;

impl Lender for Lends {
    fn token(&self, _from: Source) -> Option<Token> {
        let until = At::new(tehas_core::time::now() + 900);
        Some(Token::new(Secret::new("lent".to_string()), until))
    }
}

/// A journal that keeps nothing: it sends each merge where it is `Asked`, and
/// else says why it did not. The store's own is tehas-cycle's.
struct Plays(Kept);

impl Merges for Plays {
    fn merge(&self, _: &Write, _: Instant, send: Sending<'_>) -> Kept {
        if self.0 == Kept::Asked {
            let _ = send();
        }
        self.0
    }
}

/// forge.sock of the cycle of issue 3, over a host of `world`.
pub struct Forge {
    pub sock: PathBuf,
    running: Option<Running>,
    _served: Served,
    _dir: TestDir,
}

impl Forge {
    pub fn on(world: &World) -> Forge {
        Forge::with(world, false, Who::Cycle, Kept::Asked)
    }

    /// The same, where the journal does with each merge as `kept` says.
    pub fn merging_by(world: &World, kept: Kept) -> Forge {
        Forge::with(world, false, Who::Cycle, kept)
    }

    /// The same on an instance that writes nothing.
    pub fn read_only(world: &World) -> Forge {
        Forge::with(world, true, Who::Cycle, Kept::Asked)
    }

    /// The same, the host's own folder reached by the one `front` gives for it.
    pub fn through(world: &World, front: impl Fn(&Path) -> PathBuf) -> Forge {
        Forge::made(
            world,
            Rules::new(3, false).merging(into_trunk(), [7]),
            Who::Cycle,
            Kept::Asked,
            front,
        )
    }

    fn with(world: &World, read_only: bool, who: Who, kept: Kept) -> Forge {
        let rules = Rules::new(3, read_only).merging(into_trunk(), [7]);
        Forge::made(world, rules, who, kept, Path::to_path_buf)
    }

    /// The same, a cycle that may merge `own` as `merging` says.
    pub fn allowed(world: &World, merging: Merging, own: &[u64]) -> Forge {
        let rules = Rules::new(3, false).merging(merging, own.iter().copied());
        Forge::made(world, rules, Who::Cycle, Kept::Asked, Path::to_path_buf)
    }

    fn made(
        world: &World,
        rules: Rules,
        who: Who,
        kept: Kept,
        front: impl Fn(&Path) -> PathBuf,
    ) -> Forge {
        use std::os::unix::fs::DirBuilderExt;
        let served = Served::temp(Arc::new(FakeSite::new(world))).expect("served");
        let dir = TestDir::short();
        // Inside the test's folder: the bind stages beside the folder it gets.
        let at = dir.join("forge");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&at)
            .expect("made");
        let read_only = rules.read_only();
        let edge = Edge {
            sock_dir: front(served.dir()),
            socket: Serve::Caller(Socket::Cycle),
            who,
            lender: Arc::new(Lends),
            caller: Caller::new("forge"),
            bot: None,
            bound: Duration::from_secs(30),
            held: Arc::new(Held::default()),
            rules: Some(Arc::new(rules)),
            merges: Some(Arc::new(Plays(kept))),
            pin: Ok(None),
            own: Arc::default(),
            read_only,
        };
        let listener = start::bind(&at).expect("binds");
        let sock = at.join(start::SOCKET);
        Forge {
            running: Some(start::serve(listener, edge, sock.clone())),
            sock,
            _served: served,
            _dir: dir,
        }
    }

    /// What a line of the compatible face prints.
    #[track_caller]
    pub fn gh(&self, line: &[&str]) -> String {
        let (status, out, err) = run_gh(&self.sock, line);
        assert_eq!((status, err.as_str()), (0, ""), "{line:?}");
        out
    }
}

impl Drop for Forge {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            running.end(Instant::now() + Duration::from_secs(5));
        }
    }
}

fn mark(name: &str) -> Mark {
    Mark::Project(MarkName::new(name).unwrap())
}

fn world() -> World {
    let ways = {
        let mut ways = p::MergeWays::new();
        ways.squash = true;
        ways
    };
    World::new()
        .named("acme/widget")
        .default_branch("trunk")
        .merge_ways(ways)
        .target("3", "2.3", None)
        .ticket(3, |t| {
            t.title("The cycle's issue")
                .text("Its text.\n")
                .author("alice")
                .kind(p::Kind::Bug)
                .target("3")
                .mark(mark("area:docs"))
                .part(p::TicketKey::Number(5.try_into().unwrap()))
                .assignee("bob")
                .comment("bob", "First.")
                .comment("alice", "Second.")
        })
        .ticket(4, |t| t.title("Another one").closed(p::CloseReason::Done))
        .ticket(5, |t| t.title("A part of it"))
}

#[test]
fn every_served_row_is_answered_through_a_supervisor() {
    let world = world();
    let forge = Forge::on(&world);
    let json = |line: &str| -> serde_json::Value {
        let args: Vec<&str> = line.split(' ').collect();
        serde_json::from_str(&forge.gh(&args)).expect("JSON")
    };
    let view =
        json("issue view 3 --json number,title,body,state,url,author,labels,createdAt,updatedAt");
    assert_eq!(view["number"], 3);
    assert_eq!(view["title"], "The cycle's issue");
    assert_eq!(view["body"], "Its text.\n");
    assert_eq!(view["state"], "OPEN");
    assert_eq!(view["author"]["login"], "alice");
    assert_eq!(view["labels"], serde_json::json!([{"name": "area:docs"}]));
    assert_eq!(view.as_object().unwrap().len(), 9);
    let url = view["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("https://"), "{url}");

    let comments = json("issue view 3 --json comments");
    let comments = comments["comments"].as_array().unwrap();
    let said: Vec<_> = comments
        .iter()
        .map(|c| (c["author"]["login"].as_str().unwrap(), &c["body"]))
        .collect();
    assert_eq!(said[0], ("bob", &serde_json::json!("First.")));
    assert_eq!(said[1], ("alice", &serde_json::json!("Second.")));

    let plain = forge.gh(&["issue", "view", "3"]);
    for line in [
        "title:\tThe cycle's issue\n",
        "state:\tOPEN\n",
        "author:\talice\n",
        "labels:\tarea:docs\n",
        "comments:\t2\n",
        "assignees:\tbob\n",
        "milestone:\t2.3\n",
        "issue-type:\tBug\n",
        "parent:\t\n",
        "sub-issues:\tacme/widget#5\n",
        "sub-issues-completed:\t0/1\n",
        "number:\t3\n--\nIts text.\n\n",
    ] {
        assert!(plain.contains(line), "{line:?} in {plain}");
    }

    let numbers = |list: serde_json::Value| -> Vec<u64> {
        let rows = list.as_array().unwrap().clone();
        let mut all: Vec<u64> = rows.iter().map(|r| r["number"].as_u64().unwrap()).collect();
        all.sort();
        all
    };
    let list = "issue list --limit 100 --json number,title,state,url";
    assert_eq!(numbers(json(list)), [3, 5]);
    let closed = json(&format!("{list} --state closed"));
    assert_eq!(closed[0]["state"], "CLOSED");
    assert_eq!(numbers(closed), [4]);
    assert_eq!(numbers(json(&format!("{list} --state all"))), [3, 4, 5]);

    let words = &["--search", "cycle's issue"];
    let args: Vec<&str> = list.split(' ').chain(words.iter().copied()).collect();
    let before = world.sent();
    let found: serde_json::Value = serde_json::from_str(&forge.gh(&args)).unwrap();
    assert_eq!(found[0]["number"], 3);
    assert_eq!(found[0]["url"], url);
    // The search and no more: the address of a hit costs no read.
    assert_eq!(world.sent() - before, 1);

    let repo = "repo view --json nameWithOwner,url,defaultBranchRef,squashMergeAllowed,mergeCommitAllowed,rebaseMergeAllowed";
    assert_eq!(
        json(repo),
        serde_json::json!({
            "nameWithOwner": "acme/widget",
            "url": "https://fake.test/acme/widget",
            "defaultBranchRef": {"name": "trunk"},
            "squashMergeAllowed": true,
            "mergeCommitAllowed": false,
            "rebaseMergeAllowed": false,
        })
    );
    let before = world.sent();
    let address = json("repo view --json url");
    assert_eq!(
        address,
        serde_json::json!({"url": "https://fake.test/acme/widget"})
    );
    assert_eq!(world.sent(), before, "the project's address was read");
    let branch = "repo view --json defaultBranchRef --jq .defaultBranchRef.name";
    let branch: Vec<&str> = branch.split(' ').collect();
    assert_eq!(forge.gh(&branch), "trunk\n");
    let private = ["api", "repos/acme/widget", "--jq", ".private"];
    assert_eq!(forge.gh(&private), "false\n");
    let hidden = Forge::on(&World::new().named("acme/widget").private());
    assert_eq!(hidden.gh(&private), "true\n");
    assert!(world.wrote().is_empty(), "a read wrote");
}

#[test]
fn what_is_not_there_prints_nothing_and_every_label_has_its_name() {
    let world = world().project_label("wont fix");
    // A label no mark can name, which the port's list of marks leaves out,
    // and one no ticket carries.
    world.label(&p::TicketKey::Number(3.try_into().unwrap()), "c++");
    let forge = Forge::on(&world);
    let (status, out, err) = run_gh(&forge.sock, &["issue", "view", "99", "--json", "body"]);
    assert_eq!((status, out.as_str()), (1, ""), "{err}");
    assert!(err.contains(": not-found: "), "{err}");
    assert_eq!(
        forge.gh(&["issue", "view", "3", "--json", "labels"]),
        "{\"labels\":[{\"name\":\"area:docs\"},{\"name\":\"c++\"}]}\n"
    );
    let line = ["label", "list", "--limit", "1000", "--json", "name"];
    let names: serde_json::Value = serde_json::from_str(&forge.gh(&line)).unwrap();
    for name in ["area:docs", "c++", "wont fix"] {
        let row = serde_json::json!({ "name": name });
        assert!(names.as_array().unwrap().contains(&row), "{name}: {names}");
    }
}

#[test]
fn the_native_reads_are_answered_through_a_supervisor() {
    let world = world();
    let forge = Forge::on(&world);
    let data = |line: &str| -> serde_json::Value {
        let args: Vec<&str> = line.split(' ').collect();
        let (status, out, err) = run_at(&forge.sock, Duration::from_secs(20), "", &args);
        assert_eq!((status, err.as_str()), (0, ""), "{line}");
        serde_json::from_str::<serde_json::Value>(&out).unwrap()["data"].clone()
    };
    assert_eq!(
        data("ticket view 3")["digest"]["title"],
        "The cycle's issue"
    );
    let recent = data("ticket recent --state all --limit 2");
    assert_eq!(recent["items"].as_array().unwrap().len(), 2);
    assert_eq!(recent["more"], true);
    assert_eq!(data("ticket marks").as_array().unwrap().len(), 1);
    assert_eq!(data("code facts")["default_branch"], "trunk");
    assert_eq!(data("code merge-ways")["squash"], true);
}
