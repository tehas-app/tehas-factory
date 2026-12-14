//! The system proxy variables set (spec 10.10; row "A plugin sends
//! through a system proxy"). The managed container's proxy is pinned in
//! `console/core/src/egress.rs`
//! (`a_container_gets_the_internal_network_and_the_proxy_in_both_
//! spellings`); on the adapter path there is no proxy by build: the
//! client is `hyper` with no pool, no h2 and no proxy, it dials only
//! what core resolved, and the egress takes no proxy setting. This law
//! proves the negative from the bytes: with the variables set in the
//! process, the request the fake reads is byte for byte the request it
//! reads without them, and a listener on the port the variables name
//! takes nothing.

use tehas_adapter_api::http::grant::Credential;

use super::supplier::{attack, decoy, fine, A};
use super::Host;
use super::{begin, chain, get, read_route, Plan};

/// The plain bytes of one request out, with the proxy variables of the
/// environment set or not.
fn plain_out(proxy_port: u16, with_env: bool) -> Vec<u8> {
    if with_env {
        std::env::set_var("HTTP_PROXY", format!("http://127.0.0.1:{proxy_port}"));
        std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{proxy_port}"));
        std::env::set_var("http_proxy", format!("http://127.0.0.1:{proxy_port}"));
        std::env::set_var("https_proxy", format!("http://127.0.0.1:{proxy_port}"));
        std::env::set_var("ALL_PROXY", format!("socks5h://127.0.0.1:{proxy_port}"));
        // NO_PROXY must not name the origin the law dials: exempting
        // api.example.com here would let a future client that follows
        // the proxy variables but honours NO_PROXY go direct with
        // byte-identical request bytes and no connection to the decoy,
        // and this law would stay green while the attack it names came
        // alive. An unrelated host keeps the law's bite on both kinds
        // of follower.
        std::env::set_var("NO_PROXY", "tehas-proxy-law-unused.invalid");
    }
    let f = attack(A, vec![fine()]);
    let mut c = chain(f, Plan::default());
    begin(
        &mut c,
        "tickets.list",
        Credential::None,
        vec![read_route()],
        0,
    );
    let got = c.gate.request(get());
    assert_eq!(got.map(|_| ()), Ok(()), "the request went direct");
    // The two texts that differ between two runs are the port of the
    // fake that took the connection, named in the host header, and the
    // call's deadline, which is wall clock to the second: two runs can
    // straddle a second. Everything else is compared whole.
    let port = c.supplier.port.to_string();
    let mut text =
        String::from_utf8_lossy(&c.supplier.plain()).replace(&format!(":{port}"), ":PORT");
    if let Some(i) = text.find("tehas-deadline: ") {
        let at = i + "tehas-deadline: ".len();
        if let Some(end) = text[at..].find("\r\n") {
            text.replace_range(at..at + end, "DEADLINE");
        }
    }
    text.into_bytes()
}

/// With the proxy variables of the environment set, the bytes the
/// egress sends are unchanged, and nothing leaves toward the proxy.
#[test]
fn proxy_variables_leave_the_egress_bytes_unchanged() {
    // The decoy: a listener on the port the variables name. It answers
    // nothing to anyone: a proxy it is not.
    let decoy = decoy();
    let proxy_port = decoy.port;
    let without = plain_out(proxy_port, false);
    let with = plain_out(proxy_port, true);
    for k in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "http_proxy",
        "https_proxy",
        "ALL_PROXY",
        "NO_PROXY",
    ] {
        std::env::remove_var(k);
    }
    assert!(
        !without.is_empty(),
        "the plain run made a request to compare against"
    );
    assert_eq!(
        with, without,
        "the bytes are byte for byte the same, variables set or not"
    );
    // Nothing reached the port the variables named.
    assert_eq!(decoy.accepts(), 0, "no connection toward the proxy");
}
