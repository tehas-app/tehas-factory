#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""merge-train: post the merge-train status on a pull request's head, and
only when everything a merge waits for holds.

The ruleset of the branch named in .github/merge-train.json requires the
commit status `merge-train` before a merge. This posts it with `success`
when, on the pull request's exact head:

1. the pull request is open, not a draft, into that branch, and not from
   a fork;
2. the head contains the branch's current tip, so a squash's tree is the
   head's tree;
3. every other check run and commit status on the head has finished with
   success, and the checks the settings expect and the branch rules
   require have all reported. A skipped or neutral run passes only when
   the settings list its name under may_skip. merge-train itself and the
   runs of this workflow are left out;
4. a person said go on this head: an account of the settings' allowed
   list (login and id) applied the settings' label, read from the label
   events, and the label is still on. The go is bound to the head it was
   given on: --record-go, run on the labeled event, posts merge-train as
   `pending` with "go from @login" on the head of that event, and only
   when the event's sender is that same allowed account and the label
   was not applied again after the event. A new head has no go until the
   label is applied again. A go counts only when its status is newer than
   the newest application of the label, so a go left on an earlier head
   does not come back when the head returns to it. The statuses belong to
   the commit, so a go recorded through one pull request counts for
   another on the same head into the same base: the same content the
   person approved.

A success is not final. On a push, this job's success on the head the
push replaced becomes `failure`, so no success outlives its head; when
that head cannot be read from the event the run says so and goes on.
Each later run reads everything again. When the label comes off, or is
applied again by an account not allowed, or when the head no longer
contains the tip or a check fails on a re-run, a merge-train status this
job posted on the head becomes `failure`. So does its success when the
label was applied again after it, or when the pull request is closed,
made a draft or moved to another base. A fork's head is never written
to. When a check runs again on a head that has success, the go goes back
to `pending` until it finishes. Just before posting success the run
reads the label events again and posts nothing when the go is gone. A
status a person posted is never changed. A push to the base branch
starts no run. The ruleset's strict status policy is off today, to be
turned on once this job is in place; until then a success can outlive a
moved tip, since condition 2 is read only when a run happens.

Any answer that cannot be read, or that does not have the shape read,
stops the run, and success is never posted on it. Withdrawal fails
closed: a run that would take a success back (the label is off or was
applied by an account not allowed, the pull request is closed, a draft
or into another base, a check failed, or a push replaced the head)
posts failure on that head instead, saying the answers could not be
read. Nothing here runs or checks out the pull request's code:
everything is read through the API.

Usage: merge-train.py --pr N [--repo owner/name] [--config FILE]
                      [--wait SECONDS] [--interval SECONDS]
                      [--record-go --event-label NAME --event-head SHA
                       --event-sender-login LOGIN --event-sender-id ID
                       --event-at TIME]
                      [--event-action ACTION --event-before SHA]
                      [--run-url URL] [--base-url URL] [--fixtures DIR]
  --repo        default: the GITHUB_REPOSITORY environment.
  --config      default: .github/merge-train.json.
  --wait        how long to wait for checks still running, default 0.
  --interval    how often to read them again while waiting, default 60.
  --record-go   record the go of a labeled event instead of evaluating.
  --event-*     the labeled event's label, head, sender and time.
  --event-action, --event-before
                the event's action, and on a synchronize the head the
                push replaced.
  --run-url     the link a posted status carries.
  --base-url    the code host's API, default https://api.github.com.
  --fixtures    read each answer from DIR/<path with / as _>.json, and
                print what would be posted; for the tests.

