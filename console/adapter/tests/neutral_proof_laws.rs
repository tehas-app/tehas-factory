//! The fixture proof of measure 4a: a writer that runs only under
//! `TEHAS_NEUTRAL_PROOF` and the laws that keep the committed proof
//! honest. The writer answers through the served neutral host and writes
//! the digest of the bytes that ran; the laws bind it to today's bytes.
//! The writer is an ignored test, so no other run calls it passed. Its
//! command, from the root of the checkout, writes .tehas/riphub-neutral.proof:
//!
//! ```text
//! TEHAS_NEUTRAL_PROOF=1 cargo nextest run --locked --manifest-path console/Cargo.toml \
//!   -p tehas-adapter --test neutral_proof_laws --run-ignored only the_proof_writer
//! ```

pub mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use common::{full, plain, runtime, temp, test_config, C, PLAIN_ANSWER, PLAIN_NAME};
use tehas_adapter::host;
use tehas_adapter_api::{operator, sockets::Socket};
use tehas_ports as p;

/// The proof the tag tool reads at the head, beside the tree.
fn proof_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tehas/riphub-neutral.proof")
}

/// The committed proof's text. The writer writes it under the gate.
fn proof_text() -> String {
    assert!(proof_path().exists(), "the proof is missing");
    fs::read_to_string(proof_path()).expect("the proof reads")
}

/// Today's UTC day, `YYYY-MM-DD`: civil-from-days of the days since the
/// epoch, `z` being 1970-01-01 at offset 719468.
fn today() -> String {
    let now = SystemTime::now();
    let secs = now.duration_since(UNIX_EPOCH).expect("the clock").as_secs();
    let z = secs as i64 / 86400 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe as i64 + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The writer of the fixture proof of measure 4a. The digest is the
/// digest of the bytes that ran, never typed by hand: a change of the
/// WIT under `api/adapter` or of the test generator falls the digest law
/// and asks for a new gated run. The tag tool compares the tag's day with
/// nothing: from a beta on it refuses a proof dated later than today, and
/// of an alpha it asks nothing.
#[test]
#[ignore = "writes the committed proof: needs TEHAS_NEUTRAL_PROOF"]
fn the_proof_writer_writes_the_digest_of_the_bytes_that_ran() {
    assert!(
        std::env::var_os("TEHAS_NEUTRAL_PROOF").is_some(),
        "the writer runs only under TEHAS_NEUTRAL_PROOF"
    );
    let bytes = plain();
    let sock = temp();
    fs::write(sock.join("plain.wasm"), &bytes).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("plain.wasm"));
    let rt = runtime(&cfg);
    assert_eq!(rt.held(), None, "the entry rules the plain bytes");
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    assert!(!site.realms().is_empty(), "the realm the component serves");
    let h = site.tickets(&full(), C).expect("the handle opens");
    let cite = h.cite(&p::Cite::Account(p::Login::new("someone")));
    assert_eq!(cite, PLAIN_ANSWER, "the host answers as plain");
    let hash = tehas_core::sum::sha256_hex(&bytes);
    let text = format!(
        "fixture={PLAIN_NAME}\ndigest={hash}\nhost=tehas-adapter {}\nday={}\n",
        env!("CARGO_PKG_VERSION"),
        today()
    );
    let tmp = proof_path().with_file_name("riphub-neutral.proof.tmp");
    fs::write(&tmp, &text).expect("the proof goes");
    fs::rename(&tmp, proof_path()).expect("the proof lands");
}

#[test]
fn the_committed_proof_names_the_fixture_that_runs() {
    // The bytes the generator writes today must hash to what the run wrote.
    let text = proof_text();
    let keys = ["fixture", "digest", "host", "day"];
    let mut held: Vec<(&str, &str)> = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let Some((key, value)) = line.split_once('=') else {
            panic!("the proof has a line that is not key=value: {line}");
        };
        let (key, value) = (key.trim(), value.trim());
        assert!(keys.contains(&key), "the key {key} is unknown");
        assert!(!value.is_empty(), "no value given for {key}");
        assert!(!held.iter().any(|(k, _)| *k == key), "duplicate key {key}");
        held.push((key, value));
    }
    let value = |key: &str| -> &str {
        let hit = held.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        hit.unwrap_or_else(|| panic!("the proof has no line for {key}"))
    };
    assert_eq!(value("fixture"), PLAIN_NAME, "no fixture that runs");
    let host = value("host");
    assert!(host.starts_with("tehas-adapter"), "no host of the adapter");
    let b = value("day").as_bytes();
    let ds = |r: &[u8]| r.iter().all(u8::is_ascii_digit);
    let shape = b.len() == 10 && b[4] == b'-' && b[7] == b'-';
    assert!(
        shape && ds(&b[..4]) && ds(&b[5..7]) && ds(&b[8..]),
        "the day is not a UTC day"
    );
    let hash = tehas_core::sum::sha256_hex(&plain());
    let named = value("digest");
    assert_eq!(hash, named, "today's bytes hash elsewhere");
}

