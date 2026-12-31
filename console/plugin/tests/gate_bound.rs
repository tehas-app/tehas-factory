//! The work a refresh does to work out the policy of its view's pages, once
//! when it swaps the view in, is bounded. It reads a page of at most 512
//! KiB and 16 MiB of pages in all; a larger page is not read, and the pages
//! past 16 MiB are marked, unread. Each page at 512 KiB that the sixth and
//! seventh reviews found slow or large, and their mixes, as a view of its
//! own, is kept on a thread of the default 2 MiB stack in under 1 s of
//! processor time in a release build (`cargo test --release -p tehas-plugin --test
//! gate_bound`), a page of 8 MiB is not read, and a view of 16 MiB of the
//! slowest of them is kept in under 60 s, each in under 256 MiB more than
//! the test held before. A debug build is held to the memory bound and to
//! 7 seconds a page; the view of 16 MiB runs in a release build only. The
//! gate reads no page on a request, which the gate's own tests hold with a
//! count of reads.

#[path = "../../core/tests/bound/mod.rs"]
mod bound;

use bound::*;
use std::time::Duration;
use tehas_core::testdir::TestDir;
use tehas_plugin::gate::{csp, KIT_MAP};

/// The bound of the work a refresh does on a view of 16 MiB of the
/// slowest pages, done once, in a release build.
#[cfg(not(debug_assertions))]
const VIEW_TIME: Duration = Duration::from_secs(60);

/// How many policy records keep says it wrote.
fn records(wrote: &std::collections::BTreeMap<String, Option<String>>) -> usize {
    wrote.keys().filter(|k| k.starts_with("policy/")).count()
}

/// The tests here count the bytes held by the whole binary and time
/// their work, so they run one at a time.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The measure of these laws: work that waits, as on a busy machine, has
/// taken no time, and work that goes on has.
#[test]
fn a_wait_is_not_counted_and_work_is() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let long = Duration::from_millis(300);
    let ((), waited, _) = measured(move || std::thread::sleep(long));
    assert!(waited < long / 3, "{waited:?}");
    let ((), worked, _) = measured(move || {
        let mut n = 0u64;
        while n < 200_000_000 {
            n = std::hint::black_box(n + 1);
        }
    });
    assert!(worked > Duration::from_millis(20), "{worked:?}");
}

#[test]
fn every_page_at_the_cap_is_kept_in_bounded_time_and_memory() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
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
            measured(move || records(&csp::keep(&at, KIT_MAP).unwrap()));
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

/// A page past 512 KiB, 8 MiB of NUL bytes in a script, is not read: it
/// gets no kept policy, at once.
#[test]
fn a_page_of_8_mib_is_not_read() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let page = nuls(8 << 20, "script");
    assert_eq!(page.len(), 8 << 20);
    let dir = TestDir::new("gate-bound-8");
    let view = dir.join("v");
    std::fs::create_dir_all(&view).unwrap();
    std::fs::write(view.join("index.html"), &page).unwrap();
    let at = view.clone();
    let ((n, reads), took, peak) = measured(move || {
        let before = csp::reads();
        let n = records(&csp::keep(&at, KIT_MAP).unwrap());
        (n, csp::reads() - before)
    });
    eprintln!(
        "8 MiB of NUL bytes in a script: {took:?}, {} KiB",
        peak >> 10
    );
    assert_eq!((n, reads), (0, 0));
    assert_eq!(csp::kept(&view, page.as_bytes()), None);
    assert!(took < TIME && peak < MEMORY, "{took:?} {peak}");
}

/// A view of 16 MiB of pages, each 512 KiB of NUL bytes in a script, the
/// slowest page the tests know, and one page more: the 32 pages within 16
/// MiB are kept, the one past it gets none and is marked past, in under
/// VIEW_TIME and 256 MiB. In a release build only.
#[cfg(not(debug_assertions))]
#[test]
fn a_view_of_16_mib_is_kept_in_bounded_time_and_memory() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TestDir::new("gate-bound-16");
    let view = dir.join("v");
    std::fs::create_dir_all(&view).unwrap();
    let pages: Vec<String> = (0..33u8)
        .map(|i| {
            let mark = char::from(b'A' + i);
            nuls(CAP, "script").replacen("<title>x", &format!("<title>{mark}"), 1)
        })
        .collect();
    for (i, page) in pages.iter().enumerate() {
        assert_eq!(page.len(), CAP);
        std::fs::write(view.join(format!("p{i:02}.html")), page).unwrap();
    }
    let at = view.clone();
    let (n, took, peak) = measured(move || records(&csp::keep(&at, KIT_MAP).unwrap()));
    eprintln!("16 MiB of pages: {took:?}, {} KiB", peak >> 10);
    assert_eq!(n, 32);
    for (i, page) in pages.iter().enumerate() {
        assert_eq!(
            csp::kept(&view, page.as_bytes()).is_some(),
            i < 32,
            "p{i:02}"
        );
        assert_eq!(
            csp::past(&view, std::path::Path::new(&format!("p{i:02}.html"))),
            i == 32,
            "p{i:02}"
        );
    }
    assert!(took < VIEW_TIME && peak < MEMORY, "{took:?} {peak}");
}
