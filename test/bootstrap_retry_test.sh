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

for n in 1 2; do
  t_case "npm ci of a pinned tree that breaks $n times is tried once more after 30 seconds"
  all_present
  rm -rf "$T/home/tehas/tools/npm/pi" "$T"/calls/*
  t_stub_npm_ci
  # The whole install, which records no call of its own.
  grep -vF "$T/calls/npm" "$T/bin/npm" >"$T/bin/npm-whole" && chmod +x "$T/bin/npm-whole"
  echo "$n" >"$T/left-npm"
  t_stub npm "$(cut_short npm)
exec '$T/bin/npm-whole' \"\$@\""
  t_run "$bootstrap user"
  said_again "$n" "the npm tree pi" "$(t_calls npm | grep -c '^ci ')"
  [ "$n" = 1 ] || t_contains "$t_out" "bootstrap: npm ci installed nothing for @earendil-works/pi-coding-agent"
done

# <command>|<crate>|<what --version says>
for tool in "vipune|vipune|vipune $VIPUNE_VERSION" "oo|double-o|oo $OO_VERSION"; do
  IFS='|' read -r tool_cmd tool_crate tool_says <<<"$tool"
  for n in 1 2; do
    t_case "cargo install of $tool_crate that breaks $n times is tried once more after 30 seconds"
    all_present
    rm -rf "$T/bin/${tool_cmd:?}" "$T/home/.cargo" "$T"/calls/*
    mkdir -p "$T/home/.cargo/bin"
    echo "$n" >"$T/left-cargo"
    t_stub cargo "$(cut_short cargo)
printf '#!/bin/sh\necho %s\n' '$tool_says' >'$T/home/.cargo/bin/$tool_cmd'; chmod 755 '$T/home/.cargo/bin/$tool_cmd'"
    t_run "$bootstrap user"
    said_again "$n" "$tool_crate $(cut -d ' ' -f 2 <<<"$tool_says")" "$(t_calls cargo | grep -c "^install $tool_crate ")"
  done
done

# The codebase-memory installer is fetched and checked by its sum, and then
# downloads the archive itself: a break there runs the checked script again.
mkdir -p "$T/cbm"
printf '#!/bin/bash\necho "$*" >>"$T/calls/cbm-install"\n%s\n' "$(cut_short cbm)" >"$T/cbm/install.sh"
printf 'printf "#!/bin/sh\\necho codebase-memory-mcp %s\\n" >"$HOME/.local/bin/codebase-memory-mcp"\n' "$CBM_VERSION" >>"$T/cbm/install.sh"
printf 'chmod 755 "$HOME/.local/bin/codebase-memory-mcp"\n' >>"$T/cbm/install.sh"
cbm_checkout=$(pin_checkout)
mv "$cbm_checkout" "$T/cbm/checkout"
sed -i "s/^CBM_INSTALLER_SHA256=.*/CBM_INSTALLER_SHA256=$(sha256sum "$T/cbm/install.sh" | cut -d ' ' -f 1)/" "$T/cbm/checkout/host/versions.env"
for n in 1 2; do
  t_case "the codebase-memory installer whose download breaks $n times is run once more after 30 seconds"
  all_present
  t_stub codebase-memory-mcp "echo 'codebase-memory-mcp 0.0.1'"
  rm -rf "$dl" "$T/home/.local/bin/codebase-memory-mcp" "$T"/calls/*
  echo "$n" >"$T/left-cbm"
  t_stub curl "while [ \$# -gt 0 ]; do [ \"\$1\" = -o ] && { cp '$T/cbm/install.sh' \"\$2\"; exit 0; }; shift; done"
  t_run "$T/cbm/checkout/bootstrap.sh user"
  said_again "$n" "codebase-memory-mcp $CBM_VERSION" "$(t_calls cbm-install | grep -c -- --skip-config)"
done

t_done
