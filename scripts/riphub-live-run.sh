#!/usr/bin/env bash
# The live-run script of the RipHub plan's measure 5: the sequence that
# proves, on the live host, that the factory runs on the code host plugin
# alone, and records what it served. One run walks the sequence in order;
# each step prints one status line, so the ledger can be read from the
# run's record afterwards.
#
#   scripts/riphub-live-run.sh [--ledger <file>] [--record <child-file>]
#       [--record <unit-file>] [--rehearse-withdrawal]
#       <release-tarball> <host-user> <working-root>
#
# The steps, in order: a clean install of the release under test (the
# install script of the tarball, as a fresh user), the setup wizard,
# sign-in, a full chain run, a factory made by an industry (an industry
# provisions a factory and reaches it over the gateway), an update, and an
# upgrade from the newest 2.1 tag. A step that cannot run today, because a
# feature is not in yet at the alpha stage, prints its name with a refusal
# reason and a nonzero step marker, never a silent pass. The last step
# names the rehearsal of withdrawing a plugin version
# (tehas-app/tehas-factory#4792): the alpha stage prints its plan and
# refuses; the rehearsal runs at the first beta whose pin moves, and again
# at rc.2, and only with --rehearse-withdrawal.
#
# The script writes inside the working root only: under tehas-live-run/,
# and into the ledger when --ledger names one. It contacts the code host
# only through the installed programs' own signed-in calls, never on its
# own. It is safe to run twice: each step redoes its own directory under
# the working root, and a day already in the ledger never moves, so a
# method's first served day is the first run that genuinely served it.
#
# What the steps need beyond the three arguments is prepared under the
# working root by the proof seat, and refused for when it is not there:
#   instance/          the instance directory the clean install points at
#   upgrade-21/tehas/  a tehas install of the newest 2.1 tag to upgrade from
#
# The status line, one per step:
#   live-run: step <n> <name> status=<served|refused> marker=<0|1> [day=<day>] [reason="<text>"]
# The run's record is tehas-live-run/status.tsv in the working root, one
# line per step: day, number, name, status, reason.
#
# The ledger (.tehas/riphub-live-ledger.tsv) is one row per port method a core calls, the
# methods of the site interface as the adapter host (api/adapter/adapter.wit) stands on this
# branch: a method name and the day it was first served live, empty until it has been. Only
# a good line of a run's record marks the day on its method's row; a step that served marks
# nothing under its own name. A method the record names that the ledger does not hold is
# left out, never appended: the rows are the gate's own, not the run's. The rows of the calls that only
# the industry makes live in .tehas/riphub-live-ledger-industry.tsv, dated by the industry's
# own proof run, never by this script.
#
# With --record the steps hold TEHAS_LIVE_CALLS with the record's path,
# the record off without it, and after each step the run reads that file
# and its turn .1, dating a method only from a good line. A named record
# may stand missing while the run goes; after the last step both named
# files must be there and readable, else the run refuses by name. --record may
# stand twice, the second the unit record of the adapter host's system
# unit, readable here by the person's care: the run LOOKS at its word
# and stops, exit 64 with the person's BEFORE and AFTER blocks apart; the
# unit must stand before the run, which sudo ./bootstrap.sh plugins does.
# The run is started by the host user: a start by any other stops at 64
# and names who must start it.
#
# Usage: scripts/riphub-live-run.sh <release-tarball> <host-user> <working-root>
# Exit: 0 when every step served, 1 when a step refused or a named record
# stands missing at the end, 64 bad usage, a bad argument or a foreign starter.
set -uo pipefail

usage() {
  echo "usage: scripts/riphub-live-run.sh [--ledger <file>] [--record <child-file>] [--record <unit-file>] [--rehearse-withdrawal] <release-tarball> <host-user> <working-root>" >&2
  exit 64
}

ledger=""
record="" ad_record=""
rehearse=0
pos=()
while [ "$#" -gt 0 ]; do
  case $1 in
    --ledger)
      [ "$#" -ge 2 ] || usage
      ledger=$2
      shift 2
      ;;
    --record)
      [ "$#" -ge 2 ] || usage
      if [ -z "$record" ]; then record=$2; elif [ -z "$ad_record" ]; then ad_record=$2; else usage; fi
      shift 2
      ;;
    --rehearse-withdrawal)
      rehearse=1
      shift
      ;;
    -*)
      echo "riphub-live-run: unknown flag: $1" >&2
      usage
      ;;
    *)
      pos+=("$1")
      shift
      ;;
  esac
