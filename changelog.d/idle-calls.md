### Changes

- The contract page counts the GitHub calls of an idle poll rightly: 6 by default, 7 with `TEHAS_ISSUE_TYPES` or `TEHAS_BRANCH_CHECK` and 8 with both, and one more for each 25 open issues past the first 25. It said 5, 6 and 7, without the search of the tidy that ends each poll. This is a correction: no call was added, and v2.2.3 makes as many.

### Adopter action

- A host that shares its GitHub rate limit with other tools plans for these numbers.
