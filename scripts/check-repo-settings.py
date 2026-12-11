#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""repo-settings: read the repository's own branch rules back and fail closed.

What the plugin spec 2.0.0 part 9 (the gate files) and tehas-standard std4
§11 (the host protects its own default branch) ask of this repository is
rules, not habit. This check reads them from the code host and fails when
one is off, so protection lost reads as a failed build, not as silence.
It checks:

- the active whole-branch rulesets of the default branch, together, block
  deletion and force-push, require a pull request, and require the checks
  it must wait for;
- every gate path has a code owner in .github/CODEOWNERS: its own line,
  with an owner, is the last line that matches it and every file of the
  checkout it covers, as GitHub reads the file. Once
  api/plugins-review-account names the reviewing account, that account is
  among the owners;
- api/plugins-review-account, when it exists, holds a login and an
  immutable account id;
- an active tag ruleset covers the plugin engine's tags,
  refs/tags/engine-componentize-js-*, and restricts their creation,
  update and deletion: the engine workflow runs as the tagged commit has
  it, so its own checks of who tagged hold only when the tag itself is
  restricted;
- the environment `engine`, which the engine workflow publishes in,
  exists, waits for a reviewer and admits the engine tags by a tag policy
  of its own;
- no branch ruleset, whatever its enforcement, reaches vX.Y branches by a
  pattern rather than by their names: the engine workflow counts a vX.Y
  branch whose rules protect it, and a pattern would protect a branch any
  account that can push creates, at any commit;
- with --bypass, and only then, what CI's own token cannot read: that no
  branch ruleset names a bypass actor, that the tag rulesets which cover
  the engine tags let only the admin role bypass them, and that the
  environment `engine` holds no secret. The owner runs this with their
  own login before a release. The default run says it did not check them.

What review a merge needs is the owner's and the PM's call. This check
never demands a code-owner or approving-review ruleset, and says nothing
when one is disabled, so a relaxed rule reads as relaxed, not as broken.

Usage: check-repo-settings.py [--repo owner/name] [--base-url URL]
                              [--fixtures DIR] [--bypass]
  --repo      default: the GITHUB_REPOSITORY environment.
  --base-url  the code host's API, default https://api.github.com.
  --fixtures  read each answer from DIR/<path with / as _>.json instead of
              the network; for the tests, never on a host.
  --bypass    check only the bypass actor lists and the secrets of the
              environment `engine`, failing closed when one cannot be
              read. The owner runs it before a release, with
              GITHUB_TOKEN from their own gh login (README).

