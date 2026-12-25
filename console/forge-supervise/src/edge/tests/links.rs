//! The laws of the two calls that send nothing: the address of an item of the
//! project and of the project's own page. They are lent nothing, the lender is
//! not even asked, and nothing that is not of this project reaches the host.

use tehas_ports::{AccountKind, Standing};

use super::*;

/// A lender of a call that sends nothing: it is asked for nothing.
struct Unasked;

impl Lender for Unasked {
    fn token(&self, from: Source) -> Option<Token> {
        panic!("a token of {from:?} was asked")
    }
    fn stamped(&self, _who: &Who) -> Option<p::Scope> {
        panic!("a scope word was asked")
    }
    fn person(&self) -> Option<PersonToken> {
        panic!("a person's token was asked")
    }
    fn resolved(&self) -> Vec<(String, Vec<std::net::IpAddr>)> {
        panic!("the addresses were asked")
    }
}

fn sessions() -> [Who; 4] {
    let pat = Who::Person(p::PersonKey::new("pat"));
    [Who::Cycle, Who::CycleMerge, Who::Turn, pat]
}

fn cite(what: p::Cite) -> Item {
    encode(&(what,)).expect("encodes")
}

fn own(n: u64) -> Item {
    cite(p::Cite::Blueprint(p::Ref::Here(bp(n))))
}

fn page(page: p::SitePage) -> Item {
    encode(&(page,)).expect("encodes")
}

/// The answer of an address: no outcome is inside it, as the host types it.
#[track_caller]
fn address(c: &mut Container, port: Port, method: &str, args: Item) -> Option<String> {
    c.ask(port, method, args);
    let end = c.until_end();
    let item = end.last().and_then(|b| b.get("ok"));
    let item = item.unwrap_or_else(|| panic!("{method}: {end:?}"));
    let link: Option<p::WebLink> = decode(&item).expect("a link or none");
    link.map(|l| l.as_str().to_string())
}

#[test]
fn an_address_is_asked_with_nothing_lent() {
    for who in sessions() {
        let host = Host::start();
        let mut edge = edge(host.dir.clone(), who.clone());
        edge.lender = Arc::new(Unasked);
        let mut c = Container::on(edge);
        for (port, method, args) in [
            (Port::Tickets, "link", own(9)),
            (Port::Site, "read-page", page(p::SitePage::Project)),
        ] {
            c.ask(port, method, args.clone());
            assert!(is_ok(&c.until_end()), "{who:?} {method}");
            let calls = host.calls(method);
            assert_eq!(calls.len(), 1, "{who:?} {method}");
            assert_eq!(calls[0].get("args"), Some(args));
            let mut rode = keys(&calls[0]);
            rode.sort();
            let mut want = vec!["args", "deadline", "handle", "method", "port"];
            want.retain(|k| method == "link" || *k != "handle");
            assert_eq!(rode, want, "{who:?} {method}");
        }
        let opens = host.calls("open");
        assert_eq!(opens.len(), 1, "{who:?}: the site has no handle");
        let mut rode = keys(&opens[0]);
        rode.sort();
        assert_eq!(rode, ["by", "caller", "deadline", "method", "port"]);
        c.close();
    }
}

/// A question to the site itself counts as a call on the host connection:
/// asked when the connection was nearly quiet for [`HOLD`], it leaves it
/// fresh, so the next call goes on it and none is given up under use.
#[test]
fn a_question_to_the_site_keeps_the_host_connection() {
    let host = Host::start();
    let edge = edge(host.dir.clone(), Who::Cycle);
    let mut up = Upstream::new(&edge);
    let ask = Ask {
        port: Port::Site,
        method: "read-page".into(),
        args: page(p::SitePage::Project),
    };
    let first = up.ask(&ask, now_secs(), &mut Vec::new());
    assert!(matches!(first, Reply::Answer(_)), "{first:?}");
    let live = up.conn.as_mut().expect("a connection");
    live.last = Instant::now()
        .checked_sub(HOLD - Duration::from_secs(2))
        .expect("a time before now");
    let second = up.ask(&ask, now_secs(), &mut Vec::new());
    assert!(matches!(second, Reply::Answer(_)), "{second:?}");
    assert_eq!(up.generation, 1, "both rode one connection");
    let quiet = up.conn.as_ref().expect("still held").last.elapsed();
    assert!(quiet < HOLD / 2, "quiet for {quiet:?} after a call");
}

