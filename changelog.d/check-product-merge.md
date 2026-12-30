### Changes

- `tehas check-product` says where a cycle may merge its own pull request: with `TEHAS_CYCLE_MERGE` on and `"autoMerge": true` in the product's `.pi/work.json`, a line `note  merge` names the branch, says that it has not looked whether the branch requires status checks, and where the manual has the commands that show them. No check is added and no exit status changes.