A token from GITHUB_TOKEN is sent when set. Exit 0 when every check holds,
1 when one fails or an answer cannot be read: a rule nobody can read has
not been shown to hold.
"""

import argparse
import fnmatch
import http.client
import json
import os
import re
import sys
import urllib.error
import urllib.request

GATE_PATHS = [
    "api/plugins-blessed*",
    "api/plugins-signers*",
    "api/plugins-default*",
    "api/plugins-review-account*",
    "api/vetted-list*",
    ".github/CODEOWNERS",
    ".github/merge-train.json",
    ".github/workflows/engine.yml",
    ".github/workflows/merge-train.yml",
    ".github/workflows/release.yml",
    ".github/workflows/repo-settings.yml",
    ".github/workflows/verify.yml",
    "scripts/check-repo-settings.py",
    "scripts/check_repo_settings_test.py",
    "scripts/merge-train.py",
    "scripts/merge_train_test.py",
    # The engine every factory runs plugins in: what builds and checks it.
    "console/xtask/src/engine.rs",
    "tools/engine/build.mjs",
    "tools/engine/laws.mjs",
    "tools/engine/package-lock.json",
    "tools/engine/package.json",
    # The contract the engine is built for, and the one a plugin calls.
    "api/engine/",
    "api/wit/",
]

# The plugin engine's tags (.github/workflows/engine.yml), and two tags of
# that shape a tag policy must admit.
ENGINE_TAGS = "refs/tags/engine-componentize-js-*"
ENGINE_TAG_SAMPLES = ["engine-componentize-js-0.23.0", "engine-componentize-js-0.23.0-1"]

# The environment the engine publishes in: a person approves the run, and
# it holds no secret. The release of tehas has an environment of its own,
# which holds the signing key.
ENGINE_ENVIRONMENT = "engine"

# The only actor that may bypass a tag ruleset of the engine tags: the
# repository's admin role.
ADMIN_ROLE = ("RepositoryRole", 5)

# A ref pattern of some prefix and then `*` or `**`. The prefix must be a
# prefix of the engine tags' own, which hold no `?`, `[` or `{`, so a
# prefix GitHub would read as a pattern never counts.
PREFIX_GLOB = re.compile(r"([^*]*)(\*\*?)")

# A ref pattern's glob characters, as GitHub reads them, and the fixed
# part a pattern must leave out for it to take in no vX.Y branch: the
# start of refs/heads/vX.Y, or a whole one.
GLOB = re.compile(r"[*?\[{\\]")
VXY_START = re.compile(r"refs/heads/v[0-9]*(\.[0-9]*)?")

# The checks a pull request into the default branch must wait for.
# repo-settings itself joins this list only once its workflow is on the
# default branch: requiring a check no branch can run would fail the gate
# it guards, so the entry is a later, visible step, not a bootstrap trap.
REQUIRED_CHECKS = ["verify"]

PAGE_SIZE = 100

# GitHub does not load a CODEOWNERS file this big or bigger.
CODEOWNERS_MAX = 3 * 1024 * 1024


class Unreadable(Exception):
    """An answer the code host could not give, so a rule is not shown to hold."""


class Source:
    """Reads the code host, or the fixtures of a test run."""

    def __init__(self, base_url, fixtures, token):
        self.base_url = base_url.rstrip("/")
        self.fixtures = fixtures
        self.token = token

    def request(self, path, params):
        url = self.base_url + path
        if params:
            url += "?" + "&".join(f"{k}={v}" for k, v in sorted(params.items()))
        req = urllib.request.Request(url)
        req.add_header("Accept", "application/vnd.github+json")
        if self.token:
            # Not copied onto a redirect: with --bypass this is the owner's token.
            req.add_unredirected_header("Authorization", f"Bearer {self.token}")
        return req

    def get(self, path, params=None):
        if self.fixtures:
            name = path.strip("/").replace("/", "_") + ".json"
            try:
                with open(os.path.join(self.fixtures, name), encoding="utf-8") as f:
                    return json.load(f)
            except (OSError, ValueError) as e:
                raise Unreadable(f"{name}: {e}") from e
        req = self.request(path, params)
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                if 'rel="next"' in (r.headers.get("Link") or ""):
                    raise Unreadable(f"{req.full_url}: the answer has a next page, which is unread")
                return json.load(r)
        except (urllib.error.URLError, http.client.HTTPException, OSError, ValueError) as e:
            raise Unreadable(f"{req.full_url}: {e}") from e


def paths_include(ruleset):
    """The path patterns a ruleset limits itself to, as a list or None.

    None means the ruleset is whole-branch: it says nothing about paths.
    Anything else (a non-empty include with no exclude, or a condition
    that cannot be read as plainly whole-branch) is a list, so the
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


def ref_name(ruleset):
    """A ruleset's ref condition, include and exclude."""
    return (ruleset.get("conditions") or {}).get("ref_name") or {}


def refs_include(ruleset):
    """The refs a ruleset names, or nothing when an exclude may take the
    default branch back out: a ruleset that excludes what it includes
    protects nothing, and must not count as the protection of main."""
    cond = ref_name(ruleset)
    if cond.get("exclude"):
        return []
    return cond.get("include") or []


def rule_of(ruleset, kind):
    for r in ruleset.get("rules") or []:
        if r.get("type") == kind:
            return r
    return None


# A login (letters, digits, inner single hyphens), a login/team, or an email.
OWNER = re.compile(
    r"@[A-Za-z0-9](?:-?[A-Za-z0-9])*(?:/[A-Za-z0-9][A-Za-z0-9._-]*)?"
    r"|[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}"
)


