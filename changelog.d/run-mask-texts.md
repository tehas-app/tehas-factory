### Changes

- The handoff that a cycle's comment quotes, the paths that the note on a timed-out attempt lists, and the diagnostics in a run's `.jsonl.err` are masked whole before they are cut. A secret of several lines is found there with other line ends too, and a path that holds one reads `withheld`.
- An agent's words in an issue, a comment or a pull request that a cycle writes, and in a comment of the factory, such as a parked cycle's, a planning turn's plan, its question and each option, are masked whole before their lines are joined or cut. So are the title and text of a plan that an issue takes, and the reason of a planning turn that failed, in its log too. A secret of several lines is found there with other line ends too.
