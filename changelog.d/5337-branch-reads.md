### Changes

- A cycle whose target branch is protected learns which checks that branch requires. Where the code host blocks a pull request though every check passed, lean asks two things of the target branch, and `gh` in the container refused both, so the cycle ended with the words that the required checks could not be read. The two reads are now answered in a cycle, by the way `gh pr ready` has, in exactly the form lean gives them. A planning turn is not given them (tehas-app/tehas-factory#5337).