GITHUB_TOKEN is sent when set, only over https. Exit 0 when the run
decided (posted, or said why not), 1 when a setting or an answer cannot
be read: then nothing is posted but the failure of a withdrawal.
"""

import argparse
import datetime
import http.client
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

CONTEXT = "merge-train"
# The check runs of this workflow's own jobs, by the app that runs them.
# None is named CONTEXT: a check run of that name would meet the rule.
OWN_JOBS = {"merge-train: record go", "merge-train: post"}
ACTIONS_APP_ID = 15368
# The account a workflow's token posts as.
ACTIONS_BOT = ("github-actions[bot]", 41898282)
GO_PREFIX = "go from @"
PAGE_SIZE = 100
MAX_PAGES = 10
SHA = re.compile(r"[0-9a-f]{40}")
TIME = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")
CONFIG_KEYS = {"branch", "label", "allowed", "expect", "may_skip"}
# The event's time is the pull request's updated_at, which the code host
# stamps in the same change that writes the label event; the two are
# separate writes in whole seconds, so they may differ by a second or two.
EVENT_SKEW = datetime.timedelta(seconds=5)


class Unreadable(Exception):
    """An answer or a setting that cannot be read: nothing is shown to hold."""


class Withdrawing(Exception):
    """An answer cannot be read while the run withdraws from head: failure
    is posted there rather than leaving a success."""

    def __init__(self, head, reason, cause):
        super().__init__(f"{reason}: {cause}")
        self.head, self.reason, self.cause = head, reason, cause


def newest_or_withdraw(source, repo, head, reason):
    """newest_status, read while withdrawing from head for reason."""
    try:
        return newest_status(source, repo, head)
    except Unreadable as e:
        raise Withdrawing(head, reason, e) from e


# Its twin is Source in scripts/check-repo-settings.py: a fix to the reading
# of the code host in one belongs in the other too.
class Source:
    """Reads and posts to the code host, or to the fixtures of a test run."""

    def __init__(self, base_url, fixtures, token):
        self.base_url = base_url.rstrip("/")
        self.fixtures = fixtures
        self.token = token
        self.posted = []

    def request(self, path, params=None, body=None):
        url = self.base_url + path
        if params:
            url += "?" + "&".join(f"{k}={v}" for k, v in sorted(params.items()))
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(url, data=data, method="GET" if body is None else "POST")
        req.add_header("Accept", "application/vnd.github+json")
        if body is not None:
            req.add_header("Content-Type", "application/json")
        if self.token:
            req.add_unredirected_header("Authorization", f"Bearer {self.token}")
        return req

    def fixture(self, path, page=1):
        name = path.strip("/").replace("/", "_") + ("" if page == 1 else f"_page{page}") + ".json"
        full = os.path.join(self.fixtures, name)
        if page > 1 and not os.path.exists(full):
            return None
        try:
            with open(full, encoding="utf-8") as f:
                return json.load(f)
        except (OSError, ValueError) as e:
            raise Unreadable(f"{name}: {e}") from e

    def fetch(self, path, params):
        """One answer and whether the code host has a next page."""
        req = self.request(path, params)
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                return json.load(r), 'rel="next"' in (r.headers.get("Link") or "")
        except (urllib.error.URLError, http.client.HTTPException, OSError, ValueError) as e:
            raise Unreadable(f"{req.full_url}: {e}") from e

    def get(self, path, params=None):
        if self.fixtures:
            return self.fixture(path)
        body, more = self.fetch(path, params)
        if more:
            raise Unreadable(f"{path}: the answer has a next page, which is unread")
        return body

    def pages(self, path):
        """The pages of a list answer, read as they are asked for, up to MAX_PAGES."""
        for page in range(1, MAX_PAGES + 1):
            if self.fixtures:
                body = self.fixture(path, page)
                if body is None:
                    return
                more = self.fixture(path, page + 1) is not None
            else:
                body, more = self.fetch(path, {"per_page": PAGE_SIZE, "page": page})
            if not isinstance(body, list):
                raise Unreadable(f"{path}: the answer is not a list")
            yield body
            if not more:
                return
        raise Unreadable(f"{path}: more than {MAX_PAGES} pages, the rest is unread")

    def get_list(self, path):
        return [item for page in self.pages(path) for item in page]

    def post(self, path, body):
        self.posted.append((path, body))
        if self.fixtures:
            return
        req = self.request(path, body=body)
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                r.read()
        except (urllib.error.URLError, http.client.HTTPException, OSError) as e:
            raise Unreadable(f"posting to {req.full_url}: {e}") from e


def load_config(path):
    try:
        with open(path, encoding="utf-8") as f:
            c = json.load(f)
    except (OSError, ValueError) as e:
        raise Unreadable(f"{path}: {e}") from e
    if not isinstance(c, dict) or set(c) != CONFIG_KEYS:
        raise Unreadable(f"{path}: the settings must hold exactly {sorted(CONFIG_KEYS)}")
    for key in ("branch", "label"):
        if not isinstance(c[key], str) or not c[key]:
            raise Unreadable(f"{path}: {key} is not a name")
    allowed = c["allowed"]
    if not isinstance(allowed, list) or not allowed or not all(
            isinstance(a, dict) and set(a) == {"login", "id"} and isinstance(a["login"], str)
            and type(a["id"]) is int for a in allowed):
        raise Unreadable(f"{path}: allowed is not a list of accounts, each a login and an id")
    for key in ("expect", "may_skip"):
        if not isinstance(c[key], list) or not all(isinstance(x, str) for x in c[key]):
            raise Unreadable(f"{path}: {key} is not a list of check names")
    return c


def account(obj):
    """(login, id) of an actor or creator, or None."""
    if not isinstance(obj, dict):
        return None
    return obj.get("login"), obj.get("id")


def read_pr(source, repo, number):
    pr = source.get(f"/repos/{repo}/pulls/{number}")
    if not isinstance(pr, dict):
        raise Unreadable("the pull request is not an object")
    try:
        head = pr["head"]["sha"]
        labels = [label["name"] for label in pr["labels"]]
        base = pr["base"]["ref"], (pr["base"].get("repo") or {}).get("full_name")
    except (KeyError, TypeError, AttributeError) as e:
        raise Unreadable(f"the pull request lacks {e}") from e
    if not isinstance(head, str) or not SHA.fullmatch(head):
        raise Unreadable(f"the pull request's head {head!r} is not a commit id")
    return pr, head, labels, base


def from_fork(pr, repo):
    """The head is in a fork, or in a repository that is gone."""
    head_repo = pr["head"].get("repo")
    return not isinstance(head_repo, dict) or head_repo.get("full_name") != repo


def shape_fails(pr, base, repo, branch):
    """Condition 1: open, into the branch, not a draft, not a fork."""
    fails = []
    if pr.get("state") != "open":
        fails.append("the pull request is not open")
    if pr.get("draft") is not False:
        fails.append("the pull request is a draft")
    if base != (branch, repo):
        fails.append(f"its base is {base[0]!r}, not {branch!r} of {repo}")
    if from_fork(pr, repo):
        fails.append("its head is in a fork, or in a repository that is gone")
    return fails


def allowed(who, config):
    return who is not None and [who[0], who[1]] in [[a["login"], a["id"]] for a in config["allowed"]]


def label_go(source, repo, number, labels, config):
    """Who said go and when, or why nobody did: (account, None, created_at)
    or (None, reason, None)."""
    label = config["label"]
    if label not in labels:
        return None, f"the label {label!r} is not on the pull request", None
    events = source.get_list(f"/repos/{repo}/issues/{number}/events")
    last = None
    for e in events:
        if not isinstance(e, dict):
            raise Unreadable("a pull request event is not an object")
        if not isinstance(e.get("label") or {}, dict):
            raise Unreadable("the label of a pull request event is not an object")
        if e.get("event") in ("labeled", "unlabeled") and (e.get("label") or {}).get("name") == label:
            last = e
    if last is None or last.get("event") != "labeled":
        return None, f"the label {label!r} is not on the pull request", None
    who = account(last.get("actor"))
    if not allowed(who, config):
        return None, f"the label {label!r} was applied by {who}, which is not allowed to say go", None
    return who, None, last.get("created_at")


def newer(status, labeled_at):
    """The status was created after the label was applied. Equal times, or
    a time that cannot be read, are not newer."""
    at = status.get("created_at")
    return (all(isinstance(t, str) and TIME.fullmatch(t) for t in (at, labeled_at))
            and at > labeled_at)


def parse_time(t):
    """A time of the code host, or None when it cannot be read."""
    if not isinstance(t, str) or not TIME.fullmatch(t):
        return None
    try:
        return datetime.datetime.strptime(t, "%Y-%m-%dT%H:%M:%SZ")
    except ValueError:
        return None


def newest_status(source, repo, head):
    """The newest merge-train status on the head: the code host lists the
    newest first, so the pages are read only until the first one."""
    for page in source.pages(f"/repos/{repo}/commits/{head}/statuses"):
        for s in page:
            if not isinstance(s, dict):
                raise Unreadable("a status of the head is not an object")
            if s.get("context") == CONTEXT:
                return s
    return None


def mine(status):
    return status is not None and account(status.get("creator")) == ACTIONS_BOT


def tip_fails(source, repo, head, branch):
    """Condition 2: the branch's tip is an ancestor of the head."""
    try:
        tip = source.get(f"/repos/{repo}/branches/{branch}")["commit"]["sha"]
        if not isinstance(tip, str) or not SHA.fullmatch(tip):
            raise Unreadable(f"the tip {tip!r} is not a commit id")
        cmp = source.get(f"/repos/{repo}/compare/{tip}...{head}")
        status, behind = cmp["status"], cmp["behind_by"]
    except (KeyError, TypeError) as e:
        raise Unreadable(f"the branch or the comparison lacks {e}") from e
    if status in ("ahead", "identical") and behind == 0:
        return []
    return [f"the head does not contain the tip {tip[:7]} of {branch} ({status}, {behind} behind): update the branch"]


