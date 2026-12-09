### Changes

- A plugin run now holds to its part 1.4 budgets: the call past 10,000
  host calls answers `budget` and the run goes on, and the bytes a run
  reads through its file calls are held to one pool of 256 MiB, a read
  past it answering `budget`. A read that would go past the pool spends
  what is left of it, so every later read of a non empty file of that
  run answers `budget` too.
- The plugin world's `budget` error now names the read, token, module and
  host-call budgets a run can spend (#3297).
- A host call the run turns away because its time is up, or because its
  calls past their deadline are still running, still counts toward the
  10,000.
- The fixed fuzz corpora of the plugin path parsers now run as ordinary
  tests of the gate, so a parser that starts accepting what the spec
  refuses fails the gate without a campaign.
- A `/state` the operator cannot count now answers `unavailable`, no
  longer `too-large`. Removing the last file of a `/state` directory
  also removes the directories it left empty, so a later list or stat
  of such a directory answers missing.
- A write or remove of `/state` itself answers `refused`, as a
  directory does.

### Adopter action

A plugin's `/state` now holds at most 256 MiB in all, at most 10,000
files and directories in all, and nothing past 64 levels below
`/state`: a write past any of these answers `too-large` and leaves
nothing behind, so a plugin that keeps more than that between runs
must keep the rest of its files elsewhere. The total and the 10,000
entries are checked per write, not across writes that race: racing
writers can take `/state` past its total by at most the 256 MiB cap of
a write per racing writer, and past 10,000 entries by at most the 64
entries of a write per racing writer. Past a bound every new write
answers `too-large` until the plugin removes files, which its `keep`
grant lets it do.