done
[ "${#pos[@]}" = 3 ] || usage

tarball=${pos[0]}
host_user=${pos[1]}
root=${pos[2]}

[ -f "$tarball" ] || {
  echo "riphub-live-run: no release tarball at $tarball" >&2
  exit 64
}
tarball=$(cd "$(dirname "$tarball")" && pwd)/${tarball##*/}
id -u "$host_user" >/dev/null 2>&1 || {
  echo "riphub-live-run: no such host user: $host_user" >&2
  exit 64
}
[ "$(id -un)" = "$host_user" ] || {
  echo "riphub-live-run: the run must be started by the host user $host_user: start it as $host_user, not as $(id -un)" >&2
  exit 64
}
[ -d "$root" ] || {
  echo "riphub-live-run: no working root at $root" >&2
  exit 64
}
root=$(cd "$root" && pwd)
[ "$root" != / ] || {
  echo "riphub-live-run: the working root may not be /" >&2
  exit 64
}
# Anything already in the root must be this script's own: a second run
# redoes its steps, a foreign tree in the root is refused rather than used.
while IFS= read -r entry; do
  [ "$entry" = tehas-live-run ] || [ "$entry" = instance ] ||
    [ "$entry" = upgrade-21 ] || {
    echo "riphub-live-run: the working root $root is not empty (it holds $entry)" >&2
    exit 64
  }
done < <(find "$root" -mindepth 1 -maxdepth 1 -printf '%f\n')

work=$root/tehas-live-run
home=$work/home
tehas_home=$work/tehas
instance=$root/instance
upgrade_dir=$root/upgrade-21/tehas

if [ -n "$ledger" ]; then
  [ -f "$ledger" ] || {
    echo "riphub-live-run: no ledger at $ledger" >&2
    exit 64
  }
  [ "$(head -1 "$ledger")" = "$(printf 'method\tfirst_served_day')" ] || {
    echo "riphub-live-run: the ledger $ledger does not start with the header line" >&2
    exit 64
  }
fi

mkdir -p "$work" || exit 64
: >"$work/status.tsv"

day_now() { date -u +%F; }

overall=0
# report <n> <name> <served|refused> <reason>
# Prints the step's status line and appends it to the run's record. A
# served step prints its own day on the line and marks nothing else: only
# read_record dates a ledger row, from the method's own good line.
report() {
  local n=$1 name=$2 status=$3 reason=$4 marker=0 line day=
  read_record
  [ "$status" = refused ] && marker=1
  line="live-run: step $n $name status=$status marker=$marker"
  if [ "$status" = served ]; then
    day=$(day_now)
    line="$line day=$day"
  fi
  if [ -n "$reason" ]; then
    line="$line reason=\"$reason\""
  fi
  echo "$line"
  printf '%s\t%s\t%s\t%s\t%s\n' "$(day_now)" "$n" "$name" "$status" "$reason" >>"$work/status.tsv"
  if [ "$marker" = 1 ]; then
    overall=1
  fi
}

# mark_ledger <method> <day>: fill the day on the method's row. A method
# the ledger does not hold is left out: the script stamps rows the ledger
# holds and nothing else. A day already in stays: the ledger keeps the
# first day served. The rewrite works on a temporary file inside the
# working root; a failed rewrite leaves nothing behind and the method
# keeps its empty day, which fails the run rather than pretending.
mark_ledger() {
  local m=$1 day=$2
  [ -n "$ledger" ] || return 0
  grep -qF "$(printf '%s\t' "$m")" "$ledger" 2>/dev/null || return 0
  local tmp=$work/ledger.tmp.$$
  if awk -v m="$m" -v d="$day" -F'\t' -v OFS='\t' '$1 == m && $2 == "" { $2 = d } { print }' \
    "$ledger" >"$tmp"; then
    mv "$tmp" "$ledger"
  else
    rm -f "$tmp"
    echo "riphub-live-run: the ledger $ledger could not be rewritten: $m keeps its empty day" >&2
    overall=1
  fi
}

# Calls whose record says ok even when they failed, since they answer an empty text then: only a
# proof of what was seen on the page dates their rows, never a line of the record.
seen_rows="code-host.cite code-host.link tickets.link site.mark-name site.page"

# read_record: the files and their turns. The earliest good line of a method dates its row. A good
# line ended ok and sent a request; the calls that send none by nature need no request. Two calls
# have another name on the socket than in the ledger.
read_record() {
  [ -n "$record" ] || return 0
  local f row time day files=()
  for f in "$record" "$record.1" "$ad_record" "$ad_record.1"; do
    [ -r "$f" ] && files+=("$f")
  done
  [ "${#files[@]}" != 0 ] || return 0
  while IFS=$'\t' read -r row time; do
    day=$(date -u -d "@$time" +%F 2>/dev/null) || continue
    mark_ledger "$row" "$day"
  done < <(awk -F'\t' -v seen=" $seen_rows " '
    BEGIN { wire["site.read-names"] = "site.names-in"; wire["site.read-page"] = "site.page" }
    $5 != "ok" || $1 !~ /^[0-9]+$/ { next }
    { row = $2 "." $3; if (row in wire) row = wire[row] }
    index(seen, " " row " ") { next }
    $6 + 0 < 1 && $3 != "open" && row !~ /^site\.(configure-instance|realms|names-in)$/ { next }
    !(row in first) || $1 + 0 < first[row] { first[row] = $1 + 0 }
    END { for (row in first) printf "%s\t%d\n", row, first[row] }' "${files[@]}")
}

# undated: the rows that still have no day, by name, so that none stays empty without a word.
undated() {
  [ -n "$ledger" ] || return 0
  awk -F'\t' -v seen=" $seen_rows " 'NR > 1 && $1 != "" && $2 == "" {
    print "live-run: no day: " $1 (index(seen, " " $1 " ") ? " (wants a proof of what was seen on the page)" : "") }' "$ledger"
}

# unit_record_watch: the adapter host is a system unit of its own user,
# changeable only by the person who holds the host, so the run only
# LOOKS, without sudo; without the word it prints the person's commands.
unit_record_watch() {
  local unit env conf unit_user
  unit=$(systemctl list-units --type=service --all --plain --no-legend 'tehas-ad-*.service' 2>/dev/null | head -n1 | awk '{print $1}')
  [ -n "$unit" ] || { echo "riphub-live-run: the host holds no adapter host unit to ask" >&2; return 1; }
  env=$(systemctl show "$unit" -p Environment --value 2>/dev/null)
  case $env in *TEHAS_LIVE_CALLS=*) return 0 ;; esac
  unit_user=$(systemctl show "$unit" -p User --value 2>/dev/null)
  [ -n "$unit_user" ] || { echo "riphub-live-run: the unit $unit answers no User to ask: nothing printed" >&2; return 1; }
  conf=/etc/systemd/system/$unit.d/tehas-live-run-record.conf
  echo "riphub-live-run: the unit $unit carries no TEHAS_LIVE_CALLS: the person who holds the host runs these lines BEFORE this script, the record file made ready for the unit to write and this run to read:" >&2
  printf 'mkdir -p %s\ninstall -d -m 0750 -o %s -g %s %s\ninstall -m 0640 -o %s -g %s /dev/null %s\ncat > %s <<EOF\n[Service]\nEnvironment=TEHAS_LIVE_CALLS=%s\nReadWritePaths=%s\nEOF\nsystemctl daemon-reload\nsystemctl restart %s\n' "${conf%/*}" "$unit_user" "$(id -gn "$host_user" 2>/dev/null)" "${ad_record%/*}" "$unit_user" "$(id -gn "$host_user" 2>/dev/null)" "$ad_record" "$conf" "$ad_record" "${ad_record%/*}" "$unit" >&2
  echo "riphub-live-run: and these lines AFTER the run, which take the drop-in away alone and leave the record in place:" >&2
  printf 'rm -f %s\nsystemctl daemon-reload\nsystemctl restart %s\n' "$conf" "$unit" >&2
  return 1
}

