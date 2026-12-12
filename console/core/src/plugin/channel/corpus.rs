//! The hostile corpus of the channel between the operator and core:
//! every seed of `fuzz/corpora/core_channel/` walked through the decoders
//! of `tehas_core::plugin::channel` by an ordinary test, the seeds and
//! their mutations alike. A seed is named `<end>-<expect>--<what>.bin`:
//! `req` for a request frame, `rep` for an answer frame, and `expect` the
//! name of the refusal it must meet (`ok` for none). Every input answers a
//! frame or a named refusal, never a panic, and an input that is read
//! writes back to the same bytes.

use std::io::Cursor;
use std::path::PathBuf;

use super::{read_frame, Bad, Broken, Call, Frame, Reply, Request};

fn corpus() -> Vec<(String, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/corpora/core_channel");
    let mut seeds: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .expect("the corpus")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "bin"))
        .map(|path| {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .expect("a name")
                .to_string();
            (name, std::fs::read(&path).expect("a seed"))
        })
        .collect();
    seeds.sort();
    seeds
}

/// The refusal of one input: the frame first, by the buffer's decoder
/// and the stream's reader (which must agree), then its body as the end
/// names it. Ok holds the canonical bytes of what was read.
fn walk(end: &str, bytes: &[u8]) -> Result<Vec<u8>, Bad> {
    let frame = Frame::decode(bytes);
    let streamed = read_frame(&mut Cursor::new(bytes.to_vec()));
    match (&frame, &streamed) {
        (Ok(a), Ok(b)) => assert_eq!(a, b, "the two readers read two frames"),
        (Err(Bad::Truncated), Err(Broken::Closed)) if bytes.is_empty() => {}
        (Err(Bad::Trailing), Ok(_)) => {}
        (Err(a), Err(Broken::Bad(b))) => assert_eq!(a, b, "the two readers refuse apart"),
        other => panic!("the two readers disagree: {other:?}"),
    }
    let frame = frame?;
    match end {
        "req" => {
            let request = Request::decode(frame.call, &frame.body)?;
            assert_eq!(request.call(), frame.call);
            let body = request.encode().expect("a read request writes back");
            assert_eq!(body, frame.body, "a request reads two ways");
        }
        _ => {
            let reply = Reply::decode(frame.call, &frame.body)?;
            let body = reply.encode(frame.call).expect("a read answer writes back");
            assert_eq!(body, frame.body, "an answer reads two ways");
        }
    }
    Ok(frame.encode().expect("a read frame writes back"))
}

fn expected(result: &Result<Vec<u8>, Bad>) -> &'static str {
    match result {
        Ok(_) => "ok",
        Err(bad) => bad.name(),
    }
}

/// Law: each seed meets the refusal its name says, and a seed that reads
/// writes back to its own bytes.
#[test]
fn each_seed_meets_its_named_refusal() {
    let seeds = corpus();
    assert!(seeds.len() >= 60, "the corpus is thin: {}", seeds.len());
    for (name, bytes) in &seeds {
        let (end, rest) = name.split_once('-').expect("an end");
        let (expect, _) = rest.split_once("--").expect("an expectation");
        let result = walk(end, bytes);
        assert_eq!(expected(&result), expect, "{name}");
        if let Ok(written) = result {
            assert_eq!(&written, bytes, "{name} writes back other bytes");
        }
    }
}

/// Law: every mutation of every seed (each cut, a byte past the end, each
/// byte of the head and the first of the body set to each edge value, and
/// each length field at its extremes) answers a frame or a named refusal,
/// never a panic, and every body is walked as each call's request and
/// answer.
#[test]
fn every_mutation_of_every_seed_answers_without_a_panic() {
    let edges = [0u8, 1, 2, 0x7f, 0x80, 0xfe, 0xff];
    for (name, bytes) in corpus() {
        let (end, _) = name.split_once('-').expect("an end");
        let mut inputs: Vec<Vec<u8>> = (0..bytes.len()).map(|n| bytes[..n].to_vec()).collect();
        let mut long = bytes.clone();
        long.push(0);
        inputs.push(long);
        for at in 0..bytes.len().min(48) {
            for edge in edges {
                let mut odd = bytes.clone();
                odd[at] = edge;
                inputs.push(odd);
            }
        }
        for at in (10..bytes.len().saturating_sub(3)).step_by(4).take(16) {
            for value in [0u32, 1, 0x7fff_ffff, u32::MAX] {
                let mut odd = bytes.clone();
                odd[at..at + 4].copy_from_slice(&value.to_le_bytes());
                inputs.push(odd);
            }
        }
        for input in &inputs {
            let _ = walk(end, input);
            let body = input.get(10..).unwrap_or(&[]);
            for call in Call::ALL {
                let _ = Request::decode(call, body);
                let _ = Reply::decode(call, body);
            }
        }
    }
}
