//! What the tests of bounded work share: an allocator that counts the
//! bytes held, the bounds, and the pages at the view's cap (512 KiB) that
//! the sixth and seventh reviews found slow or large, and their mixes.
//! Read by `tehas-core`'s `page_bound` (vetting) and `tehas-plugin`'s
//! `gate_bound` (the policies a refresh keeps); each is a test binary of
//! its own, so the counted bytes are its own.
#![allow(dead_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

/// Counts the bytes held and the most held since the last reset; past
/// 1 GiB it gives no more, so a page that would take the machine's memory
/// stops the test instead.
pub struct Counted;

pub static HELD: AtomicUsize = AtomicUsize::new(0);
pub static PEAK: AtomicUsize = AtomicUsize::new(0);
const CEILING: usize = 1 << 30;

unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = HELD.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
        if now > CEILING {
            HELD.fetch_sub(layout.size(), Ordering::SeqCst);
            return std::ptr::null_mut();
        }
        PEAK.fetch_max(now, Ordering::SeqCst);
        // SAFETY: the layout is the caller's, passed on unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Ordering::SeqCst);
        // SAFETY: `ptr` was given by `alloc` above with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTED: Counted = Counted;

pub const CAP: usize = 512 * 1024;
/// The bound of the work on one plugin's pages, done once: vetting them
/// at install, or working out their policies when a refresh swaps its
/// view in. A dev build has tehas-core optimised, but not the parsers it
/// uses, so it is slower than a release build: 0.6 seconds for the slowest
/// page, and 1.8 with tehas-core unoptimised too. It is processor time.
pub const TIME: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(7)
} else {
    Duration::from_secs(1)
};
pub const MEMORY: usize = 256 << 20;
/// How long the work may take by the clock on the wall. It ends work that
/// hangs and says nothing of its speed, so it is far more than a busy machine
/// needs.
const HANGS: Duration = Duration::from_secs(300);

/// `head`, then `unit` as often as the page stays within `cap`, then `tail`.
pub fn fill(head: &str, unit: &str, tail: &str, cap: usize) -> String {
    let n = (cap - head.len() - tail.len()) / unit.len();
    format!("{head}{}{tail}", unit.repeat(n))
}

pub fn names(prefix: &str, n: usize) -> String {
    (0..n).map(|i| format!(" {prefix}{i}")).collect::<String>()
}

pub const TOP: &str = "<!doctype html><title>x</title>";

/// The sixth review's page: 505 bold elements, each with an attribute of
/// its own, so the tree builder rebuilds all 505 for every paragraph.
pub fn formatting(cap: usize) -> String {
    formatting_of(505, cap)
}

/// `n` bold elements of attributes of their own, then paragraphs: the most
/// elements a small page builds is with about as many bold elements as
/// paragraphs.
pub fn formatting_of(n: usize, cap: usize) -> String {
    let mut head = format!("{TOP}<p>");
    for i in 0..n {
        head.push_str(&format!("<b c{i}>"));
    }
    head.push_str("</p>");
    fill(&head, "<p>x</p>", "", cap)
}

/// The same with no attributes: each of the 14 formatting names three
/// times, the most the list keeps of one.
pub fn formatting_bare(cap: usize) -> String {
    let mut head = format!("{TOP}<p>");
    for name in [
        "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt",
        "u",
    ] {
        for _ in 0..3 {
            head.push_str(&format!("<{name}>"));
        }
    }
    head.push_str("</p>");
    fill(&head, "<p>x</p>", "", cap)
}

/// 100 bold elements of 256 attributes each, rebuilt for every paragraph.
pub fn formatting_wide(cap: usize) -> String {
    let mut head = format!("{TOP}<p>");
    for i in 0..100 {
        head.push_str(&format!("<b c{i}{}>", names("a", 255)));
    }
    head.push_str("</p>");
    fill(&head, "<p>x</p>", "", cap)
}

