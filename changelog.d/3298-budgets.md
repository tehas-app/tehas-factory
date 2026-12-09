### Changes

- A plugin run now holds to its part 1.4 budgets: the call past 10,000
  host calls answers `budget` and the run goes on, and the bytes a run
  reads through its file calls are held to one pool of 256 MiB, a read
  past it answering `budget`. A read that would go past the pool spends
  what is left of it, so every later read of a non empty file of that
  run answers `budget` too.
- A host call the run turns away because its time is up, or because its
  calls past their deadline are still running, still counts toward the
  10,000.
- The fixed fuzz corpora of the plugin path parsers now run as ordinary
  tests of the gate, so a parser that starts accepting what the spec
  refuses fails the gate without a campaign.

### Adopter action

A plugin's `/state` now holds at most 256 MiB in all, at most 10,000
files and directories in all, and nothing past 64 levels below
`/state`: a write past any of these answers `too-large` and leaves
nothing behind, so a plugin that keeps more than that between runs
must keep the rest of its files elsewhere. The total is checked per
write, not across writes that race: racing writers can take `/state`
past its total by at most the 256 MiB cap of a write per racing
writer.