/// Through an adapter host: the address is the one the item's own read gives,
/// no request is made for it, whether the item is there or not, and the
/// connection's later reads are lent their own credential as before.
#[test]
fn an_address_costs_no_request_and_is_the_items_own() {
    for who in sessions() {
        let world = World::new()
            .ticket(3, |t| t.title("plan"))
            .with_account("pat", AccountKind::Person, Standing::Write)
            .person("pat", "pat")
            .named("acme/widget");
        let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
        let served = Served::temp(site).expect("served");
        let mut c = Container::on(edge(served.dir().to_path_buf(), who.clone()));
        let before = world.held();
        let of = |c: &mut Container, n| address(c, Port::Tickets, "link", own(n));
        let link = of(&mut c, 3);
        assert_eq!(link.as_deref(), Some("https://fake.test/acme/widget/b/3"));
        let absent = of(&mut c, 4040);
        assert_eq!(
            absent.as_deref(),
            Some("https://fake.test/acme/widget/b/4040")
        );
        let project = page(p::SitePage::Project);
        let project = address(&mut c, Port::Site, "read-page", project);
        assert_eq!(project.as_deref(), Some("https://fake.test/acme/widget"));
        assert_eq!(world.sent(), 0, "{who:?}: an address was asked of the site");
        assert_eq!(world.held(), before, "{who:?}");
        // The handle the address opened with nothing lent serves a read, which
        // is lent its own.
        let args = (bp(3), p::Depth::Cut { notes: 0 });
        c.ask(
            Port::Blueprints,
            "blueprint",
            encode(&args).expect("encodes"),
        );
        let item = c.until_end().last().and_then(|b| b.get("ok"));
        let read: p::Got<p::Blueprint> = decode(&item.expect("an answer")).expect("reads");
        assert_eq!(Some(read.expect("there").link.as_str()), link.as_deref());
        let key = p::TicketKey::Number(3.try_into().expect("a number"));
        let args = (key, p::Depth::Cut { notes: 0 }, None::<p::Window>);
        c.ask(Port::Tickets, "ticket", encode(&args).expect("encodes"));
        let item = c.until_end().last().and_then(|b| b.get("ok"));
        let read: p::Got<p::Ticket> = decode(&item.expect("an answer")).expect("reads");
        assert!(read.is_ok(), "{who:?}: {read:?}");
        assert_eq!(world.sent(), 2, "{who:?}");
        c.close();
    }
}

/// A cite or a page that is not of this project's items is refused, and the
/// host hears nothing of it.
#[test]
fn what_is_not_this_projects_is_refused_and_nothing_is_asked() {
    let away = p::Ref::Elsewhere {
        project: p::ProjectName::new("acme/other"),
        item: p::ItemName::new("7"),
    };
    let key = p::TicketKey::Key(p::KeyText::new("acme/other:7").expect("a key"));
    for who in sessions() {
        let host = Host::start();
        let mut c = Container::on(edge(host.dir.clone(), who.clone()));
        for (port, method, args) in [
            (
                Port::Tickets,
                "link",
                cite(p::Cite::Blueprint(away.clone())),
            ),
            (
                Port::Tickets,
                "link",
                cite(p::Cite::Ticket(p::Ref::Here(key.clone()))),
            ),
            (
                Port::Tickets,
                "link",
                cite(p::Cite::Account(p::Login::new("mallory"))),
            ),
            (
                Port::Site,
                "read-page",
                page(p::SitePage::Tickets(p::Filter::default())),
            ),
        ] {
            c.ask(port, method, args);
            let end = c.until_end();
            let last = end.last().expect("an end");
            assert_eq!(last.text("outcome"), Some("refused"), "{who:?} {method}");
        }
        // The site's other questions are on no row.
        for method in ["page", "meter", "names-in", "project-of"] {
            c.ask(Port::Site, method, Item::Null);
            let end = c.until_end();
            let last = end.last().expect("an end");
            assert_eq!(last.text("outcome"), Some("forbidden"), "{who:?} {method}");
        }
        assert!(host.seen().is_empty(), "{who:?}: the host was asked");
        c.close();
    }
}
