### Changes

- `scripts/verify.sh --changed` no longer leaves a process of a failed step
  running after the gate. When the workspace's tests passed first and the
  shell tests failed after them, a child of the shell tests that had lost
  its parent kept running, and the gate's own tests then failed on it. Once
  both long steps are done, the gate now ends every process group of theirs
  that still holds a process, whichever step finished first.
