### Changes

- The pinned Node moves from 26.13.1 to 26.15.0.
- The pinned gh moves from 2.105.0 to 2.106.1.
- The pinned shellcheck moves from 0.11.0 to 0.12.0.
- The pinned Pi moves from 1.5.2 to 1.9.0.
- The pinned ctx7 moves from 0.12.2 to 0.13.3.
- The pinned parallel-cli moves from 0.9.4 to 0.11.4.
- The pinned Playwright moves from 1.65.1 to 1.66.0.
- The pinned Rust moves from 1.100.0 to 1.100.1.
- The pinned codebase-memory-mcp moves from 0.12.1 to 0.13.0.
- The pinned solid-js moves from 2.0.3 to 2.0.5.
- The pinned @solidjs/signals moves from 2.0.3 to 2.0.5.
- The pinned @solidjs/web moves from 2.0.3 to 2.0.5.
- The pinned @solidjs/html moves from 2.0.1 to 2.0.3.
- The pinned parallel-cli stays on 0.11.x: 1.1.0 is a new major
  version, and that move is a person's call.

### Adopter action

- After updating, run `bootstrap.sh user` as the tehas user: the pinned
  Node, gh, Rust and codebase-memory-mcp moved, and so did the pi, ctx7
  and parallel-cli trees. Until it runs, `tehas update --check` says
  Dependencies: NOT OK. The update rebuilds the sandbox image, since its
  shellcheck and Playwright pins moved too.