def codeowners_entries(path):
    """The CODEOWNERS lines as (pattern, owners) pairs, in file order.

    A pattern with no owner is kept: GitHub reads it as "no owner". An
    owner is an @name, an @org/team or an email. A line with any other
    token gives no owner: GitHub skips a line it cannot parse, or keeps it
    with an owner it cannot use, and this check reads both as no owner."""
    entries = []
    try:
        if os.path.getsize(path) >= CODEOWNERS_MAX:
            raise Unreadable(f"{path} is 3 MB or more, and GitHub does not load it")
        with open(path, encoding="utf-8") as f:
            for line in f:
                line = line.split("#", 1)[0].strip()
                if not line:
                    continue
                parts = line.split()
                owners = parts[1:] if all(OWNER.fullmatch(o) for o in parts[1:]) else []
                entries.append((parts[0], owners))
    except (OSError, ValueError) as e:
        raise Unreadable(f"{path}: {e}") from e
    return entries


def pattern_regex(pattern):
    """A CODEOWNERS pattern as a regular expression over a path.

    The gitignore rules GitHub uses: a slash at the start or in the middle
    ties the pattern to the top, `*` stays within one directory, `**`
    crosses them, and a match of a directory covers what is under it.
    `dir/*` covers only the files directly in dir, and `dir/` only what is
    under a directory dir, never a file of that name."""
    anchored = pattern.startswith("/") or "/" in pattern.strip("/")
    p = pattern.strip("/")
    if pattern.endswith("/*"):
        tail = ""
    elif pattern.endswith("/"):
        tail = "/.*"
    else:
        tail = "(?:/.*)?"
    out, i = "", 0
    while i < len(p):
        if p.startswith("**/", i):
            out, i = out + "(?:.*/)?", i + 3
        elif p.startswith("**", i):
            out, i = out + ".*", i + 2
        elif p[i] == "*":
            out, i = out + "[^/]*", i + 1
        elif p[i] == "?":
            out, i = out + "[^/]", i + 1
        else:
            out, i = out + re.escape(p[i]), i + 1
    return re.compile("^" + ("" if anchored else "(?:.*/)?") + out + tail + "$")


def gate_samples(gate, root):
    """Paths a gate pattern stands for, to ask CODEOWNERS about: for a glob,
    its stem, stem.json and every file of the checkout it covers; for a gate
    ending in `/`, the gate and every file under it in the checkout."""
    if gate.endswith("/"):
        samples = [gate]
        for top, dirs, files in os.walk(os.path.join(root, gate)):
            dirs.sort()
            rel = os.path.relpath(top, root).replace(os.sep, "/")
            samples += [f"{rel}/{f}" for f in sorted(files)]
        return samples
    if not gate.endswith("*"):
        return [gate]
    stem = gate.rstrip("*")
    samples = [stem, stem + ".json"]
    folder, base = os.path.split(gate)
    try:
        names = sorted(os.listdir(os.path.join(root, folder)))
    except OSError:
        names = []
    for name in names:
        if not fnmatch.fnmatchcase(name, base):
            continue
        path = os.path.join(root, folder, name)
        if os.path.isdir(path):
            for top, _, files in os.walk(path):
                rel = os.path.relpath(top, root).replace(os.sep, "/")
                samples += [f"{rel}/{f}" for f in sorted(files)]
        else:
            samples.append(f"{folder}/{name}")
    return samples


def gate_owner_fails(entries, root):
    """Every gate path whose last matching line is not its own owned line."""
    fails = []
    compiled = [(pat, own, pattern_regex(pat)) for pat, own in entries]
    for gate in GATE_PATHS:
        unowned = f"the gate path {gate!r} has no code owner in CODEOWNERS"
        if not gate_owners(entries, gate):
            fails.append(unowned)
            continue
        for sample in gate_samples(gate, root):
            last = None
            for pat, own, rx in compiled:
                if rx.match(sample):
                    last = (pat, own)
            if last is None or not last[1]:
                fails.append(unowned)
                break
            if last[0] != gate:
                fails.append(f"the gate path {gate!r} is taken over by the later CODEOWNERS line {last[0]!r}")
                break
    return fails


