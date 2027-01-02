//! The work vetting does on a plugin's pages at the view's cap (512 KiB)
//! is bounded: each shape the sixth and seventh reviews found slow or
//! large, and their mixes, is vetted on a thread of the default 2 MiB
//! stack in under 1 s of processor time in a release build (`cargo test --release -p
//! tehas-core --features parsers --test page_bound`) and in under 256 MiB
//! more than the test held before. A debug build is held to the memory
//! bound and to 7 seconds. A page of NUL bytes, an error of the
//! tokenizer each, is refused with the first 16 errors and a count of
//! the rest.
#![cfg(feature = "parsers")]

mod bound;

use bound::*;
use std::time::Duration;
use tehas_core::plugin::{dist, manifest};

fn manifest() -> manifest::Manifest {
    manifest::read(
        br#"{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "asks": [], "timeout": 60, "driver": "dist/driver/main.js"}"#,
        "demo",
    )
    .unwrap()
}

/// A plugin's view files, each by its path and with its text.
type Files = Vec<(String, String)>;

const MAIN: &str =
    "import { fs } from \"tehas\";\nexport function run(ctx) { fs.write(\"/out/a\", ctx); }\n";

#[test]
fn every_page_at_the_cap_is_vetted_in_bounded_time_and_memory() {
    let large = "past 65536 elements, 262144 attributes or 4194304 bytes of attributes";
    let mut cases: Vec<(&str, Files, Option<&str>)> = pages(
        large,
        "an element with more than 256 attributes",
        "elements nested deeper than 512",
    )
    .into_iter()
    .map(|(n, page, why)| (n, vec![("dist/view/index.html".to_string(), page)], why))
    .collect();
    let one = |page: String| vec![("dist/view/index.html".to_string(), page)];
    cases.extend([
        (
            "formatting in a srcdoc 4 down",
            one(srcdoc_nested(CAP)),
            Some(large),
        ),
        (
            "srcdoc nested to the cap",
            one(srcdoc_deepest(CAP)),
            Some("a srcdoc nested deeper than 4"),
        ),
        (
            "formatting in many srcdocs",
            one(srcdoc_many(CAP)),
            Some(large),
        ),
        (
            "NUL bytes in the body",
            one(nuls(CAP, "body")),
            Some("more errors of the tokenizer, counted and not listed"),
        ),
        (
            "NUL bytes in a title",
            one(nuls(CAP, "title")),
            Some("more errors of the tokenizer, counted and not listed"),
        ),
        (
            "NUL bytes in a script",
            one(nuls(CAP, "script")),
            Some("more errors of the tokenizer, counted and not listed"),
        ),
        (
            "NUL bytes in an attribute",
            one(nuls(CAP, "attribute")),
            Some("more errors of the tokenizer, counted and not listed"),
        ),
        (
            "formatting in many pages",
            (0..CAP / 4200)
                .map(|i| (format!("dist/view/p{i}.html"), formatting_of(250, 4096)))
                .collect(),
            Some(large),
        ),
    ]);
    let m = std::sync::Arc::new(manifest());
    let mut wrong = Vec::new();
    for (name, view, why) in cases {
        let size: usize = view.iter().map(|(_, t)| t.len()).sum();
        assert!(size <= CAP, "{name}: {size}");
        let mut files = vec![("dist/driver/main.js".to_string(), MAIN.as_bytes().to_vec())];
        files.extend(view.into_iter().map(|(p, t)| (p, t.into_bytes())));
        let m = m.clone();
        let (got, took, peak): (Vec<String>, Duration, usize) =
            measured(move || dist::vet(&m, &files, tehas_core::plugin::hosts::shipped()).refusals);
        let got: Vec<String> = got
            .into_iter()
            .filter(|g| g.starts_with("dist/view/"))
            .collect();
        let said = match why {
            Some(w) => got.iter().any(|g| g.contains(w)),
            None => got.is_empty(),
        };
        eprintln!("{name}: {size} B, {took:?}, {} KiB", peak >> 10);
        if !said || took > TIME || peak > MEMORY {
            wrong.push((
                name,
                took,
                peak >> 10,
                got.into_iter().take(3).collect::<Vec<_>>(),
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