def check_verdict(source, repo, head, config, succeeded=False):
    """Condition 3, as ("hold" | "pending" | "fail", reasons). On a head
    with success, a check seen failing withdraws it even when a later
    answer cannot be read."""
    failed = []
    try:
        return read_checks(source, repo, head, config, failed)
    except Unreadable as e:
        if succeeded and failed:
            raise Withdrawing(head, f"a check did not pass: {', '.join(failed)}", e) from e
        raise


def read_checks(source, repo, head, config, failed):
    """check_verdict's reading. failed gathers each failure as it is seen;
    a skip waits for the branch rules, read last."""
    try:
        runs = source.get(f"/repos/{repo}/commits/{head}/check-runs", {"per_page": PAGE_SIZE})
        run_list = runs["check_runs"]
        if not isinstance(run_list, list) or runs["total_count"] != len(run_list):
            raise Unreadable("the check runs are not one whole page")
        seen, pending, skipped = set(), [], []
        for r in run_list:
            name = r["name"]
            if name in OWN_JOBS and (r.get("app") or {}).get("id") == ACTIONS_APP_ID:
                continue
            seen.add(name)
            if r["status"] != "completed":
                pending.append(f"{name} ({r['status']})")
            elif r["conclusion"] == "success":
                pass
            elif (r["conclusion"] in ("neutral", "skipped") and name in config["may_skip"]
                  and name not in config["expect"]):
                skipped.append((name, r["conclusion"]))
            else:
                failed.append(f"{name} ({r['conclusion']})")
        combined = source.get(f"/repos/{repo}/commits/{head}/status", {"per_page": PAGE_SIZE})
        statuses = combined["statuses"]
        if not isinstance(statuses, list) or combined["total_count"] != len(statuses):
            raise Unreadable("the commit statuses are not one whole page")
        for s in statuses:
            context = s["context"]
            if context == CONTEXT:
                continue
            seen.add(context)
            if s["state"] == "pending":
                pending.append(f"{context} (pending)")
            elif s["state"] != "success":
                failed.append(f"{context} ({s['state']})")
        rules = source.get(f"/repos/{repo}/rules/branches/{config['branch']}")
        if not isinstance(rules, list):
            raise Unreadable("the branch rules are not a list")
        required = set()
        for rule in rules:
            if rule["type"] == "required_status_checks":
                for c in rule["parameters"]["required_status_checks"]:
                    required.add(c["context"])
        failed += [f"{name} ({conclusion})" for name, conclusion in skipped if name in required]
    except (KeyError, TypeError, AttributeError) as e:
        raise Unreadable(f"the checks of the head lack {e}") from e
    missing = sorted((set(config["expect"]) | required) - {CONTEXT} - seen)
    pending += [f"{name} (not reported yet)" for name in missing]
    if failed:
        return "fail", [f"a check did not pass: {', '.join(failed)}"]
    if pending:
        return "pending", [f"checks are pending: {', '.join(pending)}"]
    return "hold", []


