#!/bin/sh
# What the case `the_real_versions_run_no_hook_that_the_settings_name` runs in a
# container. EVENTS holds the events.
#   plant          a repository at /r whose settings hold a hook for each event
#   each <word>..  asks for each event by name, then commits, checks out and
#                  fetches, git given these words; prints the events that ran
case $1 in
  plant)
    git init -q /r && cd /r && git config user.name t && git config user.email t@example.org || exit 9
    n=0
    for event in $EVENTS; do
      n=$((n + 1))
      git config "hook.own $n=a.b.event" "$event" || exit 9
      git config "hook.own $n=a.b.command" "echo $event >>/r/ran; cat >/dev/null; true #" || exit 9
    done
    # Keys of the settings that are named as an event is.
    git config hook.pre-push.command true && git config hook.pre-commit.parallel true
    ;;
  each)
    shift
    cd /r && rm -f ran || exit 9
    for event in $EVENTS; do git "$@" hook run --ignore-missing "$event" </dev/null >/dev/null 2>&1; done
    echo a >>a
    git "$@" add a && git "$@" commit -qm a && git "$@" checkout -q -B other || exit 9
    git "$@" fetch -q . HEAD || exit 9
    [ ! -e ran ] || sort -u ran
    ;;
esac
