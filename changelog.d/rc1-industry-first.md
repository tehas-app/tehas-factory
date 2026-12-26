### Changes

- Behind an industry, `tehas update` asks before it switches whether that industry can serve the new version. If it cannot, the update names both releases, says to update the industry first and stops with 78, with nothing switched. `tehas update --check` says the same. Going back to an older version is not asked about, and an industry that does not say what it knows stops nothing.
- Behind an industry that does not know a question of the factory's version, the comment on the issue, the poll's log, `tehas status` and the health file say so, and that the industry is updated first. They said that the read was refused or that the adapter could not be reached.

### Adopter action

- Behind an industry: update the industry first, then the factories behind it. To go back, take the factories back first, then the industry. The update to this version does not ask yet: the version that a host runs is the one that asks, so the first update that does is the one after this.
