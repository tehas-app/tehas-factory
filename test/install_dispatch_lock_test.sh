#!/usr/bin/env bash
# Tests for install.sh and the dispatcher's lock: a real run holds it from the
# first copy until the old files are removed, so no poll starts anything in
# between. And a store older than v1.4 wrote stops the run with the store's
# own line before anything is copied: there is no import of the files an older
# tehas kept any more. Nor is an update from 2.1 begun while a cycle or a
# planning turn of it runs.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# shellcheck source=test/install_lib.sh
. "$(dirname "$0")/install_lib.sh" || exit 1

real_store() { # <case name>: 0 when the store is there to run
  t_case "$1"
  t_store && return 0
  t_skip "$t_store_why"
  return 1
}

# An installed host, with its marker and its store.
installed() {
  fresh
  instance
  t_run "$install"
  t_eq "$t_rc" 0
}
# hold <lock file>: the lock held by a process of its own until unhold.
hold() {
  mkdir -p "${1%/*}"
  bash -c 'exec 8>"$1"; flock 8; exec sleep 60' _ "$1" &
  holder=$!
  for _ in $(seq 50); do flock -n "$1" true || break; sleep 0.1; done
}
unhold() {
  kill "$holder" 2>/dev/null
  wait "$holder" 2>/dev/null
}

t_case "a fresh host installs, gets the marker and gives the lock back"
fresh
instance
t_run "$install"
t_eq "$t_rc" 0
t_eq "$(t_calls store | cut -d' ' -f1 | tr '\n' ' ')" "init project-pin " # labels reads the pin of its write handle
t_eq "$(cat "$th/.tehas-home")" "tehas"
t_eq "$(flock -n "$th/state/dispatch.lock" true && echo free)" "free"

t_case "a second run asks the store for nothing but its database"
t_run "$install"
t_eq "$t_rc" 0
# The stand-in store makes no database, so the second run makes it again.
# The pin is read twice: once to name the project for the run, and once when
# the update carries the settings over, for the operator's site is asked under
# the pinned project (tehas-app/tehas-factory#5178).
t_eq "$(t_calls store | cut -d' ' -f1-2 | tr '\n' ' ')" "init --version project-pin --show project-pin --show init --version "

if real_store "a store older than v1.4 wrote stops the run before anything is copied"; then
  if ! command -v sqlite3 >/dev/null 2>&1; then
    # The gate needs no sqlite3; the store's own tests prove the refusal.
    t_skip "no sqlite3 to age the store with"
  else
    t_env STORE_BIN="$T_STORE"
    installed
    sqlite3 "$th/state/tehas.db" "PRAGMA user_version = 22; UPDATE meta SET value = '22' WHERE key = 'schema';"
    # A file each copy would put back, gone, and the store as it is now.
    rm -f "$th/bin/tehas"
    before=$(sha256sum "$th/state/tehas.db" "$th/libexec/store")
    t_run "$install"
    t_eq "$t_rc" 78
    t_contains "$t_out" "older than v1.4 wrote: update to a v1.4 release first, then to this one"
    t_contains "$t_out" "tehas: this release cannot migrate $th/state/tehas.db; nothing was installed"
    t_lacks "$t_out" "the store could not migrate"
    t_eq "$([ -e "$th/bin/tehas" ] || echo gone)" "gone"
    t_eq "$(sha256sum "$th/state/tehas.db" "$th/libexec/store")" "$before"
    t_eq "$(find "$th/state/backup" -type f 2>/dev/null | wc -l)" 0
    t_eq "$(flock -n "$th/state/dispatch.lock" true && echo free)" "free"
  fi
fi
t_env

t_case "a poll that holds the dispatcher's lock is waited for past the update lock's wait"
installed
bash -c 'exec 8>>"$1"; flock 8; exec sleep 2' _ "$th/state/dispatch.lock" &
poll=$!
for _ in $(seq 50); do flock -n "$th/state/dispatch.lock" true || break; sleep 0.1; done
t_run "${no_wait}'$install'"
wait "$poll" 2>/dev/null
t_eq "$t_rc" 0

