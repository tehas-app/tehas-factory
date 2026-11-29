#!/usr/bin/env python3
"""repo-settings: read the repository's own branch rules back and fail closed.

What the plugin spec 2.0.0 part 9 (the gate files) and tehas-standard v3
§11 (the host protects its own default branch) ask of this repository is
rules, not habit. This check reads them from the code host and fails when
one is off, so protection lost reads as a failed build, not as silence.
It checks:

- the default branch has an active ruleset that blocks deletion and
  force-push, requires a pull request, and requires the checks it must
  wait for;
- with --bypass, and only then, that no ruleset on the default branch
  names a bypass actor. CI's own token cannot read that list, so the
  owner runs this with their own login before a release; the default run
  says it did not check it;
- what review a merge needs is the owner's and the PM's call: this check
  never demands a code-owner or approving-review ruleset, and says nothing
  when one is disabled, so a relaxed rule reads as relaxed, not as broken;
- every gate path has a code owner in .github/CODEOWNERS, and once
  api/plugins-review-account names the reviewing account, that account is
  among them;
- api/plugins-review-account, when it exists, holds a login and an
  immutable account id.

Usage: check-repo-settings.py [--repo owner/name] [--base-url URL]
                              [--fixtures DIR] [--bypass]
  --repo      default: the GITHUB_REPOSITORY environment.
  --base-url  the code host's API, default https://api.github.com.
  --fixtures  read each answer from DIR/<path with / as _>.json instead of
              the network; for the tests, never on a host.
  --bypass    check only the bypass actor lists, failing closed when one
              is missing. The owner runs it before a release, with
              GITHUB_TOKEN from their own gh login (README).

A token from GITHUB_TOKEN is sent when set. Exit 0 when every check holds,
1 when one fails or an answer cannot be read: a rule nobody can read has
not been shown to hold.
"""

import argparse
import json
import os
import sys
import urllib.error
import urllib.request

GATE_PATHS = [
    "api/plugins-blessed*",
    "api/plugins-signers*",
    "api/plugins-default*",
    "api/plugins-review-account*",
    ".github/CODEOWNERS",
    ".github/workflows/release.yml",
    ".github/workflows/repo-settings.yml",
    ".github/workflows/verify.yml",
    "scripts/check-repo-settings.py",
]

# The checks a pull request into the default branch must wait for.
# repo-settings itself joins this list only once its workflow is on the
# default branch: requiring a check no branch can run would fail the gate
# it guards, so the entry is a later, visible step, not a bootstrap trap.
REQUIRED_CHECKS = ["verify"]

PAGE_SIZE = 100


class Unreadable(Exception):
    """An answer the code host could not give, so a rule is not shown to hold."""


class Source:
    """Reads the code host, or the fixtures of a test run."""

    def __init__(self, base_url, fixtures, token):
        self.base_url = base_url.rstrip("/")
        self.fixtures = fixtures
        self.token = token

    def get(self, path, params=None):
        if self.fixtures:
            name = path.strip("/").replace("/", "_") + ".json"
            try:
                with open(os.path.join(self.fixtures, name), encoding="utf-8") as f:
                    return json.load(f)
            except (OSError, ValueError) as e:
                raise Unreadable(f"{name}: {e}") from e
        url = self.base_url + path
        if params:
            url += "?" + "&".join(f"{k}={v}" for k, v in sorted(params.items()))
        req = urllib.request.Request(url)
        req.add_header("Accept", "application/vnd.github+json")
        if self.token:
            req.add_header("Authorization", f"Bearer {self.token}")
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                return json.load(r)
        except (urllib.error.URLError, urllib.error.HTTPError, ValueError, TimeoutError) as e:
            raise Unreadable(f"{url}: {e}") from e


def paths_include(ruleset):
    """The path patterns a ruleset limits itself to, as a list or None.

    None means the ruleset is whole-branch: it says nothing about paths.
    Anything else — a non-empty include with no exclude, or a condition
    that cannot be read as plainly whole-branch — is a list, so the
    ruleset never counts as whole-branch protection. A vacuous condition
    (an exclude that matches everything, or empty lists where an include
    should be) would make the ruleset apply to nothing while reading as
    everything, so it is treated as limited, and the whole-branch checks
    then fail. That is the fail-closed side: a condition nobody can read
    is not shown to hold.
    """
    paths = (ruleset.get("conditions") or {}).get("paths")
    if paths is None:
        return None
    if isinstance(paths, dict):
        include = paths.get("include") or []
        if paths.get("exclude"):
            return ["<untrusted path condition>"]
        if not include:
            return ["<untrusted path condition>"]
        return include
    return paths or ["<untrusted path condition>"]


def refs_include(ruleset):
    """The refs a ruleset names, or nothing when an exclude may take the
    default branch back out: a ruleset that excludes what it includes
    protects nothing, and must not count as the protection of main."""
    cond = (ruleset.get("conditions") or {}).get("ref_name") or {}
    if cond.get("exclude"):
        return []
    return cond.get("include") or []


def rule_of(ruleset, kind):
    for r in ruleset.get("rules") or []:
        if r.get("type") == kind:
            return r
    return None


