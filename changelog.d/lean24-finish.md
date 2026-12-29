### Changes

- A finish, and the check of a refresh, merge with git's own merge by lines. Line
  ends, `merge=union` and git-lfs work as before.
- A finish counts what the branch holds, and stops with the number and the
  bound when that is over it. The bound holds for the whole run. The check of a
  refresh that conflicts counts both sides too, and leaves nothing it wrote in
  the workspace.
- A finish whose branch needs more memory than one call of git may hold, 2048 MiB
  or a twelfth of a host with less than 24 GiB, says so with the bound and what to
  do, and the workspace stays. The check of a refresh that conflicts says that it
  has no answer then.
- A finish makes each merge on the branch again and refuses, with the merge's commit,
  one that holds more than git's own merge of its parents: the rebase leaves merges
  out. The workspace stays. A plain merge of the default branch goes through, and the
  draft says that the rebase left commits out where it did.
- A finish names a conflict only where files have two sides. A rebase that failed
  in another way is said to have failed, and a call that ran out of its time is
  named with that time.
- The commits of a finish carry the name and address of the account's git
  settings, or those of the factory's bot where git has none. Their author stays.
- A finish refuses a branch that brings a new file kept with git-lfs and names
  the files. It sends none, and the workspace stays. A version that the default
  branch held before at the same path may come back.
- A finish that is stopped ends the git under way and removes its folder. What a
  killed one left is removed by `tehasbot clean`, by the poll's sweep of the
  issue and by `tehas stop`.
- A finish that ends after its push was taken says that the branch stands on the
  remote and what to do about it.
- A finish reads the kept workspace in a container of the sandbox image that has
  that folder alone, read-only and with no network. It needs the image that
  `PI_ENSEMBLE_IMAGE` names on the host: without it the finish refuses before it
  reads the workspace or asks the code host about the issue, and names the command
  that builds it. It also refuses while a cycle of the issue runs.
- `tehas stop` names a finish of the issue that is at work, and what ends it.

### Adopter action

- Keep the sandbox image on the host if you use `tehas:finish` or let the poll
  finish cycles: `docker image inspect` with the name in `PI_ENSEMBLE_IMAGE` says
  whether it is there, and `~/tehas/sandbox/build.sh` builds it.
- If your project uses a filter or a merge driver from the host's git config, a
  finish does not run it. Files go into the draft as they were committed: look
  them over before you merge it. If the finish stops and says that the working tree
  holds work that was never committed, although all of it was, the filter had
  rewritten files there: take the branch out by hand, as "Taking work out of a kept
  workspace" of the troubleshooting page says, and open the pull request yourself.
  Resolve by hand what conflicts without your merge driver, in a finish and in the
  check of a refresh.
- If a stopped cycle's branch brings a new file kept with git-lfs, tehas 2.4 does
  not finish it: send the files and open the pull request by hand.
