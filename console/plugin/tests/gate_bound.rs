//! The work a refresh does to work out the policy of its view's pages, once
//! when it swaps the view in, is bounded: each page at the view's cap
//! (512 KiB) that the sixth and seventh reviews found slow or large, and
//! their mixes, as a view of its own, is kept on a thread of the default
//! 2 MiB stack in under 1 s in a release build (`cargo test --release -p
//! tehas-plugin --test gate_bound`) and in under 256 MiB more than the
//! test held before. A debug build is held to the memory bound and to 20
//! seconds. The gate reads no page on a request, which the gate's own
//! tests hold with a count of reads.

#[path = "../../core/tests/bound/mod.rs"]
mod bound;

use bound::*;
use std::time::Duration;
use tehas_core::testdir::TestDir;
use tehas_plugin::gate::{csp, KIT_MAP, PAGE_MAX};

#[test]
fn every_page_at_the_cap_is_kept_in_bounded_time_and_memory() {
    let mut cases = pages(
        "it builds or compares more than 65536 elements, 262144 attributes or 4194304 bytes of attributes",
        "it has an element with more than 256 attributes",
        "it nests elements deeper than 512",
    );
    for place in ["body", "title", "script", "attribute"] {
        cases.push(("NUL bytes", nuls(CAP, place), None));
    }
    let dir = TestDir::new("gate-bound");
    let mut wrong = Vec::new();
    for (i, (name, page, why)) in cases.into_iter().enumerate() {
        let size = page.len();
        assert!(size <= CAP, "{name}: {size}");
        let view = dir.join(format!("v{i}"));
        std::fs::create_dir_all(&view).unwrap();
        std::fs::write(view.join("index.html"), &page).unwrap();
        let at = view.clone();
        let (n, took, peak): (usize, Duration, usize) =
            measured(move || csp::keep(&at, KIT_MAP, PAGE_MAX).unwrap());
        let kept = csp::kept(&view, page.as_bytes()).expect(name);
        let said = n == 1
            && match why {
                Some(w) => kept.plain.as_ref().is_err_and(|g| g == w),
                None => kept.plain.is_ok(),
            };
        eprintln!("{name}: {size} B, {took:?}, {} KiB", peak >> 10);
        if !said || took > TIME || peak > MEMORY {
            wrong.push((name, took, peak >> 10, kept.plain.err()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
