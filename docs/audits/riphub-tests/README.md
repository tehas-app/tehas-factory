# RipHub test moves: the ledgers

One ledger per suite, `<package>-<file>.tsv`, for every Rust test file the
test moves touch (RipHub 2.2, unit F-T0). A law is the sentence a test
proves. Laws are kept, not lines: a move is done when each law before has
a law after or a written ruling. The record
`docs/specs/2026-12-riphub-test-moves.md` section 4 owns this folder, and
`scripts/riphub-tests.py` checks it:

```
python3 -I scripts/riphub-tests.py
```

Each ledger names its test file with a `# file` comment and stands in one
of two states, named by a `# state` comment:

- `seeded`: the ledger holds the laws the record's tables name for that
  file. The after columns stay open until the unit that moves the file
  fills them. A completed row in a seeded ledger is a ruling of the
  record itself (`plugin`, `cut` or `ruled`) with its note.
- `landed`: the unit has moved the file. Every row is complete, every
  `#[test]` of the file stands in a row, the laws after reach the laws
  before minus the `plugin`, `cut` and `ruled` ones, and the file holds
  no `gh` word.

A row is six tab-separated fields: `law`, `before_test`, `kinds`,
`after_test`, `how`, `note`. `kinds` is a comma-separated list of the
fourteen kinds of the record's 3.3. `how` is one of `moved`, `stronger`,
`plugin`, `cut`, `ruled`, `FOUND`; `weaker` is not a word of these files.
`after_test` is `same`, `-` (the law lives elsewhere), or the name of a
`#[test]` of the file. `plugin` rows name the plugin's law in `note`, or
say `none` and wait for the plugin's port of that method. `FOUND` rows
name the issue: the script prints them as the red list, and the totals go
to the plan issue with it.

Suites the record leaves blank stand empty: their ledgers hold the header
only and are filled as their units land. The ledger of a moved file may be
deleted at rc.1, after the totals are in the plan issue; history keeps it.
