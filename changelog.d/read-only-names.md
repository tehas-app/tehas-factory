### Changes

- On a read-only instance (`TEHAS_READ_ONLY=on`) a `gh api` call that reads a project, a branch, a check or a search is run whatever the name is. A read with the letters `mutation` in such a name, as in a project called `mutation-lab`, was taken for a write: it was not run, and its answer was lost. This holds on the host and in a cycle's container. Build the sandbox image again with `install.sh` for the container's part.
- A `gh api` call that is held back for that word in the name of a file, or in a field the guard cannot read, now ends with exit 64 and a line that says why. It ended with exit 0 and no answer.
