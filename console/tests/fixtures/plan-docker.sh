# shellcheck shell=bash
# The docker stub of the plan suites, console/tests/plan.rs and
# plan_turns.rs: it answers `info` and
# `--capabilities` from the case's files, records each call under calls/,
# and plays the container of a planning turn. @GIT@ is replaced by the
# program its owner names (tehas_core::testing::GIT_BIN). It is a fixture, not a
# command: no shebang, so the shell check skips it. The git-argv count
# never covered console/tests/fixtures either way.
if [ "$1" = info ]; then cat "$T/docker.info"; exit; fi
case " $* " in *" --capabilities "*) cat "$T/caps.json" 2>/dev/null; exit ;; esac
# The containers there are: the names in fx/left. fx/left.mute gives no answer, and
# fx/left.stays keeps them. A container's folder is that of the turn of #7, or fx/left.of.
case $1 in ps | inspect | rm) printf '%s\n' "GH_TOKEN=${GH_TOKEN:-none}" >>"$T/calls/docker.env" ;; esac
case $1 in
  ps) [ ! -e "$T/fx/left.mute" ] || exit 1
    cat "$T/fx/left" 2>/dev/null
    exit 0 ;;
  inspect)
    echo "id-of-${!#}"
    cat "$T/fx/left.of" 2>/dev/null || echo "$T/home/tehas/work/widget-plan-7"
    exit 0 ;;
  rm)
    [ ! -e "$T/home/tehas/work/widget-plan-7/at-work" ] || : >"$T/calls/tree.at-rm"
    [ -e "$T/fx/left.stays" ] || rm -f "$T/fx/left"
    exit 0 ;;
esac
n=0
[ -e "$T/docker.n" ] && n=$(<"$T/docker.n")
n=$((n + 1))
printf "%s\n" "$n" >"$T/docker.n"
printf "%s\n" "$@" >"$T/calls/docker.args.$n"
# What every docker client of the console is given of the host's token: the
# law wants none of it, in the question, the probe and the turn alike
# (tehas-app/tehas-factory#5087).
printf '%s\n' "GH_TOKEN=${GH_TOKEN:-none}" >>"$T/calls/docker.env"
# The start's question to the image about its credential helper: fx/helper.absent
# makes the image answer that it lacks the file (tehas-app/tehas-factory#5087).
case " $* " in
  *"-x /usr/local/bin/tehas-git-credential "*)
    [ ! -e "$T/fx/helper.absent" ] || exit 3
    exit 0 ;;
  # What gh is in the image: the answer in fx/image.gh, no switch without one.
  *" -c [ -x /opt/tehas/forge/cli-switch "*) exit "$(cat "$T/fx/image.gh" 2>/dev/null || echo 3)" ;;
esac
case " $* " in
  *" stop "*) : >"$T/calls/stopped" ;;
  *" /opt/pi-rukas/bin/pi-rukas-headless plan "*)
  ws=$T/home/tehas/work/widget-plan-7
  cat "$ws/.tehas/brief.md" >"$T/calls/brief.seen" 2>/dev/null
  cat "$ws/.tehas/answer.md" >"$T/calls/answer.seen" 2>/dev/null
  cat "$ws.layout/plan-template.md" >"$T/calls/template.seen" 2>/dev/null
  cat "$ws.layout/original.md" >"$T/calls/original.seen" 2>/dev/null
  cat "$ws/.tehas/plan-template.md" >"$T/calls/tracked-template.seen" 2>/dev/null
  cat "$ws/.tehas/original.md" >"$T/calls/tracked-original.seen" 2>/dev/null
  @GIT@ -C "$ws" status --porcelain >"$T/calls/tree.status" 2>&1
  cp "$ws/.git/info/exclude" "$T/calls/exclude.seen" 2>/dev/null
  mkdir -p "$ws/.tehas/definition" && echo "{}" >"$ws/.tehas/definition/app.json"
  @GIT@ -C "$ws" status --porcelain -uall >"$T/calls/tree.status.definition" 2>&1
  @GIT@ -C "$ws" rev-parse HEAD >"$T/calls/head.seen" 2>&1
  cat "$ws.images/manifest.json" >"$T/calls/manifest.seen" 2>/dev/null
  (cd "$ws/.git/pi-plan-sessions" 2>/dev/null && find . -type f | LC_ALL=C sort) >"$T/calls/sessions.given"
  cat "$ws/.git/pi-plan-sessions/abc-123/session.json" >"$T/calls/sessions.first" 2>/dev/null
  # shellcheck source=/dev/null
  [ ! -e "$T/fx/keeps" ] || . "$T/fx/keeps"
  # shellcheck source=/dev/null
  [ ! -e "$T/fx/live" ] || . "$T/fx/live"
  cat "$T/fx/doc.json" 2>/dev/null
  exit "$(cat "$T/fx/doc.rc" 2>/dev/null || echo 11)" ;;
  *" image inspect "*) cat "$T/image.label" 2>/dev/null ;;
esac
