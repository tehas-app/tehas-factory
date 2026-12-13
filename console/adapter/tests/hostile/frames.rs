//! Duplicated, reordered, and wrong-version frames (spec 10.10, row "A
//! replayed or reordered socket frame"). The code holds them in
//! `adapter-api/src/frame.rs` (`Connection::take`); today only the
//! `CallRule` of a call frame is pinned, indirectly, by
//! `adapter-api/tests/caller_laws.rs::a_frame_for_another_call_closes_
//! the_call_as_broken`. These laws drive `take` over a live socket
//! pair: a real unix socket carries the encoded frames, the peer side
//! reads them as the host's direction does, and each profile refusal
//! must close the connection.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

use tehas_adapter_api::frame::{
    decode, encode, Body, Calls, Closed, Connection, Frame, Kind, MAX_CHUNK, PROTOCOL_V,
};

fn frame(v: i64, seq: u64, call: u64, kind: Kind) -> Frame {
    Frame {
        v,
        seq,
        call,
        kind,
        body: Body::empty(),
    }
}

/// One direction over a live socket pair: the frames written by the
/// peer are read, decoded, and held against `take`, as the host's side
/// of a connection does. Each outcome the profile refuses is returned
/// in order; a frame that reads ends the walk.
fn drive(bytes_in: Vec<Frame>) -> Vec<Result<(), Closed>> {
    let (mut peer, mut host_side) = UnixStream::pair().expect("a socket pair");
    let writer = std::thread::spawn(move || {
        for f in bytes_in {
            peer.write_all(&encode(&f)).expect("the frame goes out");
        }
        peer.flush().expect("flushed");
        // Keep the peer alive until the reader has taken everything.
        std::thread::sleep(std::time::Duration::from_millis(100));
    });
    let mut got = Vec::new();
    let mut conn = Connection::new();
    let mut calls = Calls::new();
    loop {
        let mut head = [0u8; 4];
        if host_side.read_exact(&mut head).is_err() {
            break;
        }
        let len = u32::from_be_bytes(head) as usize;
        let mut body = vec![0u8; len];
        host_side.read_exact(&mut body).expect("the body comes");
        let mut all = head.to_vec();
        all.extend_from_slice(&body);
        let f = decode(&all).expect("the kit's own frames read");
        let took = conn.take(&f, &mut calls);
        let stop = took.is_err();
        got.push(took);
        if stop {
            break;
        }
    }
    writer.join().expect("the writer ends");
    got
}

/// The profile walk, on the pure side and over the socket: `take`
/// accepts a fresh connection's first frames.
fn accepted() -> bool {
    drive(vec![
        frame(PROTOCOL_V, 0, 1, Kind::Call),
        frame(PROTOCOL_V, 1, 1, Kind::End),
    ]) == vec![Ok(()), Ok(())]
}

/// A frame that repeats the last number closes the connection: over
/// the live socket pair, after the first frame was accepted.
#[test]
fn a_duplicated_seq_closes_the_connection() {
    assert!(accepted());
    assert_eq!(
        drive(vec![
            frame(PROTOCOL_V, 0, 1, Kind::Call),
            frame(PROTOCOL_V, 0, 1, Kind::End),
        ]),
        vec![Ok(()), Err(Closed::DuplicateSeq)]
    );
}

/// A frame that skips a number closes the connection.
#[test]
fn a_seq_gap_closes_the_connection() {
    assert_eq!(
        drive(vec![frame(PROTOCOL_V, 5, 1, Kind::Call)]),
        vec![Err(Closed::SeqGap)]
    );
    // The reorder of a good run closes it too.
    assert_eq!(
        drive(vec![
            frame(PROTOCOL_V, 0, 1, Kind::Call),
            frame(PROTOCOL_V, 2, 1, Kind::End),
        ]),
        vec![Ok(()), Err(Closed::SeqGap)]
    );
}

/// A frame of another protocol version closes the connection, whatever
/// its number and whatever its kind.
#[test]
fn a_wrong_version_closes_the_connection() {
    for (v, kind) in [
        (PROTOCOL_V + 1, Kind::Call),
        (0, Kind::End),
        (-7, Kind::Ack),
    ] {
        assert_eq!(
            drive(vec![frame(v, 0, 1, kind)]),
            vec![Err(Closed::WrongVersion)],
            "v {v} of {:?}",
            kind.name()
        );
    }
}

/// A chunk past the bound closes the connection: the stream's own
/// limit, held before anything of the body is used.
#[test]
fn a_chunk_past_the_bound_closes_the_connection() {
    let big = Frame {
        body: Body::bytes(vec![0u8; MAX_CHUNK + 1]),
        ..frame(PROTOCOL_V, 0, 1, Kind::Chunk)
    };
    assert_eq!(drive(vec![big]), vec![Err(Closed::ChunkTooBig)]);
    // A chunk at the bound is taken.
    let ok = Frame {
        body: Body::bytes(vec![0u8; MAX_CHUNK]),
        ..frame(PROTOCOL_V, 0, 1, Kind::Chunk)
    };
    assert_eq!(drive(vec![ok]), vec![Ok(())]);
}

/// The call rules close the connection: a second `call` for an id
/// already in flight, an `end` or a `cancel` for none in flight.
#[test]
fn the_call_rules_close_the_connection() {
    assert_eq!(
        drive(vec![
            frame(PROTOCOL_V, 0, 1, Kind::Call),
            frame(PROTOCOL_V, 1, 1, Kind::Call),
        ]),
        vec![Ok(()), Err(Closed::CallRule)],
        "two opens of one id"
    );
    assert_eq!(
        drive(vec![frame(PROTOCOL_V, 0, 9, Kind::End)]),
        vec![Err(Closed::CallRule)],
        "an end for none in flight"
    );
    assert_eq!(
        drive(vec![frame(PROTOCOL_V, 0, 9, Kind::Cancel)]),
        vec![Err(Closed::CallRule)],
        "a cancel for none in flight"
    );
    // An end for a call that closed is an end for none too.
    assert_eq!(
        drive(vec![
            frame(PROTOCOL_V, 0, 1, Kind::Call),
            frame(PROTOCOL_V, 1, 1, Kind::End),
            frame(PROTOCOL_V, 2, 1, Kind::End),
        ]),
        vec![Ok(()), Ok(()), Err(Closed::CallRule)]
    );
}