/// As many bold elements as nest, each of as many attributes as the cap
/// leaves room for: the tree builder compares each with every one before
/// it (the HTML standard's Noah's Ark clause).
pub fn formatting_compared(cap: usize) -> String {
    let mut head = format!("{TOP}<p>");
    let mut i = 0;
    let each = (cap - 4096) / 505;
    while head.len() + each < cap - 2048 && i < 505 {
        let mut tag = format!("<b c{i}");
        let mut a = 0;
        while tag.len() + 8 < each && a < 255 {
            tag.push_str(&format!(" a{a}"));
            a += 1;
        }
        head.push_str(&tag);
        head.push('>');
        i += 1;
    }
    head.push_str("</p>");
    fill(&head, "<p>x</p>", "", cap)
}

/// 500 bold elements of attributes of their own, then one closed and
/// another opened, each compared with the 500.
pub fn formatting_reopened(cap: usize) -> String {
    let mut head = format!("{TOP}<p>");
    for i in 0..500 {
        head.push_str(&format!("<b c{i}>"));
    }
    let mut page = head;
    let mut i = 0;
    while page.len() + 16 < cap {
        page.push_str(&format!("</b><b d{i}>"));
        i += 1;
    }
    page
}

/// 509 open elements, then 64,000 formatting elements opened and closed
/// under them, for each of which the tree builder's elements are counted.
pub fn formatting_under_509(_cap: usize) -> String {
    format!("{TOP}{}{}", "<div>".repeat(509), "<i></i>".repeat(64_000))
}

/// The sixth review's other page: one tag of about 75,000 attributes.
pub fn attributes(cap: usize) -> String {
    let mut page = format!("{TOP}<div");
    let mut i = 0;
    while page.len() + 16 < cap {
        page.push_str(&format!(" a{i}"));
        i += 1;
    }
    page.push('>');
    page
}

/// Tags of 256 attributes each, the most one may have, to the cap.
pub fn tags_of_256(cap: usize) -> String {
    fill(TOP, &format!("<div{}></div>", names("a", 256)), "", cap)
}

/// `<html>` tags that give the page's `html` element their attributes.
pub fn html_merged(cap: usize) -> String {
    let mut page = String::new();
    let mut i = 0;
    while page.len() + 2000 < cap {
        page.push_str(&format!("<html{}>", names(&format!("h{i}_"), 200)));
        i += 1;
    }
    page
}

/// 509 open elements, then end tags that match none of them, each of which
/// the tree builder looks for down the whole stack.
pub fn deep_end_tags(cap: usize) -> String {
    fill(&format!("{TOP}{}", "<div>".repeat(509)), "</x>", "", cap)
}

pub fn nested(_cap: usize) -> String {
    format!("{TOP}{}", "<div>".repeat(20_000))
}

pub fn tables(cap: usize) -> String {
    fill(TOP, "<table>a<br>", "", cap)
}

