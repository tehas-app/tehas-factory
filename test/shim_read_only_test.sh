#!/usr/bin/env bash
# Tests for host/shim/gh: the gh of a host, which runs gh itself with the
# GitHub App's token. The one law here answers the read-only marker of the
# host (#608): a write verb under TEHAS_READ_ONLY=1 is refused before gh
# runs, the shim says what it would have done, and the run ends well so the
# work goes on. A call the rule reads runs gh as any other. The api rule is
# the one the sandbox shim holds too, the two sides byte for byte: the header
# flags and the host flag are read flags on both sides.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

shim="$T_ROOT/host/shim/gh"

t_case "a write verb under the read-only marker is refused before gh runs"
cat >"$T/bin/gh" <<'S'
#!/bin/sh
printf '%s\n' "$*" >>"$T/shim-ran"
S
chmod +x "$T/bin/gh"
rm -f "$T/shim-ran"
T_ENV=(TEHAS_HOME="$T" TEHAS_GH_TOKEN=dummy TEHAS_READ_ONLY=1)
t_run "'$shim' issue edit owner/repo 7 --title held-back"
t_eq "$t_rc" 0
t_contains "$t_out" "read-only: would gh issue edit"
if [ -e "$T/shim-ran" ]; then t_bad "the stub gh ran although the call was refused"; fi


t_case "read-only: a header or host flag keeps an api read answering, on either side of the wall"
for call in "api -H Accept:x repos/acme/widget" "api -HAccept:x repos/acme/widget" \
  "api -H Accept:application/vnd.github+json repos/acme/widget" \
  "api --header Accept:x repos/acme/widget" "api --header=Accept:x repos/acme/widget" \
  "api --hostname ghe.example.com repos/acme/widget" "api --hostname=ghe.example.com repos/acme/widget" \
  "api --hostname ghe.example.com -X GET repos/acme/widget" "api -X GET repos/acme/widget --header Accept:mutation/x" "api -X GET repos/acme/widget --jq .mutation"; do
  rm -f "$T/shim-ran"
  t_run "'$shim' $call"
  t_eq "$t_rc" 0
  t_lacks "$t_out" "read-only: would gh"
  t_eq "$(cat "$T/shim-ran")" "$call"
done

t_case "read-only: a header or host flag beside a field or a method is still a write"
for call in "api -H Accept:x -f body=hi repos/acme/widget" "api --header Accept:x -X POST repos/acme/widget" \
  "api --hostname ghe.example.com -f body=hi repos/acme/widget" "api --header=Accept:x --method=POST repos/acme/widget" \
  "api --hostname=ghe.example.com --method=DELETE repos/acme/widget" "api graphql -f query=mutation{x}" "api graphql -X GET -f query=mutation{x} --jq .x"; do
  rm -f "$T/shim-ran"
  t_run "'$shim' $call"
  t_eq "$t_rc" 0
  t_contains "$t_out" "read-only: would gh"
  if [ -e "$T/shim-ran" ]; then t_bad "gh ran although the call was refused: $call"; fi
done

t_case "read-only: an abbreviation of the header or the host flag is held back as a write"
for call in "api --heade Accept:x repos/acme/widget" "api --head Accept:x repos/acme/widget" \
  "api --hostnam ghe.example.com repos/acme/widget"; do
  rm -f "$T/shim-ran"
  t_run "'$shim' $call"
  t_eq "$t_rc" 0
  t_contains "$t_out" "read-only: would gh"
  if [ -e "$T/shim-ran" ]; then t_bad "gh ran although the call was refused: $call"; fi
done

t_done