def evaluate(source, repo, number, config):
    """One reading: (verdict, head, reasons, who). The verdict is "success",
    "withdraw", "pending", "regress" (success on the head while a check
    runs again), "done" (success on the head, and it still holds) or "no"."""
    pr, head, labels, base = read_pr(source, repo, number)
    fails = shape_fails(pr, base, repo, config["branch"])
    if fails:
        if not from_fork(pr, repo):
            newest = newest_or_withdraw(source, repo, head, fails[0])
            if mine(newest) and newest.get("state") == "success":
                return "withdraw", head, fails, None
        return "no", head, fails, None
    who, why, labeled_at = label_go(source, repo, number, labels, config)
    if who is None:
        newest = newest_or_withdraw(source, repo, head, why)
        if mine(newest) and newest.get("state") in ("pending", "success"):
            return "withdraw", head, [why], None
        return "no", head, [why], None
    newest = newest_status(source, repo, head)
    succeeded = mine(newest) and newest.get("state") == "success"
    if succeeded and not newer(newest, labeled_at):
        return "withdraw", head, ["the label was applied again after this success:"
                                  " remove it and apply it again on this head"], who
    if not succeeded and not (mine(newest) and newest.get("state") == "pending" and newer(newest, labeled_at)
                              and str(newest.get("description", "")).startswith(GO_PREFIX)):
        return "no", head, ["no go on this head: the label was applied on an earlier head;"
                            " remove it and apply it again"], who
    fails = tip_fails(source, repo, head, config["branch"])
    if fails:
        return "withdraw" if succeeded else "no", head, fails, who
    verdict, reasons = check_verdict(source, repo, head, config, succeeded)
    if succeeded:
        return {"hold": "done", "pending": "regress", "fail": "withdraw"}[verdict], head, \
            reasons or ["merge-train is already success on this head, and it still holds"], who
    return {"hold": "success", "pending": "pending", "fail": "no"}[verdict], head, reasons, who


