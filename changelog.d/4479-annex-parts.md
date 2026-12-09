### Changes

- A plugin's `requires` no longer names one annex: the parts are `tehas`,
  `industry` and any annex by its name, held to the plugin standard's
  annex name grammar. The word `annex` is reserved and names no part
  (#4479).
- A skill's `chats` may name an annex's chat by the annex's name, and
  `tehas plugin skills --chat` takes an annex name the same way (#4479).