t_case "TEHAS_DISPATCH_LOCK_WAIT bounds the wait for a poll"
hold "$th/state/dispatch.lock"
rm -f "$th/bin/tehas"
t_run "export TEHAS_DISPATCH_LOCK_WAIT=0; '$install'"
unhold
t_eq "$t_rc" 1
t_contains "$t_out" "tehas: a poll is running ($th/state/dispatch.lock still held after 0s); nothing was installed"
t_eq "$([ -e "$th/bin/tehas" ] || echo gone)" "gone"

if real_store "a held cycle lock with no old record refuses nothing"; then
  installed
  hold "$th/state/cycles/9.lock"
  t_run "$install"
  unhold
  t_eq "$t_rc" 0
fi

# The home as 2.1 leaves it: the gh shim, no adapter library, a token of a
# cycle. This release installs no shim, so the case puts 2.1's back.
installed_2_1() {
  installed
  mkdir -p "$th/shim" && printf '#!/bin/sh\n' >"$th/shim/gh"
  rm "$th/lib/adapter-app.sh"
  mkdir -p "$th/state/github-cycle"
  echo t >"$th/state/github-cycle/token"
}
home_sums() { host_files | LC_ALL=C sort | xargs sha256sum | sha256sum; }

while IFS='|' read -r lock line; do
  t_case "an update from 2.1 is refused while $lock is held, before the carry and the first copy"
  installed_2_1
  hold "$th/state/$lock"
  before=$(home_sums)
  t_run "$install"
  unhold
  t_eq "$t_rc" 78
  t_contains "$t_out" "tehas: $line; nothing was installed"
  t_eq "$(home_sums)" "$before"
  t_eq "$(flock -n "$th/state/dispatch.lock" true && echo free)" "free"
done <<'EOF'
cycles/9.lock|#9 still runs: tehas drain --wait 3600, then tehas update
plan-9.json.lock|the planning of #9 still runs: tehas drain, then tehas update once it ends
EOF

t_case "an update from 2.1 goes on over lock files that nobody holds"
installed_2_1
mkdir -p "$th/state/cycles"
touch "$th/state/cycles/9.lock" "$th/state/plan-9.json.lock"
t_run "$install"
t_eq "$t_rc" 0
t_eq "$([ -e "$th/state/github-cycle" ] || echo carried)" "carried"

t_case "an update from 2.1 is refused over a cycle lock it cannot open"
installed_2_1
mkdir -p "$th/state/cycles"
touch "$th/state/cycles/9.lock"
chmod 000 "$th/state/cycles/9.lock"
t_run "$install"
if [ "$(id -u)" = 0 ]; then
  t_eq "$t_rc" 0 # root opens it anyway
else
  t_eq "$t_rc" 78
  t_contains "$t_out" "nothing was installed"
fi

t_case "a held cycle lock refuses nothing in a home without the gh shim"
installed_2_1
rm "$th/shim/gh"
hold "$th/state/cycles/9.lock"
t_run "$install"
unhold
t_eq "$t_rc" 0

if real_store "a poll during the install finds the dispatcher's lock held"; then
  # The store this run installs reports, each time it is asked to migrate,
  # whether a poll could take the lock then.
  cat >"$T/store-watch" <<EOF
#!/usr/bin/env bash
if [ "\$1" = migrate ]; then
  if flock -n "\$TEHAS_HOME/state/dispatch.lock" true; then echo free; else echo held; fi >>"\$T/calls/poll"
fi
exec "$T_STORE" "\$@"
EOF
  chmod +x "$T/store-watch"
  t_env STORE_BIN="$T/store-watch"
  installed
  rm -f "$T/calls/poll"
  t_run "$install"
  t_eq "$t_rc" 0
  t_eq "$(t_calls poll | sort -u)" "held"
  t_eq "$(flock -n "$th/state/dispatch.lock" true && echo free)" "free"
fi
t_env

t_done
