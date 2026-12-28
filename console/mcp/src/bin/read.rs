//! tehas-read: the program of the read interface
//! (docs/specs/2026-12-24-read-interface.md).
//!
//!   tehas-read front ...    the part on the host (mcp::read_front)
//!
//! Exit 78 on any other word.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = match args.first().map(String::as_str) {
        Some("front") => mcp::read_front::main(&args[1..]),
        _ => {
            eprintln!("usage: tehas-read front ...");
            78
        }
    };
    std::process::exit(status.into());
}