def gate_owners(entries, gate):
    """The owners of a gate path's own line, the last one if repeated."""
    owners = []
    for pat, own in entries:
        if pat == gate:
            owners = own
    return owners


def well_formed(ruleset, rid):
    """Refuse a ruleset whose rules or conditions are not the shapes read."""
    rules = ruleset.get("rules", [])
    if not isinstance(rules, list) or not all(isinstance(r, dict) for r in rules):
        raise Unreadable(f"ruleset {rid}: its rules are not a list of objects")
    if not all(isinstance(r.get("type"), str) for r in rules):
        raise Unreadable(f"ruleset {rid}: a rule's type is not text")
    if not all(isinstance(r.get("parameters") or {}, dict) for r in rules):
        raise Unreadable(f"ruleset {rid}: a rule's parameters are not an object")
    cond = ruleset.get("conditions") or {}
    if not isinstance(cond, dict) or not isinstance(cond.get("ref_name") or {}, dict):
        raise Unreadable(f"ruleset {rid}: its conditions are not an object")


def covers_engine_tags(pattern):
    """Whether a ruleset's ref pattern takes in every engine tag.

    Only `~ALL`, or a fixed prefix of refs/tags/engine-componentize-js-
    followed by `*` or `**`: GitHub reads `?`, `[...]` and a `*` that
    stops at a slash otherwise than fnmatch does, so any other pattern is
    not shown to cover them."""
    if pattern == "~ALL":
        return True
    m = PREFIX_GLOB.fullmatch(pattern) if isinstance(pattern, str) else None
    if not m:
        return False
    prefix, star = m.groups()
    stem = ENGINE_TAGS[:-1]
    return stem.startswith(prefix) and (star == "**" or "/" not in stem[len(prefix):])


def reaches_vxy_by_pattern(pattern):
    """Whether a branch ruleset's ref pattern may take in a vX.Y branch
    other than by its exact name: `~ALL`, a pattern whose fixed part, up to
    its first glob character, may begin refs/heads/vX.Y, or a pattern that
    is not text. What follows the fixed part is taken to match anything."""
    if pattern == "~ALL" or not isinstance(pattern, str):
        return True
    m = GLOB.search(pattern)
    if not m:
        return False
    fixed = pattern[:m.start()]
    return "refs/heads/v".startswith(fixed) or VXY_START.fullmatch(fixed) is not None


def engine_tag_rulesets(source, repo, tag_ids):
    """The failed checks of the engine tags, and the tag rulesets that
    cover them: active, with no exclude, and together restricting their
    creation, update and deletion."""
    covering = []
    try:
        for rid in tag_ids:
            full = source.get(f"/repos/{repo}/rulesets/{rid}")
            if not isinstance(full, dict):
                raise Unreadable(f"ruleset {rid} is not an object")
            well_formed(full, rid)
            if (full.get("enforcement") == "active" and not ref_name(full).get("exclude")
                    and any(covers_engine_tags(p) for p in ref_name(full).get("include") or [])):
                covering.append(full)
    except (Unreadable, KeyError, TypeError, AttributeError) as e:
        return [f"the tag rules cannot be read: {e}"], []
    if not covering:
        return [f"no active tag ruleset covers {ENGINE_TAGS}: any account that can push could cut an engine tag"], []
    union = {x.get("type") for r in covering for x in r.get("rules") or []}
    return [f"the engine tags {ENGINE_TAGS}: their {kind} is not restricted"
            for kind in ("creation", "update", "deletion") if kind not in union], covering


def admin_only_fails(ruleset):
    """A tag ruleset of the engine tags lets only the admin role bypass it."""
    who = f"the engine tags' ruleset {ruleset.get('name')!r}"
    actors = ruleset.get("bypass_actors")
    if not isinstance(actors, list) or not all(isinstance(a, dict) for a in actors):
        return [f"{who}: the bypass actor list is not readable"]
    others = [a for a in actors if (a.get("actor_type"), a.get("actor_id")) != ADMIN_ROLE]
    return [f"{who}: bypass actors other than the admin role: {others}"] if others else []