# run_as <dir-as-home> <command...>: run one installed program as the host
# user, in a clean environment, with its files inside the working root.
run_as() {
  local as_home=$1
  shift
  local -a word=()
  [ -z "$record" ] || word=("TEHAS_LIVE_CALLS=$record")
  env -i HOME="$as_home" \
    PATH="$tehas_home/bin:/usr/local/bin:/usr/bin:/bin" \
    TEHAS_HOME="$tehas_home" "${word[@]}" "$@"
}

step1_clean_install() {
  local rel=$work/release inst component
  rm -rf "$rel" "$home" "$tehas_home"
  mkdir -p "$rel" "$home" || {
    report 1 clean_install refused "could not prepare $work"
    return
  }
  if ! tar -xf "$tarball" -C "$rel"; then
    report 1 clean_install refused "the release tarball does not unpack"
    return
  fi
  inst=$(find "$rel" -mindepth 1 -maxdepth 2 -name install.sh -print -quit)
  [ -n "$inst" ] || {
    report 1 clean_install refused "the tarball holds no install.sh"
    return
  }
  # Plugin only: the release carries the adapter's host and its component
  # (console/ops/src/update/host.rs); without them there is nothing that
  # could load a plugin.
  component=$(find "$rel" -mindepth 1 -path '*libexec/adapter/adapter.wasm' -print -quit)
  [ -n "$component" ] || {
    report 1 clean_install refused "the release under test carries no adapter component: a plugin-only install has nothing to load"
    return
  }
  [ -d "$instance" ] && [ -n "$(find "$instance" -mindepth 1 -maxdepth 1 -print -quit)" ] || {
    report 1 clean_install refused "no instance prepared at $instance: the proof seat puts one there first"
    return
  }
  if ! {
    mkdir -p "$home/.config/tehas" &&
      printf '%s\n' "$instance" >"$home/.config/tehas/instance-dir"
  }; then
    report 1 clean_install refused "could not point the fresh home at the instance"
    return
  fi
  if run_as "$home" bash "$inst"; then
    report 1 clean_install served ""
  else
    report 1 clean_install refused "the release's install.sh failed as $host_user"
  fi
}