def codeowners_entries(path):
    """The CODEOWNERS lines as (pattern, owners) pairs, in file order."""
    entries = []
    try:
        with open(path, encoding="utf-8") as f:
            for line in f:
                line = line.split("#", 1)[0].strip()
                if not line:
                    continue
                parts = line.split()
                if len(parts) >= 2:
                    entries.append((parts[0], parts[1:]))
    except OSError as e:
        raise Unreadable(f"{path}: {e}") from e
    return entries


def check(settings, source, root):
    """Return every failed check as one line of text."""
    fails = []
    repo = settings.repo
    try:
        info = source.get(f"/repos/{repo}")
        branch = info["default_branch"]
        branch_refs = [f"refs/heads/{branch}", "~DEFAULT_BRANCH"]

        listed = source.get(f"/repos/{repo}/rulesets", {"per_page": PAGE_SIZE})
        if not isinstance(listed, list):
            raise Unreadable("the ruleset list is not a list")
        if len(listed) == PAGE_SIZE:
            raise Unreadable("a full page of rulesets: the page beyond is unread, so the rules are not shown to hold")
        rulesets = []
        for item in listed:
            if item.get("target") != "branch":
                continue
            full = source.get(f"/repos/{repo}/rulesets/{item['id']}")
            full.setdefault("name", item.get("name"))
            rulesets.append(full)
    except (Unreadable, KeyError, TypeError) as e:
        return [f"the rules cannot be read: {e}"]

    mine = [r for r in rulesets if any(ref in branch_refs for ref in refs_include(r))]
    if not mine:
        fails.append(f"no branch ruleset covers the default branch {branch!r}")

    def bypass_free(r, who):
        actors = r.get("bypass_actors")
        if "bypass_actors" not in r or not isinstance(actors, list):
            # The answer did not name the list at all: a check that
            # treated that as empty would report no bypass actors it has
            # never seen. Settings nobody can read are not shown to hold.
            fails.append(f"{who}: the bypass actor list is not readable")
        elif actors:
            fails.append(f"{who}: bypass actors: {actors}")

    if settings.bypass:
        for r in mine:
            bypass_free(r, f"ruleset {r.get('name')!r}")
        return fails

    active = [r for r in mine if r.get("enforcement") == "active"]
    # The whole-branch rules must sit in a ruleset without a path condition:
    # a ruleset over the gate paths alone says nothing about a pull request
    # that touches anything else.
    wide = [r for r in active if paths_include(r) is None]
    if mine and not wide:
        fails.append(f"no active whole-branch ruleset on the default branch (found: {[r.get('name') for r in mine]})")

    if wide:
        union = set()
        checks_seen = set()
        for r in wide:
            union.update(x.get("type") for x in r.get("rules") or [])
            for c in (rule_of(r, "required_status_checks") or {}).get("parameters", {}).get("required_status_checks", []) or []:
                checks_seen.add(c.get("context"))
        for kind, why in [("deletion", "branch deletion is not blocked"),
                          ("non_fast_forward", "force-push is not blocked"),
                          ("pull_request", "a pull request is not required before a merge")]:
            if kind not in union:
                fails.append(f"the default branch: {why}")
        for name in REQUIRED_CHECKS:
            if name not in checks_seen:
                fails.append(f"the default branch: the check {name!r} is not required")

    try:
        entries = codeowners_entries(os.path.join(root, ".github", "CODEOWNERS"))
    except Unreadable as e:
        return fails + [str(e)]

    for pattern in GATE_PATHS:
        owners = None
        for pat, own in entries:
            if pat == pattern:
                owners = own
        if not owners:
            fails.append(f"the gate path {pattern!r} has no code owner in CODEOWNERS")

    account_file = os.path.join(root, "api", "plugins-review-account")
    if os.path.exists(account_file):
        try:
            with open(account_file, encoding="utf-8") as f:
                account = json.load(f)
            login, acc_id = account["login"], account["id"]
        except (OSError, ValueError, KeyError) as e:
            fails.append(f"api/plugins-review-account is unread or malformed: {e}")
        else:
            if not isinstance(acc_id, int):
                fails.append("api/plugins-review-account: the id is not a number")
            for pattern in GATE_PATHS:
                owners = None
                for pat, own in entries:
                    if pat == pattern:
                        owners = own
                if owners and f"@{login}" not in owners:
                    fails.append(f"the gate path {pattern!r} lacks the reviewing account @{login}")
    return fails


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", ""))
    ap.add_argument("--base-url", default="https://api.github.com")
    ap.add_argument("--fixtures")
    ap.add_argument("--bypass", action="store_true")
    args = ap.parse_args(argv)
    if not args.repo or "/" not in args.repo:
        print("fail  no repository named: pass --repo owner/name or set GITHUB_REPOSITORY")
        return 1
    source = Source(args.base_url, args.fixtures, os.environ.get("GITHUB_TOKEN"))
    fails = check(args, source, ".")
    for line in fails:
        print(f"fail  {line}")
    if fails:
        return 1
    if args.bypass:
        print("ok    repo-settings --bypass: no ruleset on the default branch names a bypass actor")
        return 0
    print("note  bypass actors: not checked here; the owner checks them before a release (--bypass)")
    print(f"ok    repo-settings: the default branch and {len(GATE_PATHS)} gate paths hold their rules")
    return 0


if __name__ == "__main__":
    sys.exit(main())
