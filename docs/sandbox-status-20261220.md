# Plugin sandbox status, 2026-12-20

What the plugin sandbox work on 2.3 holds today, and what it still owes.

## What holds

The operator runs plugins on one wasm runtime, wasmtime, under its own
limits (`console/operator/src/run.rs`, `console/operator/src/limits.rs`).
The engine bytes are a release's, pinned by `api/engine/pin`:
v2.1.0-beta.3, sha256 `dd0485b762924d76a0f004005200aa1cdd9d74b8956a115420e8a1c1f77fe4ae`.
The engine's collector paces itself by `wasi:clocks/monotonic-clock`, so
the operator answers that port with a counter that moves 10 ms a read
(`STEP` in `console/operator/src/engine.rs`). The step setter and the
peak reader stand behind the crate's `testing` feature, as the other
lowered limits do, and `console/xtask/tests/operator_testing.rs` keeps
those hooks out of what ships.

## Merged on 2026-12-19 (UTC)

- `9f16c6a87`, tehas-app/tehas-factory#5594: the real-manager laws,
  `console/operator/tests/gate_real_laws.rs`. The laws run against a
  real systemd user manager: the dropped lines (User, Group, SocketUser,
  SocketGroup) stay dropped, the unit files arrive by copy at 0755 and
  not by symlink, and the sandbox-hidden places skip visibly, with the
  reason said. The guard that the dropped lines still name shipped lines
  runs always, even where the sandbox hides the law's place, so no
  setting of TMPDIR can make the laws pass unseen. The whole gate stood
  green on forge-white: 13159 tests passed, rc=0.
- `8dc85607b`, tehas-app/tehas-factory#5601: the memory law of the
  stepped clock, `console/operator/tests/engine_memory_laws.rs`. Five
  sources in the shapes of the five L34 sources of `tools/engine/laws.mjs`,
  at the counts that fill the engine's caps, load through the operator's
  own door, the pinned engine and the run's own memory limiter. Per
  source the law holds: the load ends well; the peaks at the 10 ms step
  and the 100 us step stay under 112 MiB, seven eighths of the 128 MiB
  cap (the run's limiter stops growth at the cap itself, so only room
  under it can fail for a drifting collector); the 100 us peak is not
  above the 10 ms peak; and the 50 us peak stands above the 10 ms peak,
  which gives the law its teeth. The 10 ms peaks, byte-deterministic
  over twenty release runs: 68.184, 52.184, 53.184, 68.184 and 58.184
  MiB. The 1 ms peak is measured and said, not asserted: no law held it
  before. The whole gate stood green on forge-white: 13157 tests passed,
  rc=0.
- tehas-app/tehas-factory#3298 closed completed, with the comment that
  its equal-peak condition became not-above: measured through the door,
  two of the five sources peak 2 MiB lower at the fine step.

## Teeth, proven red as well as green

Each condition of the new law was seen to fail when the code made it
false: with the fine step lowered to 50 us, 94.184 MiB stood against a
68.184 MiB peak; with the teeth step set equal to the production step,
the peaks stood equal at 68.184 MiB and the law said the clock was not
being answered; with the headroom set under a measured peak, the law
failed on the first source. The suite skips itself loudly where
`TEHAS_ENGINE` names no engine, and stops the run where
`TEHAS_ENGINE_REQUIRED` demands one. The traps an earlier round reported
stood at 50 ns, not 50 us: no source traps at 50 us.

## Host notes

Five install and bootstrap shell tests time out at 300 s on forge-black
and pass everywhere else, at heads that touch none of their files. The
full gate of these laws therefore ran on forge-white.

## What remains open

- The rest of the open plugin issues of 2.3, taken in order.
- Three questions held for the owner: the plan ask of
  tehas-app/tehas-factory#4206; the `write_locked` truncation in
  `console/operator/src/files.rs`; whether `scripts/verify.sh` should
  name `TEHAS_ENGINE` so the memory law runs in the local gate, which is
  a gate-file question since `scripts/` is the gate.
- `console/adapter` and `console/adapter-api` stand held until the
  v22_riphub line reaches beta.1: tehas-app/tehas-factory#5608, #5604,
  #5591 and #5609 move those files meanwhile.

## Terms of the work

One builder at a time, at most two build folders, named to the programme
manager when they are made, and a pause under 60G free on /mnt/bulk
(350G free at the last word).