#[test]
fn the_bytes_the_digest_names_load_and_are_gated() {
    // The same served path as the writer's law, on the bytes the proof names.
    let text = proof_text();
    let named = text.lines().find_map(|l| l.strip_prefix("digest="));
    let named = named.expect("the proof names a digest").trim();
    let bytes = plain();
    let sock = temp();
    fs::write(sock.join("plain.wasm"), &bytes).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("plain.wasm"));
    let rt = runtime(&cfg);
    assert_eq!(rt.held(), None, "the entry rules the bytes that ran");
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    let h = site.tickets(&full(), C).expect("the handle opens");
    let cite = h.cite(&p::Cite::Account(p::Login::new("someone")));
    assert_eq!(cite, PLAIN_ANSWER, "the host answers the bytes");
    let hash = tehas_core::sum::sha256_hex(&bytes);
    assert_eq!(hash, named, "the digest is not of these bytes");
}

/// The stems of `text`'s `mod` lines gated by `gated` on the line before.
fn gated_mods(text: &str, gated: &str) -> Vec<String> {
    let mut prev = "";
    let mut out = Vec::new();
    for line in text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        let stem = line.strip_prefix("pub ").unwrap_or(line);
        if prev == gated {
            if let Some(s) = stem.strip_prefix("mod ").and_then(|r| r.strip_suffix(';')) {
                out.push(s.to_string());
            }
        }
        prev = line;
    }
    out
}

/// Every `.rs` file under `dir`, however deep.
fn walked(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).expect("the source walks") {
        let path = entry.expect("an entry of the walk").path();
        if path.is_dir() {
            out.extend(walked(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out
}

/// The lines of the single item a `gated` line gates, from the gate to the item's end.
fn freed_from(lines: &[&str], gated: &str) -> Vec<bool> {
    let mut freed = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim() != gated {
            i += 1;
            continue;
        }
        let (mut end, mut depth) = (i + 1, 0i32);
        while end < lines.len() {
            let t = lines[end].trim();
            depth += t.matches('{').count() as i32 - t.matches('}').count() as i32;
            if depth < 0 || (depth == 0 && t.ends_with(&[';', '}', ','][..])) {
                break;
            }
            end += 1;
        }
        for slot in freed.iter_mut().take(end + 1).skip(i + 1) {
            *slot = true;
        }
        i = end + 1;
    }
    freed
}

/// The shipped host carries no foreign word, read without regard to case:
/// they stand under `src` in gated items, gated files, and one table line.
#[test]
fn the_shipped_host_under_the_source_holds_no_foreign_word() {
    let banned = [["gi", "t", "hub"].concat(), ["graph", "ql"].concat()];
    let gated = ["#[cfg(", "test)]"].concat();
    let kind = ["Graph", "ql"].concat();
    let mut texts: Vec<(PathBuf, String)> = Vec::new();
    let mut named: Vec<String> = Vec::new();
    for file in walked(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
        let text = fs::read_to_string(&file).expect("the source reads");
        named.extend(gated_mods(&text, &gated));
        texts.push((file, text));
    }
    for (file, text) in &texts {
        let stem = file
            .file_stem()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let free = (stem.ends_with("_tests") || stem.ends_with("_laws")) && named.contains(&stem);
        let lines: Vec<&str> = text.lines().collect();
        let freed = freed_from(&lines, &gated);
        let on_table = file.to_string_lossy().ends_with("host/table.rs");
        for (no, line) in lines.iter().enumerate() {
            if free || freed[no] {
                continue;
            }
            let low = line.to_lowercase();
            for word in &banned {
                for (at, _) in low.match_indices(word.as_str()) {
                    let said = line.get(at..at + word.len()).unwrap_or("");
                    if !(on_table && no + 1 == 1180 && said == kind) {
                        panic!("carries a foreign word at {}:{}", file.display(), no + 1);
                    }
                }
            }
        }
    }
}