if [ -n "$ad_record" ]; then unit_record_watch || exit 64; fi

served1=0
step1_clean_install && [ "$(awk -F'\t' '$2 == 1 && $4 == "served"' "$work/status.tsv" | wc -l)" != 0 ] && served1=1

step2_setup_wizard() {
  if [ "$served1" != 1 ]; then
    report 2 setup-wizard refused "step 1 did not serve: there is no install of the release to run the wizard against"
    return
  fi
  [ -x "$tehas_home/bin/tehas" ] || {
    report 2 setup-wizard refused "no tehas command at $tehas_home/bin/tehas after the clean install"
    return
  }
  # The wizard reads its prompts from the operator's tty; the proof seat
  # sits at it while this runs.
  if run_as "$home" "$tehas_home/bin/tehas" setup; then
    report 2 setup-wizard served ""
  else
    report 2 setup-wizard refused "tehas setup did not finish"
  fi
}

served2=0
step2_setup_wizard && [ "$(awk -F'\t' '$2 == 2 && $4 == "served"' "$work/status.tsv" | wc -l)" != 0 ] && served2=1

step3_sign_in() {
  if [ "$served2" != 1 ]; then
    report 3 sign-in refused "step 2 did not serve: the wizard did not sign anyone in"
    return
  fi
  # The installed program's own signed-in read of the product: this is the
  # script's only way to the code host, and it goes through the console.
  if run_as "$home" "$tehas_home/bin/tehas" check-product; then
    report 3 sign-in served ""
  else
    report 3 sign-in refused "the installed program could not read the product signed in (the credential port is not in yet at the alpha stage)"
  fi
}

served3=0
step3_sign_in && [ "$(awk -F'\t' '$2 == 3 && $4 == "served"' "$work/status.tsv" | wc -l)" != 0 ] && served3=1

