### Changes

- `bytes` of a log in `factory_session` and `GET /v1/runs/{id}` is the size of the masked log, the same number as `size` of the log. It can differ from the size of the file on the host. A log that is not served, such as one over 16 MiB, is not in the list, and the new `logsLeftOut` counts those. It is absent when there is none.
- `factory_search` reads at most 32 logs in a call. When there are more, `next` names the first it did not read, and `whole` is false. Search on with `ids`, from that run on; matches of that run that you have can come again.
- `factory_session` and `GET /v1/runs/{id}` refuse a run whose record names a log by a word that tehas does not know. tehas itself writes none.
