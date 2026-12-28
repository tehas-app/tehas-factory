# The fuzz workspace (#3352)

One cargo-fuzz target per parser on the plugin path this build reaches,
each a thin binary over the fuzz body owned by the crate that holds the
parser (behind its default-off `fuzzing` feature):

| Target | What it feeds | Body |
| --- | --- | --- |
| `origins` | `origin_fault` of 10.1's vetting, and the admin `frame:` words of the grants | `tehas_core::fuzz::origins` |
| `grant_paths` | the world's call arguments: `RunPath`, `RepoPath`, `Rev`, `Sha`, `EntryPath` and `Name` parse, the first byte choosing the parser | `tehas_plugin_api::fuzz::grant_paths` |
| `manifest_read` | the reader of a plugin's manifest, as a repository's own file and as a file in an annex package: what reads is whole and reads the same written again, and each reason of a refusal prints as one line | `tehas_plugin_manifest::fuzz::manifest_read` |
| `gate_answer` | the reader of a gate answer: never an allow but an allow | `tehas_core::fuzz::gate_answer` |
| `page_js` | the page reader of vetting and the JavaScript reader of `dist/` | `tehas_core::fuzz::page_js` |
| `gate_paths` | the request path of the plugins' gate: `normalise`, `route`, `back` and `query` | `tehas_plugin::fuzz::gate_paths` |
| `door_ask` | the service door's ask reader: the keyed ask frame, its caps, and the write-back of every ask it accepts | `tehas_operator::fuzz::door_ask` |
| `fs_open` | the run's no-follow opens: a decoded tree of files, links, a fifo, a socket and a hardlink, and one `fs` op at a decoded path | `tehas_operator::fuzz::fs_open` |
| `run_clean` | the cleaning of a run's directories: a decoded tree, links out, shut and closed directories, and the walk's bounds | `tehas_operator::fuzz::run_clean` |
| `door_serve` | the core's served end of a run's socket: the first byte choosing the run's grants, the rest the frame stream | `tehas_core::fuzz::door_serve` |
| `day_book` | the core's day of model tokens: reserve, settle, clock step and reopen, two bytes per operation | `tehas_core::fuzz::day_book` |
| `adapter_url` | the request gate's URL and path builder: `path_ok`, `segment_of`, the fill of a template and the rebuild of one through the gate, the first byte choosing the mode | `tehas_adapter_api::fuzz::adapter_url` |
| `adapter_headers` | the request and answer header filters: name, value and grant extras through `sent` and `read` | `tehas_adapter_api::fuzz::adapter_headers` |
| `adapter_origin` | the grants' origin reader `Origin::new` and the host name check `dns_name` | `tehas_adapter_api::fuzz::adapter_origin` |
| `graphql_operation` | the persisted operation reader `Operation::new` with a text and a kind bit, and the adapter's own body bytes through `operation_body`, the first byte choosing the reader | `tehas_adapter_api::fuzz::graphql_operation` |
| `adapter_search` | the search rule `one_repository`: a fuzzed search string and a repository's name, split at NUL | `tehas_adapter_api::fuzz::adapter_search` |
| `adapter_frame` | the wire profile: `frame::decode`, a stream of frames through `Connection::take` and `Calls`, and a frame's body through `typed::decode`, the first byte choosing the mode | `tehas_adapter_api::fuzz::adapter_frame` |
| `forge_frame` | the frame a container writes on forge.sock: `wire::decode`, the length judged before the body, exactly `port`, `method` and `args`, and an admitted ask on a row of the supervisor's list alone | `tehas_forge_supervise::fuzz::forge_frame` |

This workspace is separate from the console workspace on purpose: the
console build, the release binaries and the gate never compile it.

The fixed corpora under `corpora/<target>/` are the CI floor: each owning
crate runs its corpus as ordinary `#[test]` cases from the `corpora`
module at the foot of its `src/fuzz.rs` (`core`, `plugin-api`, `plugin`
and `operator`), under `cfg(test)`, so a crash or
a parse that accepts what the spec refuses fails the gate without a
campaign. The whole-gate test run enables `parsers` for `tehas-core` through
the rest of the workspace, so the `page_js` corpus runs there too; on its
own, `cargo test -p tehas-core --features parsers` runs all of its corpora.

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
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . origins corpora/origins -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . grant_paths corpora/grant_paths -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . gate_answer corpora/gate_answer -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . page_js corpora/page_js -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . gate_paths corpora/gate_paths -- -max_total_time=1800
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . door_ask corpora/door_ask -- -max_total_time=3600
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . fs_open corpora/fs_open -- -max_total_time=3600
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . run_clean corpora/run_clean -- -max_total_time=3600
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . door_serve corpora/door_serve -- -max_total_time=3600
cargo +nightly-2026-12-11 fuzz run --fuzz-dir . day_book corpora/day_book -- -max_total_time=3600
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

The egress answer readers of the adapter path have no target yet.
When it lands, the targets are built the same way, in the file that
holds each parser, so a target never forks the parser.
