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
| `adapter_url` | the request gate's URL and path builder: `path_ok`, `segment_of`, the fill of a template and the rebuild of one through the gate, the first byte choosing the mode | `tehas_adapter_api::fuzz::adapter_url` |
| `adapter_headers` | the request and answer header filters: name, value and grant extras through `sent` and `read` | `tehas_adapter_api::fuzz::adapter_headers` |
| `adapter_origin` | the grants' origin reader `Origin::new` and the host name check `dns_name` | `tehas_adapter_api::fuzz::adapter_origin` |
| `graphql_operation` | the persisted operation reader `Operation::new` with a text and a kind bit, and the adapter's own body bytes through `operation_body`, the first byte choosing the reader | `tehas_adapter_api::fuzz::graphql_operation` |
| `adapter_search` | the search rule `one_repository`: a fuzzed search string and a repository's name, split at NUL | `tehas_adapter_api::fuzz::adapter_search` |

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

Install the runner once:

```
cargo install cargo-fuzz
```

Run a target from this directory (x86_64 Linux, as CI is):

```
cargo +stable fuzz run origins --corpus corpora/origins -max_total_time 3600
cargo +stable fuzz run grant_paths --corpus corpora/grant_paths -max_total_time 3600
cargo +stable fuzz run gate_answer --corpus corpora/gate_answer -max_total_time 3600
cargo +stable fuzz run page_js --corpus corpora/page_js -max_total_time 3600
cargo +stable fuzz run gate_paths --corpus corpora/gate_paths -max_total_time 3600
```

`-max_total_time 3600` caps one run at an hour: that is the nightly
shape. A crash lands in `fuzz/artifacts/<target>/`; copy the repro file
into `corpora/<target>/` so CI keeps running it forever.

## The waiting targets

The parsers of the adapter path (URL and path builder, header filter, the
frame codec, the egress answer readers) have no target yet: two gates
compete for the request path, and the targets wait for that path to have
one owner. When it lands, the targets are built the same way, in the
file that holds each parser, so a target never forks the parser.
