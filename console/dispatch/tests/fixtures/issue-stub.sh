#!/usr/bin/env bash
n=${1:?}
fx=$T/fx
ev=$( [ -r "$fx/events-$n.json" ] && printf '%s' "$(<"$fx/events-$n.json")" || echo "[]" )
dropped=$([ -e "$fx/page-drops-events" ] && echo true || echo false)
jq -n --argjson n "$n" --argjson ev "$ev" --argjson dropped "$dropped" '
  # GraphQL names the user id databaseId; an id the REST fixture gives is kept.
  # A login with no id given carries the one every answer gives it: the
  # sum of its characters, as uid() in tests/common has it.
  def actor($a): if $a == null then null else {login: $a.login}
    + (if $a | has("id") then {databaseId: $a.id}
       elif $a | has("databaseId") then {databaseId: $a.databaseId}
       elif ($a.login // "") != "" then {databaseId: ($a.login | sub("\\[bot\\]$"; "") | explode | add)}
       else {} end) end;
  # A label event the case gave no time is stamped a second apart in list
  # order before any it gave one, as the old rules ordered it; an explicit
  # null stays none. It carries an id of its own, and its label the id tehas
  # labels pins it to unless the case names one.
  def two($x): ($x | tostring) as $t | if ($t | length) < 2 then "0" + $t else $t end;
  def evnode($e; $k; $n): ($e.event == "labeled" or $e.event == "unlabeled") as $mark |
    {__typename: (if $e.event == "labeled" then "LabeledEvent"
      elif $e.event == "unlabeled" then "UnlabeledEvent" else "RenamedTitleEvent" end),
    createdAt: (if ($e | has("created_at")) or ($mark | not) then $e.created_at
      else "2020-01-01T" + two($k / 3600 | floor) + ":" + two($k % 3600 / 60 | floor) + ":" + two($k % 60) + "Z" end),
    actor: actor($e.actor)}
    + (if $mark then {id: "LE_\($n)_\($k)"} else {} end)
    + (if $e.label then {label: ({id: ("LA_" + ($e.label.name // "" | ltrimstr("tehas:")))} + $e.label)} else {} end)
    # A rename answers its titles: the adapter reads an event that names
    # none as no answer at all.
    + (if $e.event == "renamed" then {previousTitle: ($e.previous_title // "an old title"),
        currentTitle: ($e.current_title // "a new title")} else {} end);
  ([$ev | to_entries[] | select($dropped | not) | evnode(.value; .key; $n)]) as $nodes |
  {data: {repository: {databaseId: 111, issue: {number: $n, milestone: null,
    closes: {totalCount: 0, pageInfo: {hasPreviousPage: false, startCursor: null}, nodes: []},
    blockedBy: {totalCount: 0, nodes: []},
    subIssues: {totalCount: 0, pageInfo: {hasNextPage: false, endCursor: null}, nodes: []},
    mentions: {totalCount: 0, pageInfo: {hasNextPage: false, endCursor: null}, nodes: []},
    events: {totalCount: ($nodes | length),
      pageInfo: {hasNextPage: false, endCursor: null, hasPreviousPage: false, startCursor: null},
      nodes: $nodes},
    parent: null}}}}'
