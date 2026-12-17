// tehas-adapter: the adapter host of one instance (plugin spec 10.5),
// run as tehas-ad-<id> by tehas-ad-<id>.service from ~/tehas/libexec.
// It runs the adapter's wasm instance and serves the caller sockets of
// the instance; it is never on PATH, and no person runs it.
//
// Usage:
//   tehas-adapter                serve the caller sockets (the unit's call)
//   tehas-adapter --fetch-only   the fetch-only one-shot of 10.8, the
//                                fetch unit's call: no port calls, no
//                                token, no component loaded
//   tehas-adapter --help         this text
//
// Exit statuses: 0 when a fetch-only run found nothing to fetch; 64 for
// an argument that is none of these; 78 when a setting, a record or a
// file the host reads is missing or malformed, before it binds a socket
// or reads a spool (hard rule 2). A refused component is no failure:
// the host keeps serving and every call answers as a host that cannot
// be reached (10.7), which no caller reads as an answer.

use std::process::exit;
use std::sync::Arc;

use tehas_adapter::{config, fetch, host};

const USAGE: &str = concat!(
    "tehas-adapter: the adapter host of one instance (plugin spec 10.5)\n",
    "  tehas-adapter                serve the caller sockets\n",
    "  tehas-adapter --fetch-only   the fetch-only one-shot of 10.8\n",
    "  tehas-adapter --help         this text\n",
);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => serve(),
        ["--fetch-only"] => fetch_only(),
        ["--help"] | ["-h"] => {
            tehas_core::out!("{USAGE}");
            exit(0);
        }
        [arg, ..] => {
            eprintln!("tehas-adapter: unknown argument: {arg}");
            eprint!("{USAGE}");
            exit(64);
        }
    }
}

/// Read what the host must be, bind the sockets, and answer them until
/// the process ends.
fn serve() -> ! {
    let own = rustix::process::geteuid().as_raw();
    let cfg = match config::from_env(own) {
        Ok(cfg) => cfg,
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    };
    // The site serves no named host yet: the adapter's site and its hosts
    // are to come with each call once the selector brings them, and until
    // then a remote crosses to no host at all. The upstream is the
    // config's, read at start: a setting or a credential of it that does
    // not read stopped the host above with 78, and a client certificate
    // outside its dates was told there and is served, each call held.
    // The release's own words ride the open: the pin, the default
    // entries, and the plugin name the one adapter entry at the pin's
    // commit gives. Where they or the files beside the component are not
    // the release's, the open still answers and the host serves held.
    let rt = match host::Runtime::open(
        &cfg.component,
        &cfg.id,
        &[],
        cfg.repo.as_deref(),
        &host::Release::SHIPPED,
    ) {
        Ok(rt) => rt,
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    };
    if let Some(why) = rt.held() {
        eprintln!("tehas-adapter: the adapter is held: {why}; every call answers as a host that cannot be reached");
    }
    match host::bind_and_serve(&cfg, Arc::new(rt)) {
        Ok(threads) => {
            for thread in threads {
                let _ = thread.join();
            }
            exit(0);
        }
        Err(why) => {
            eprintln!(
                "tehas-adapter: the sockets of {} will not bind: {why}",
                cfg.sock_dir.display()
            );
            exit(78);
        }
    }
}

/// The one-shot of 10.8: the spool, and nothing else.
fn fetch_only() -> ! {
    let own = rustix::process::geteuid().as_raw();
    let cfg = match config::from_env(own) {
        Ok(cfg) => cfg,
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    };
    match fetch::run(&cfg) {
        Ok(()) => exit(0),
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    }
}
