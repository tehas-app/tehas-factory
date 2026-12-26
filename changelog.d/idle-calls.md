### Changes

- The contract page counts the GitHub calls of an idle poll rightly: 6 by default, 7 with `TEHAS_ISSUE_TYPES` or `TEHAS_BRANCH_CHECK` and 8 with both. Open issues that ask for nothing add no call, but GitHub counts one request more for each further 25 of them past the first 25. The page said 5, 6 and 7, without the search of the tidy that ends each poll. This is a correction: no call was added, and v2.2.3 makes as many.

### Adopter action

- A host that shares its GitHub rate limit with other tools plans for these numbers.
