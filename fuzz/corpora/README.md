# Fixed fuzz corpora

One directory per fuzz target; every file of a directory is a seed that
the owning crate runs through its fuzz body as an ordinary `#[test]`
(see the `corpora` module at the foot of that crate's `src/fuzz.rs`). A
seed is raw bytes only: the target decides what they mean, so nothing
here may carry a stray file, and a file with a name outside a seed list
below is a handcrafted or campaign-minimised seed.

Four corpora are written by a generator, so a person can regenerate or
extend them and see where each seed comes from:

```
python3 -I fuzz/make_corpora.py   # from the repository root
```

- `door_ask/`: whole door frames for the ask reader. The codec is
  `console/core/src/plugin/door.rs`: an 18-byte head (version 2, kind,
  key, call id, body length, little endian) and the body grammar of
  `Ask::decode`. The generator builds frames as `Ask::encode` does, so
  every accepted seed re-encodes byte for byte; the law in
  `console/operator/src/fuzz.rs` keeps a majority of the seeds accepted
  and requires a two-file script, a non-empty module list and the
  over-cap module refusal. Refusing seeds (bad version, bad tag,
  oversize length, over-cap module count, cut stream) stay refusing by
  design.
- `link_join/`: file sets for the joiner of part 1
  (`console/core/src/plugin/dist/link.rs`). The bytes split on `0xFF`:
  the first part is the entry `dist/driver/main.js`, each later part one
  further file `dist/driver/a<i>.js`; the target appends an import line
  to every part, so the last line of a seed's text ends in `//` to keep
  that appended import from changing the shape the seed speaks of. The
  generator's seeds reach every refusal shape (the `tehas$` prefix, a
  `tehas:`-prefixed import, `import()`, `import.meta`, a top-level
  await, a parse failure, a missing import, an export assigned again,
  no run export, a run-time absent interface) and the file-count rule
  at its boundary both ways. The older handcrafted seeds
  (`chain.bin`, `empty.bin`, `missing.bin`, `ring.bin`,
  `run-in-later.bin`, `run.bin`, `world.bin`) stay as they are; the
  generator does not touch them.
- `forge_frame/`: whole frames a container writes on forge.sock, for
  the supervisor's reader (`console/forge-supervise/src/wire.rs`): a
  4-byte big-endian length and one map of exactly `port`, `method` and
  `args`. The seeds that read are calls on the supervisor's list and off
  it; the rest are refused: a member past the three or one missing, a
  key twice at the top and inside the arguments, a length of 0 or past
  the bound, a byte past the map, a cut body, a non-minimal head, a port
  no port is, and a list for a map.
- `manifest_read/`: plugins' manifests, for
  `console/plugin-manifest/src/manifest.rs`. The front of a name is the
  verdict, which the corpus test holds: `ok-` reads as a repository's own
  file, `annex-` as a file in the package of the annex `sample` at 1.2,
  and `bad-` as neither.

After any change here, the floor runs with:

```
cd console && cargo test --locked -p tehas-operator corpora
cd console && cargo test --locked -p tehas-forge-supervise corpora
cd console && cargo test --locked -p tehas-plugin-manifest corpora
```