def engine_secret_fails(source, repo):
    """The environment `engine` holds no secret: no engine run reads one."""
    where = f"the environment {ENGINE_ENVIRONMENT!r}"
    try:
        listed = source.get(f"/repos/{repo}/environments/{ENGINE_ENVIRONMENT}/secrets", {"per_page": PAGE_SIZE})
        secrets = listed.get("secrets") if isinstance(listed, dict) else None
        if not isinstance(secrets, list) or not isinstance(listed.get("total_count"), int):
            raise Unreadable(f"{where}: its secrets are not a list")
    except (Unreadable, TypeError, AttributeError) as e:
        return [f"the secrets of the environment cannot be read: {e}"]
    if listed["total_count"] or secrets:
        names = [s.get("name") if isinstance(s, dict) else s for s in secrets]
        return [f"{where} holds {listed['total_count']} secrets, and no engine run needs one: {names}"]
    return []


def environment_fails(source, repo):
    """The environment `engine` exists, waits for a reviewer and admits
    the engine tags by a tag policy of its own."""
    where = f"the environment {ENGINE_ENVIRONMENT!r}"
    fails = []
    try:
        try:
            env = source.get(f"/repos/{repo}/environments/{ENGINE_ENVIRONMENT}")
        except Unreadable as e:
            raise Unreadable(f"{where} is missing or unread: {e}") from e
        if not isinstance(env, dict):
            raise Unreadable(f"{where} is not an object")
        rules = env.get("protection_rules") or []
        if not isinstance(rules, list) or not all(isinstance(r, dict) for r in rules):
            raise Unreadable(f"{where}: its protection rules are not a list of objects")
        if not any(r.get("type") == "required_reviewers" and r.get("reviewers") for r in rules):
            fails.append(f"{where} does not wait for a reviewer")
        policy = env.get("deployment_branch_policy")
        if not isinstance(policy, dict) or not policy.get("custom_branch_policies"):
            return fails + [f"{where} has no tag policy of its own, so it does not admit the engine tags as such"]
        listed = source.get(f"/repos/{repo}/environments/{ENGINE_ENVIRONMENT}/deployment-branch-policies",
                            {"per_page": PAGE_SIZE})
        policies = listed.get("branch_policies") if isinstance(listed, dict) else None
        if not isinstance(policies, list) or not all(isinstance(p, dict) for p in policies):
            raise Unreadable(f"{where}: its policies are not a list of objects")
        if listed.get("total_count", len(policies)) != len(policies):
            raise Unreadable(f"{where}: more policies than one page holds, which are unread")
    except (Unreadable, KeyError, TypeError, AttributeError) as e:
        return [f"the environment cannot be read: {e}"]
    tags = [p.get("name") for p in policies if p.get("type") == "tag" and isinstance(p.get("name"), str)]
    if not any(all(fnmatch.fnmatchcase(t, n) for t in ENGINE_TAG_SAMPLES) for n in tags):
        fails.append(f"{where} admits no engine tag: its tag policies are {tags}")
    return fails


