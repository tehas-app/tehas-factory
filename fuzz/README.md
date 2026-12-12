# The fuzz workspace (#3352)

One cargo-fuzz target per parser on the plugin path this build reaches,
each a thin binary over the fuzz body owned by the crate that holds the
parser (behind its default-off `fuzzing` feature):

| Target | What it feeds | Body |
| --- | --- | --- |
| `origins` | `origin_fault` of 10.1's vetting, and the admin `frame:` words of the grants | `tehas_core::fuzz::origins` |
| `grant_paths` | the world's call arguments: `RunPath`, `RepoPath`, `Rev`, `Sha`, `EntryPath` and `Name` parse, the first byte choosing the parser | `tehas_plugin_api::fuzz::grant_paths` |
| `gate_answer` | the reader of a gate answer: never an allow but an allow | `tehas_core::fuzz::gate_answer` |
| `page_js` | the page reader of vetting and the JavaScript reader of `dist/` | `tehas_core::fuzz::page_js` |
| `gate_paths` | the request path of the plugins' gate: `normalise`, `route`, `back` and `query` | `tehas_plugin::fuzz::gate_paths` |

This workspace is separate from the console workspace on purpose: the
console build, the release binaries and the gate never compile it.

The fixed corpora under `corpora/<target>/` are the CI floor: each owning
crate runs its corpus as ordinary `#[test]` cases from the `corpora`
module at the foot of its `src/fuzz.rs`, under `cfg(test)`, so a crash or
a parse that accepts what the spec refuses fails the gate without a
campaign. The whole-gate test run enables `mask` for `tehas-core` through
the rest of the workspace, so the `page_js` corpus runs there too; on its
own, `cargo test -p tehas-core --features mask` runs all of its corpora.

## Running a campaign

Install the runner once, at the pinned version (the newest at the time of
pinning, and the one the nightly workflow installs):

```
cargo install cargo-fuzz --locked --version 0.13.2
```

Run a target from this directory (x86_64 Linux, as CI is), with the
pinned nightly toolchain and its `rust-src` component (cargo-fuzz needs a
nightly compiler for the sanitizer flags). cargo-fuzz takes the corpus
folder as a plain argument and the libFuzzer flags after `--`, as the
nightly workflow runs it:

```
cargo +nightly-2026-12-11 fuzz run --locked origins corpora/origins -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --locked grant_paths corpora/grant_paths -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --locked gate_answer corpora/gate_answer -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --locked page_js corpora/page_js -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --locked gate_paths corpora/gate_paths -- -max_total_time=1800
```

`-max_total_time=<seconds>` caps one run at that many seconds; the
workflows cap it at 1800 and a dispatch asks for any other number. A
crash lands in `fuzz/artifacts/<target>/`; copy the repro file into
`corpora/<target>/` so CI keeps running it forever.

## The nightly run

Every target the manifest names runs each night on a clean hosted runner
(`.github/workflows/fuzz.yml`): one job reads the `[[bin]]` names of
`Cargo.toml` and hands them to the matrix, so a new target joins the
nightly with no edit to the workflow. Each run seeds itself from
`corpora/<target>/` and fuzzes for 1800 seconds; a person can start the
same run at any other length. A crash is uploaded as an artifact kept for
a week, and it moves into `corpora/<target>/` by a pull request: the job
itself never touches the repository.

## The waiting targets

The parsers of the adapter path (URL and path builder, header filter, the
frame codec, the egress answer readers) have no target yet: two gates
compete for the request path, and the targets wait for that path to have
one owner. When it lands, the targets are built the same way, in the
file that holds each parser, so a target never forks the parser.
