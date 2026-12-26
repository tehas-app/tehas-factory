### Changes

- `tehas update` reads a long list of releases too, also with `--check` and `--to`, and so does the look for a newer release that the status takes. Both ask for the releases of tehas with their texts in one answer. The versions v2.2.0 to v2.3.0-beta.2 take an answer of at most 1 MiB, and past it their update ends with `could not list the releases of ...: the answer is longer than its bound`; this one takes several times that. Where the texts are too long all the same, or there are more than 1000 releases, the update says which of the two it is, that nothing was changed, and what to do next.
- A factory of v2.2.0 to v2.3.0-beta.2 cannot fetch a version by `tehas update` while the list is longer than 1 MiB. tehas keeps its public list below that.