def check(settings, source, root, checked=None):
    """Return every failed check as one line of text.

    With --bypass, the names of the rulesets checked go into `checked`."""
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
        tag_ids = []
        for item in listed:
            if not isinstance(item, dict):
                raise Unreadable(f"a ruleset entry is not an object: {item!r}")
            target = item.get("target")
            if target == "tag":
                tag_ids.append(item.get("id"))
                continue
            if target == "push":
                continue
            if target != "branch":
                raise Unreadable(f"ruleset {item.get('id')}: its target {target!r} is not one this check knows")
            full = source.get(f"/repos/{repo}/rulesets/{item['id']}")
            if not isinstance(full, dict):
                raise Unreadable(f"ruleset {item['id']} is not an object")
            well_formed(full, item["id"])
            full.setdefault("name", item.get("name"))
            rulesets.append(full)
    except (Unreadable, KeyError, TypeError, AttributeError) as e:
        return [f"the rules cannot be read: {e}"]

    mine = [r for r in rulesets if any(ref in branch_refs for ref in refs_include(r))]
    if not mine:
        why = ""
        excluded = [r.get("name") for r in rulesets
                    if ref_name(r).get("exclude")
                    and any(ref in branch_refs for ref in ref_name(r).get("include") or [])]
        if excluded:
            why = f" (a ref exclude, which this check does not read, keeps out: {excluded})"
        fails.append(f"no branch ruleset covers the default branch {branch!r}{why}")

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
        # Every branch ruleset, not only those that name main by ref: one
        # that reaches it by ~ALL or a glob with an exclude is checked too.
        for r in rulesets:
            bypass_free(r, f"ruleset {r.get('name')!r}")
            if checked is not None:
                checked.append(r.get("name"))
        tag_fails, covering = engine_tag_rulesets(source, repo, tag_ids)
        fails.extend(tag_fails)
        for r in covering:
            fails.extend(admin_only_fails(r))
        fails.extend(engine_secret_fails(source, repo))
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
            params = (rule_of(r, "required_status_checks") or {}).get("parameters") or {}
            for c in params.get("required_status_checks") or []:
                if isinstance(c, dict):
                    checks_seen.add(c.get("context"))
        for kind, why in [("deletion", "branch deletion is not blocked"),
                          ("non_fast_forward", "force-push is not blocked"),
                          ("pull_request", "a pull request is not required before a merge")]:
            if kind not in union:
                fails.append(f"the default branch: {why}")
        for name in REQUIRED_CHECKS:
            if name not in checks_seen:
                fails.append(f"the default branch: the check {name!r} is not required")

    for r in rulesets:
        for pattern in ref_name(r).get("include") or []:
            if reaches_vxy_by_pattern(pattern):
                fails.append(f"the branch ruleset {r.get('name')!r} reaches vX.Y branches by the pattern {pattern!r}, "
                             "not by their names: a branch any account that can push creates under it, at any "
                             "commit, would count as protected for an engine tag")

    fails.extend(engine_tag_rulesets(source, repo, tag_ids)[0])
    fails.extend(environment_fails(source, repo))

    try:
        entries = codeowners_entries(os.path.join(root, ".github", "CODEOWNERS"))
    except Unreadable as e:
        return fails + [str(e)]

    fails.extend(gate_owner_fails(entries, root))

    account_file = os.path.join(root, "api", "plugins-review-account")
    if os.path.exists(account_file):
        try:
            with open(account_file, encoding="utf-8") as f:
                account = json.load(f)
            login, acc_id = account["login"], account["id"]
        except (OSError, ValueError, KeyError, TypeError) as e:
            fails.append(f"api/plugins-review-account is unread or malformed: {e}")
        else:
            if not isinstance(acc_id, int):
                fails.append("api/plugins-review-account: the id is not a number")
            for pattern in GATE_PATHS:
                owners = gate_owners(entries, pattern)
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
    token = os.environ.get("GITHUB_TOKEN")
    if token and not args.fixtures and not args.base_url.startswith("https://"):
        print(f"fail  a token is sent only over https, not to {args.base_url}")
        return 1
    source = Source(args.base_url, args.fixtures, token)
    checked = []
    fails = check(args, source, ".", checked)
    for line in fails:
        print(f"fail  {line}")
    if fails:
        return 1
    if args.bypass:
        print(f"ok    repo-settings --bypass: none of the {len(checked)} branch rulesets of {args.repo} names a bypass actor: {checked}; "
              f"only the admin role bypasses the engine tags' rulesets; the environment {ENGINE_ENVIRONMENT!r} holds no secret")
        return 0
    print(f"note  bypass actors and the secrets of the environment {ENGINE_ENVIRONMENT!r}: not checked here; "
          "the owner checks them before a release (--bypass)")
    print(f"ok    repo-settings: {args.repo}: the default branch, the engine tags, the environment "
          f"{ENGINE_ENVIRONMENT!r} and {len(GATE_PATHS)} gate paths hold their rules")
    return 0


if __name__ == "__main__":
    sys.exit(main())