def post(source, repo, head, state, description, run_url):
    body = {"state": state, "context": CONTEXT, "description": description[:140]}
    if run_url:
        body["target_url"] = run_url
    source.post(f"/repos/{repo}/statuses/{head}", body)
    where = "would post" if source.fixtures else "posted"
    print(f"{where} {state} on {head}: {body['description']}")


def go_gone(source, repo, number, config, head):
    """Why the go no longer holds on head, read again, or None."""
    _, now, labels, _ = read_pr(source, repo, number)
    if now != head:
        return f"the head moved to {now[:7]} just before posting"
    who, why, _ = label_go(source, repo, number, labels, config)
    return None if who else f"{why}, read again just before posting"


def withdraw_replaced(source, repo, before, run_url):
    """On a push: this job's success on the head it replaced becomes
    failure, so no success outlives its head. 1 when an answer cannot
    be read."""
    if not isinstance(before, str) or not SHA.fullmatch(before):
        print(f"note  the head the push replaced ({before!r}) cannot be read: going on with the current head")
        return 0
    try:
        newest = newest_or_withdraw(source, repo, before, "the head moved")
        if mine(newest) and newest.get("state") == "success":
            post(source, repo, before, "failure", "go withdrawn: the head moved", run_url)
    except Withdrawing as e:
        return post_unread(source, repo, e, run_url)
    except Unreadable as e:
        print(f"fail  an answer cannot be read: {e}")
        return 1
    return 0


def post_unread(source, repo, e, run_url):
    """Failure on the head a run was withdrawing from when it could not
    read an answer: failure is the safe direction. Always 1."""
    print(f"fail  an answer cannot be read while withdrawing: {e}")
    try:
        post(source, repo, e.head, "failure", f"go withdrawn, the answers could not be read: {e.reason}", run_url)
    except Unreadable as err:
        print(f"fail  {err}")
    return 1


def run(source, repo, number, config, wait, interval, sleep=time.sleep, clock=time.monotonic, run_url=None,
        event_before=None):
    """Evaluate, waiting while checks run, then post what holds.
    event_before is the head a push replaced, given only on a push."""
    deadline = clock() + wait
    code = 0
    if event_before is not None:
        code = withdraw_replaced(source, repo, event_before, run_url)
    try:
        while True:
            verdict, head, reasons, who = evaluate(source, repo, number, config)
            if verdict == "regress":
                # Back to the go, so success waits for the check that runs again.
                post(source, repo, head, "pending", f"{GO_PREFIX}{who[0]} on {head[:7]}; a check runs again",
                     run_url)
                verdict = "pending"
            if verdict != "pending" or clock() + interval > deadline:
                break
            print(f"wait  {head[:7]}: {'; '.join(reasons)}")
            sleep(interval)
        for line in reasons:
            print(f"note  {line}")
        if verdict == "success":
            gone = go_gone(source, repo, number, config, head)
            if gone:
                print(f"note  {gone}")
                print(f"skip  nothing posted on {head}")
            else:
                post(source, repo, head, "success", "every check passed, the tip is in, and a person said go",
                     run_url)
        elif verdict == "withdraw":
            post(source, repo, head, "failure", f"go withdrawn: {reasons[0]}", run_url)
        else:
            print(f"skip  nothing posted on {head}")
    except Withdrawing as e:
        return post_unread(source, repo, e, run_url)
    except Unreadable as e:
        print(f"fail  an answer cannot be read, nothing posted: {e}")
        return 1
    return code


