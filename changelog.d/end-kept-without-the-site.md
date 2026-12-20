### Changes

- A cycle that ends while the adapter host is down, for example at a shutdown of the computer, or whose calls to GitHub cannot be prepared in time, keeps its true end: status, step, exit and park go on record instead of `lost`. The next poll tells the issue that end and asks the question of the park. Before, the issue got a general comment and no question.
