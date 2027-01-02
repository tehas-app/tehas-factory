//! `tehas-read serve`, as its container runs it:
//!
//!   tehas-read serve --home <dir> --front <socket> [--private <name>]...
//!
//! `<dir>` has `live`, `mcp`, `logs` and `read` of the factory's home, and
//! `<socket>` is that of the part on the host. TEHAS_MCP_MASK has the salted
//! sums of the host's secret values. Without it a log would show here what the
//! MCP server hides, so the server does not start.
//!
//! Standard output is for the part on the host alone, which writes down who read
//! which log, and standard input is its answer (`super::told`).
//!
//! Exit 78 for an argument, for TEHAS_MCP_MASK, or for a certificate that is
//! missing or broken; 1 when the socket has been away for 3 seconds.
//!
//! No word of an argument or of the environment is printed: a key could stand
//! in one by mistake.

use super::log_places::LogPlaces;
use super::respond::Factory;
use super::say;
use super::serve::Server;
use super::tls::Certificate;
use super::told::AccessLog;
use crate::tools::{no_links, Dirs};
use std::path::PathBuf;
use std::sync::Arc;
use tehas_core::home::Home;
use tehas_core::mask;
use tehas_core::read_folder::ReadFolder;

pub const USAGE: &str =
    "usage: tehas-read serve --home <dir> --front <socket> [--private <name>]...";
/// A setting is missing or malformed.
pub const BAD_CONFIG: u8 = 78;

struct Given {
    home: PathBuf,
    front: PathBuf,
    private: Vec<String>,
}

/// `args` come after the word `serve`.
fn given(args: &[String]) -> Result<Given, String> {
    let (mut home, mut front, mut private) = (None, None, Vec::new());
    for (at, pair) in args.chunks(2).enumerate() {
        let at = 2 * at + 1;
        let [name, value] = pair else {
            return Err(format!(
                "argument {at} after serve is unknown or has no value"
            ));
        };
        let is_new = match name.as_str() {
            "--home" => home.replace(PathBuf::from(value)).is_none(),
            "--front" => front.replace(PathBuf::from(value)).is_none(),
            "--private" => {
                private.push(value.clone());
                true
            }
            _ => false,
        };
        if !is_new {
            return Err(format!(
                "argument {at} after serve is unknown or given twice"
            ));
        }
    }
    Ok(Given {
        home: home.ok_or("--home is missing")?,
        front: front.ok_or("--front is missing")?,
        private,
    })
}

fn server(home: PathBuf, private: &[String], access: AccessLog) -> Result<Server, &'static str> {
    mask::set_private(private).map_err(|_| "a name of --private cannot be hidden")?;
    let sums = std::env::var("TEHAS_MCP_MASK").map_err(|_| "TEHAS_MCP_MASK is not set")?;
    mask::set_sums(&sums).map_err(|_| "TEHAS_MCP_MASK cannot be read")?;
    let home = Home::new(home);
    let keys = ReadFolder::of(&home);
    let certificate = Certificate::open(keys.clone())
        .ok_or("read/current.pem is missing or is no private key with its certificate")?;
    let dirs = Dirs {
        live: home.live_dir(),
        sessions: home.root().join("mcp"),
        logs: home.root().join("logs"),
        links: no_links,
    };
    let logs = LogPlaces::default();
    let factory = Factory {
        dirs,
        keys,
        logs,
        access,
    };
    Ok(Server::new(factory, certificate))
}

pub fn main(args: &[String]) -> u8 {
    // What a panic says could hold a value. Where it stopped is enough.
    std::panic::set_hook(Box::new(|info| {
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()));
        say(&format!("stopped at {}", at.unwrap_or_default()));
    }));
    let Given {
        home,
        front,
        private,
    } = match given(args) {
        Ok(given) => given,
        Err(why) => {
            say(&why);
            say(USAGE);
            return BAD_CONFIG;
        }
    };
    let hears = std::io::BufReader::new(std::io::stdin());
    // A new start may mend it, so it is not 78.
    let Ok(access) = AccessLog::to_the_host(std::io::stdout(), hears) else {
        say("a thread for the access log cannot start");
        return 1;
    };
    let server = match server(home, &private, access) {
        Ok(server) => server,
        Err(why) => {
            say(why);
            return BAD_CONFIG;
        }
    };
    say("serving");
    Arc::new(server).run(&front);
    say("the socket of the part on the host is gone");
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const CHILD: &str = "TEHAS_TEST_READ_PANIC";

    // Harm: a value that stands in a panic's words goes to the unit's journal.
    // The hook is the whole process's, so the test runs itself in one of its
    // own.
    #[test]
    fn a_panic_says_where_and_not_what() {
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(main(&[]), BAD_CONFIG);
            let _ = std::thread::spawn(|| panic!("a value: {}", "Zq7")).join();
            std::process::exit(0);
        }
        let name = "read::program::tests::a_panic_says_where_and_not_what";
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        assert!(said.contains("tehas-read: stopped at "), "{said}");
        assert!(!said.contains("Zq7") && !said.contains("a value"), "{said}");
    }
}
