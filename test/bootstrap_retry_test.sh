#!/usr/bin/env bash
# Tests for bootstrap.sh's downloads in the user part: one that breaks is tried
# once more after a pause and said, a second break stops the step as before,
# and a download that does not match its sum is never tried again.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# shellcheck source=test/bootstrap_lib.sh
. "$(dirname "$0")/bootstrap_lib.sh" || exit 1

dl=$T/home/tehas/tmp/dl
jq_url=https://github.com/jqlang/jq/releases/download/jq-$JQ_VERSION/jq-linux-amd64
# A jq at the pin, and a checkout whose versions.env has its sum.
printf '#!/bin/sh\necho jq-%s\n' "$JQ_VERSION" >"$T/jq-pinned"
jq_checkout=$(pin_checkout)
sed -i "s/^JQ_SHA256=.*/JQ_SHA256=$(sha256sum "$T/jq-pinned" | cut -d ' ' -f 1)/" "$jq_checkout/host/versions.env"
jq_fetch() { # <breaks> <what a whole download holds>
  all_present
  t_stub jq "[ \"\${1:-}\" = --version ] && { echo jq-1.7.1; exit 0; }; exec $jq_real \"\$@\""
  rm -rf "$dl" "$T/home/tehas/bin/jq" "$T"/calls/*
  echo "$1" >"$T/left-curl"
  t_stub curl "$(cut_short curl)
while [ \$# -gt 0 ]; do [ \"\$1\" = -o ] && { cp '$2' \"\$2\"; exit 0; }; shift; done"
  t_run "$jq_checkout/bootstrap.sh user"
}

t_case "a download that breaks once is tried once more after 30 seconds, and kept"
jq_fetch 1 "$T/jq-pinned"
said_again 1 "$jq_url" "$(t_calls curl | grep -c "$jq_url")"
t_eq "$(cat "$T/home/tehas/bin/jq")" "$(cat "$T/jq-pinned")"
t_eq "$(ls "$dl")" jq

t_case "a download that breaks twice stops user and leaves no part of it"
jq_fetch 2 "$T/jq-pinned"
said_again 2 "$jq_url" "$(t_calls curl | grep -c "$jq_url")"
t_contains "$t_out" "bootstrap: could not download $jq_url"
t_eq "$(ls "$dl")$([ -e "$T/home/tehas/bin/jq" ] && echo installed)" ""

t_case "a download that does not match its sum is not tried again"
echo tampered >"$T/jq-tampered"
jq_fetch 0 "$T/jq-tampered"
t_eq "$t_rc" 1
t_contains "$t_out" "checksum mismatch for jq"
t_eq "$(t_calls curl | grep -c "$jq_url"):$(t_calls sleep)" "1:"
t_lacks "$t_out" "trying once more"

t_done
