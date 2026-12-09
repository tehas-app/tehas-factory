### Changes

- A plugin run now holds to its part 1.4 budgets: the call past 10,000
  host calls answers `budget` and the run goes on, and the bytes a run
  reads through its file calls are held to one pool of 256 MiB, a read
  past it answering `budget`.
- The fixed fuzz corpora of the plugin path parsers now run as ordinary
  tests of the gate, so a parser that starts accepting what the spec
  refuses fails the gate without a campaign.

### Adopter action

A plugin's `/state` now holds at most 256 MiB in all: the write that
would take it past that total answers `too-large` and writes nothing,
so a plugin that keeps more than that between runs must keep the rest
of its files elsewhere.