def record_go(source, repo, number, config, event_label, event_head, sender, event_at, run_url=None):
    """On a labeled event: bind the go to the head the label was applied on.
    sender is the event's (login, id): the label events can lag behind it.
    event_at is the event's time: a job that waited in a queue records
    nothing when the newest application of the label is later than it,
    nor while the newest label event is older than it."""
    if event_label != config["label"]:
        print(f"skip  the label {event_label!r} is not the go label")
        return 0
    try:
        pr, head, labels, base = read_pr(source, repo, number)
        fails = shape_fails(pr, base, repo, config["branch"])
        if head != event_head:
            fails.append(f"the head moved since the label was applied ({event_head[:7]} then, {head[:7]} now)")
        if not fails:
            who, why, labeled_at = label_go(source, repo, number, labels, config)
            event_time, label_time = parse_time(event_at), parse_time(labeled_at)
            if who is not None:
                # Shows on a live run whether EVENT_SKEW holds.
                print(f"note  the event's time {event_at}, the newest label event's {labeled_at}")
            if who is None:
                fails.append(why)
            elif event_time is None or label_time is None:
                fails.append(f"the time of the event ({event_at!r}) or of the label ({labeled_at!r})"
                             " cannot be read")
            elif label_time > event_time + EVENT_SKEW:
                fails.append(f"the label was applied again at {labeled_at}, after this event at {event_at}")
            elif label_time < event_time - EVENT_SKEW:
                fails.append(f"the newest label event at {labeled_at} is older than this event at {event_at}:"
                             " the events have not caught up")
            elif not allowed(sender, config):
                fails.append(f"the event was sent by {sender}, which is not allowed to say go")
            elif sender != who:
                fails.append(f"the event was sent by {sender}, but the newest label event is by {who}:"
                             " the events have not caught up")
        if fails:
            for line in fails:
                print(f"note  {line}")
            print("skip  no go recorded")
            return 0
        post(source, repo, head, "pending", f"{GO_PREFIX}{who[0]} on {head[:7]}; waiting for the checks", run_url)
    except Unreadable as e:
        print(f"fail  an answer cannot be read, nothing posted: {e}")
        return 1
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", ""))
    ap.add_argument("--pr", required=True)
    ap.add_argument("--config", default=os.path.join(".github", "merge-train.json"))
    ap.add_argument("--wait", type=int, default=0)
    ap.add_argument("--interval", type=int, default=60)
    ap.add_argument("--record-go", action="store_true")
    ap.add_argument("--event-label", default="")
    ap.add_argument("--event-head", default="")
    ap.add_argument("--event-sender-login", default="")
    ap.add_argument("--event-sender-id", default="")
    ap.add_argument("--event-at", default="")
    ap.add_argument("--event-action", default="")
    ap.add_argument("--event-before", default="")
    ap.add_argument("--run-url")
    ap.add_argument("--base-url", default="https://api.github.com")
    ap.add_argument("--fixtures")
    args = ap.parse_args(argv)
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", args.repo):
        print("fail  no repository named: pass --repo owner/name or set GITHUB_REPOSITORY")
        return 1
    if not re.fullmatch(r"[1-9][0-9]*", args.pr):
        print(f"fail  {args.pr!r} is not a pull request number")
        return 1
    token = os.environ.get("GITHUB_TOKEN")
    if not args.fixtures and not args.base_url.startswith("https://"):
        print(f"fail  the code host is reached only over https, not {args.base_url}")
        return 1
    if not args.fixtures and not token:
        print("fail  no GITHUB_TOKEN: a status cannot be posted")
        return 1
    try:
        config = load_config(args.config)
    except Unreadable as e:
        print(f"fail  the settings cannot be read: {e}")
        return 1
    source = Source(args.base_url, args.fixtures, token)
    if args.record_go:
        if not SHA.fullmatch(args.event_head):
            print(f"fail  {args.event_head!r} is not a commit id")
            return 1
        if not args.event_sender_login or not re.fullmatch(r"[1-9][0-9]*", args.event_sender_id):
            print("fail  the event's sender needs a login and an id")
            return 1
        if parse_time(args.event_at) is None:
            print(f"fail  the event's time {args.event_at!r} cannot be read")
            return 1
        sender = (args.event_sender_login, int(args.event_sender_id))
        return record_go(source, args.repo, int(args.pr), config, args.event_label, args.event_head, sender,
                         args.event_at, args.run_url)
    before = args.event_before if args.event_action == "synchronize" else None
    return run(source, args.repo, int(args.pr), config, args.wait, args.interval, run_url=args.run_url,
               event_before=before)


if __name__ == "__main__":
    sys.exit(main())