step4_full_chain() {
  if [ "$served3" != 1 ]; then
    report 4 full-chain refused "step 3 did not serve: without a signed-in read there is no chain to run"
    return
  fi
  # The label and the merge belong to the proof seat's hands and to the
  # person who reviews the pull request. The step proves the chain's
  # reads serve through the plugin: the queue, the board and the change
  # the cycle opens, all through the installed programs. A method earns
  # its day from its own ok line in the run's record, so the write
  # methods keep their empty day until the day one of their calls
  # answers ok.
  if ! run_as "$home" "$tehas_home/bin/tehas" status --json >"$work/status.json"; then
    report 4 full-chain refused "the console reported no queue through the plugin"
    return
  fi
  report 4 full-chain served ""
}

step4_full_chain

step5_industry_factory() {
  # The factory the example instance runs on is reached by an industry
  # over the gateway; the industry's side of this is not in yet at the
  # alpha stage, so there is nothing here that could provision one.
  report 5 industry-factory refused "tehas-industry provisions no factory at the alpha stage: the industry reaches a factory over the gateway once its own RipHub has landed"
}

step5_industry_factory

step6_update() {
  if [ "$served1" != 1 ]; then
    report 6 update refused "step 1 did not serve: there is nothing installed to update"
    return
  fi
  if run_as "$home" "$tehas_home/bin/tehas" update; then
    # What an update reads of its own accord dates its own rows from
    # the record: the newest releases, their files, the public reads.
    report 6 update served ""
  else
    report 6 update refused "tehas update failed as $host_user"
  fi
}

served6=0
step6_update && [ "$(awk -F'\t' '$2 == 6 && $4 == "served"' "$work/status.tsv" | wc -l)" != 0 ] && served6=1

step7_upgrade_21() {
  if [ "$served6" != 1 ]; then
    report 7 upgrade-from-2.1 refused "step 6 did not serve: the update path is not proven yet"
    return
  fi
  [ -x "$upgrade_dir/bin/tehas" ] || {
    report 7 upgrade-from-2.1 refused "no install of the newest 2.1 tag at $upgrade_dir: the proof seat installs one there first"
    return
  }
  if run_as "$home" "$upgrade_dir/bin/tehas" update; then
    # The program of 2.1 keeps no record, so this step dates no row.
    report 7 upgrade-from-2.1 served ""
  else
    report 7 upgrade-from-2.1 refused "the 2.1 install could not update to the release under test"
  fi
}

step7_upgrade_21

# The rehearsal of withdrawing a plugin version (tehas-app/tehas-factory#4792):
# a later phase this script names but does not run at the alpha stage.
# Without the flag it refuses as gated; with it, at the alpha stage, it
# refuses because nothing may be withdrawn yet. Either way it prints the
# plan it rehearses.
step8_withdrawal_rehearsal() {
  local plan
  echo "live-run: step 8 plugin-withdrawal-rehearsal plan:"
  for plan in \
    "a host moves to a new plugin version by the update command" \
    "on the test host one byte of the installed component is changed, so the adapter is held and the update cannot read releases" \
    "the host is brought back by the documented recovery" \
    "an industry and one of its factories then move in the documented order"; do
    echo "live-run: step 8 plan: $plan"
    printf '%s\t%s\t%s\t%s\t%s\n' "$(day_now)" 8 plugin-withdrawal-rehearsal plan "$plan" >>"$work/status.tsv"
  done
  if [ "$rehearse" != 1 ]; then
    report 8 plugin-withdrawal-rehearsal refused "gated: pass --rehearse-withdrawal to rehearse the withdrawal of a plugin version"
    return
  fi
  report 8 plugin-withdrawal-rehearsal refused "the alpha stage withdraws no plugin version: the rehearsal runs at the first beta whose pin moves, and again at rc.2"
}

step8_withdrawal_rehearsal

read_record
for f in "$record" "$ad_record"; do
  [ -n "$f" ] || continue
  [ -r "$f" ] || { echo "riphub-live-run: the run refuses: the named record $f is not there to be read" >&2; overall=1; }
done

undated
refused=$(awk -F'\t' '$4 == "refused"' "$work/status.tsv" | wc -l)
echo "live-run: $refused step(s) refused of 8, record at $work/status.tsv"
exit "$overall"
