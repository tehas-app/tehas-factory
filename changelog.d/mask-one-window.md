### Changes

- `factory_log` and `factory_search` mask all the lines of a log as one window before a line is chosen or cut, and `factory_park` does so with the runner's extract and its evidence. A search reads each log whole, whatever it finds, and its cap of 8 MiB counts the masked bytes, so what it reads can be more. A caller who wants it cheaper names the runs in `ids` and the logs in `files`.
- The last line of a log that is still written, that of a running cycle and `dispatch`, is left out of `factory_log`, `factory_search` and `GET /v1/runs/{id}/logs/{file}` while it has no end, and `unfinished` says so. A search that left one out is not `whole`. In the log of a cycle that ended, a last line without an end is given as `***`.
