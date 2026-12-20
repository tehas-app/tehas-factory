### Changes

- A program that asks for pull requests by several labels, by a label beside an author, a closed issue or a time, or by a label among given numbers gets its answer. So does one that asks the board for pull requests by number. Until now the adapter host refused these questions. A question by one label alone is still refused, for the GitHub plugin does not narrow by it.
- The small helper that a command starts to ask GitHub says so, in one line, when it cannot remove its own folder at its end. The command then tries to remove it once more.
