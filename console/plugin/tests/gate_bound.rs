//! The work the gate does to work out a page's policy, on every request,
//! is bounded: each page at the view's cap (512 KiB) that the sixth review
//! found slow or large, and their mixes, is answered on a thread of the
//! default 2 MiB stack, as the gate's own threads are, in under 250 ms in a
//! release build (`cargo test --release -p tehas-plugin --test gate_bound`)
//! and in under 128 MiB more than the test held before. A debug build is
//! held to the memory bound and to 20 seconds.

#[path = "../../core/tests/bound/mod.rs"]
mod bound;

use bound::*;
use std::time::Duration;
use tehas_plugin::gate::csp;

#[test]
fn every_page_at_the_cap_is_answered_in_bounded_time_and_memory() {
    let mut wrong = Vec::new();
    for (name, page, why) in pages(
        "it builds or compares more than 65536 elements or 262144 attributes",
        "it has an element with more than 256 attributes",
        "it nests elements deeper than 512",
    ) {
        let size = page.len();
        assert!(size <= CAP, "{name}: {size}");
        let (got, took, peak): (Result<String, String>, Duration, usize) =
            measured(move || csp::of(page.as_bytes(), "https://tehas.test").map_err(|r| r.why()));
        let said = match why {
            Some(w) => got.as_ref().is_err_and(|g| g == w),
            None => got.is_ok(),
        };
        eprintln!("{name}: {size} B, {took:?}, {} KiB", peak >> 10);
        if !said || took > TIME || peak > MEMORY {
            wrong.push((name, took, peak >> 10, got.err()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
