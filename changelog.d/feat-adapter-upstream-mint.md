### Changes

- Where an upstream is named, the adapter host can now answer a cycle's mint through it: a caller on the cycle's or the console's socket asks the host to mint the cycle's code-host token, the host asks the upstream's mint route through the same client the stamped calls use, and hands back the token and its expiry only after checking the answer key by key. The minted token is never in a log line. On the direct path the port answers with the refusal the host's own wire gives with no upstream, and every other frame of those sockets is byte for byte what it was.
