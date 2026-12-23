//! The server takes the host's private names on its command line. A bot
//! email of the setup and a host named for a piece of a key's marker stop
//! no server: the start must reach its bind with them.

use std::fs;
use std::process::Command;
use tehas_core::testdir::TestDir;

const BIN: &str = env!("CARGO_BIN_EXE_tehas-mcp");
const K1: &str = "abcdefghijklmnopqrstuvwxyz012345";

#[test]
fn a_bot_email_and_marker_pieces_of_names_stop_no_server_start() {
    let d = TestDir::new("mask-bot-email");
    let mut dirs: Vec<String> = Vec::new();
    for name in ["live", "sessions", "logs"] {
        let p = d.path().join(name);
        fs::create_dir_all(&p).unwrap();
        dirs.push(p.to_str().unwrap().to_string());
    }
    let bot = "42+dana[bot]@users.noreply.github.com".to_string();
    let args: Vec<String> = [
        "--live",
        &dirs[0],
        "--sessions",
        &dirs[1],
        "--logs",
        &dirs[2],
        "--listen",
        // An address of the documentation range no host holds: the bind
        // fails, and no name is asked of the machine's resolver.
        "192.0.2.1:1",
        "--server-version",
        "v1",
        "--private",
        &bot,
        "--private",
        "open",
        "--private",
        "info",
        "--private",
        "block",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let out = Command::new(BIN)
        .args(&args)
        .env("TEHAS_MCP_KEYS", K1)
        .env_remove("TEHAS_MCP_DASHBOARD_KEYS")
        // The case is the bind alone: an adapter home or socket of the
        // runner's own must not make the server check in before it binds.
        .env_remove(tehas_core::features::ADAPTER_SOCK_VAR)
        .env_remove("TEHAS_HOME")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!err.contains("which the mask writes"), "{err}");
    assert!(!err.contains("piece of a private key's marker"), "{err}");
    assert!(
        err.contains("cannot listen"),
        "the server died before its bind: {err}"
    );
}