pub fn escape(page: &str) -> String {
    page.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The formatting page in a `srcdoc` four levels down, as large as the
/// cap allows.
pub fn srcdoc_nested(cap: usize) -> String {
    let nest = |inner: usize| {
        let mut page = formatting_of(250, inner);
        for _ in 0..4 {
            page = format!("<iframe srcdoc=\"{}\"></iframe>", escape(&page));
        }
        page
    };
    let mut inner = cap;
    loop {
        let page = nest(inner);
        if page.len() <= cap {
            return page;
        }
        inner = inner * cap / page.len() - 64;
    }
}

/// A `srcdoc` nested as deep as the cap allows.
pub fn srcdoc_deepest(cap: usize) -> String {
    let mut page = "<p>x</p>".to_string();
    loop {
        let next = format!("<iframe srcdoc=\"{}\"></iframe>", escape(&page));
        if next.len() > cap {
            return page;
        }
        page = next;
    }
}

/// Many small formatting pages, each in a `srcdoc` of its own.
pub fn srcdoc_many(cap: usize) -> String {
    let one = format!(
        "<iframe srcdoc=\"{}\"></iframe>",
        escape(&formatting_of(250, 4096))
    );
    fill(TOP, &one, "", cap)
}

/// The seventh review's page: one bold element with an attribute of
/// 262,144 bytes, rebuilt for every paragraph, each rebuilt element a copy
/// of the attribute's value as the read gives it.
pub fn attribute_bytes(cap: usize) -> String {
    let head = format!("{TOP}<p><b x=\"{}\"></p>", "A".repeat(262_144));
    fill(&head, "<p>x</p>", "", cap)
}

/// An italic element of the same attribute, rebuilt for every paragraph,
/// where a bold element around a block is closed by the adoption agency
/// of the tree builder, which moves and clones what is open between them.
pub fn attribute_bytes_adopted(cap: usize) -> String {
    let head = format!("{TOP}<p><i x=\"{}\"></p>", "A".repeat(262_144));
    fill(&head, "<p><b>y<div>x</b></div></p>", "", cap)
}

/// A page of NUL bytes, each an error of the tokenizer, in the body, a
/// title, a script and an attribute's value.
pub fn nuls(cap: usize, place: &str) -> String {
    let (head, tail) = match place {
        "title" => ("<!doctype html><title>", "</title>"),
        "script" => ("<!doctype html><title>x</title><script>", "</script>"),
        "attribute" => ("<!doctype html><title>x</title><p title=\"", "\">"),
        _ => ("<!doctype html><title>x</title><p>", ""),
    };
    fill(head, "\0", tail, cap)
}

/// The processor time this thread has used so far, as `testing::processor_time`
/// gives it, which the tests of tehas-core's own folder cannot reach. A thread that waits for a
/// processor uses none, so a busy machine adds nothing to what a law reads.
fn processor_time() -> Duration {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").expect("the thread's time");
    let nanos = stat.split(' ').next().and_then(|n| n.parse().ok());
    Duration::from_nanos(nanos.expect("a count of nanoseconds"))
}

/// What `f` gives, the processor time it took and the most memory it held
/// beyond what was held before, on a thread of the default 2 MiB stack. The
/// work is `f`'s own thread's: what it gave to another would not be counted.
pub fn measured<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> (T, Duration, usize) {
    let (works, ended) = channel::<()>();
    let work = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let _works = works;
            let before = HELD.load(Ordering::SeqCst);
            PEAK.store(before, Ordering::SeqCst);
            let start = processor_time();
            let got = f();
            let took = processor_time() - start;
            (got, took, PEAK.load(Ordering::SeqCst) - before)
        })
        .unwrap();
    // The channel closes when the thread is through, or has panicked.
    let hung = ended.recv_timeout(HANGS) == Err(RecvTimeoutError::Timeout);
    assert!(!hung, "the work did not end within {HANGS:?}");
    work.join().unwrap()
}

/// The pages of one file each.
pub fn pages(
    large: &'static str,
    wide: &'static str,
    deep: &'static str,
) -> Vec<(&'static str, String, Option<&'static str>)> {
    vec![
        ("formatting", formatting(CAP), Some(large)),
        (
            "formatting, no attributes",
            formatting_bare(CAP),
            Some(large),
        ),
        (
            "formatting of 256 attributes",
            formatting_wide(CAP),
            Some(large),
        ),
        ("formatting compared", formatting_compared(CAP), Some(large)),
        ("formatting reopened", formatting_reopened(CAP), Some(large)),
        (
            "formatting under 509 elements",
            formatting_under_509(CAP),
            None,
        ),
        ("75,000 attributes", attributes(CAP), Some(wide)),
        ("tags of 256 attributes", tags_of_256(CAP), None),
        ("html attributes merged", html_merged(CAP), Some(wide)),
        ("end tags under 509 elements", deep_end_tags(CAP), None),
        ("20,000 nested", nested(CAP), Some(deep)),
        ("tables to the cap", tables(CAP), Some(large)),
        ("one attribute rebuilt", attribute_bytes(CAP), Some(large)),
        (
            "one attribute adopted",
            attribute_bytes_adopted(CAP),
            Some(large),
        ),
    ]
}
