#!/usr/bin/env bash
# Tests for lib/github-app.sh and the bash around the app's token: the settings
# that name the app, tehas_github_app_env, the gh shim and env.sh. The token
# itself, tehasbot github-token, tehas github check and console ids record are
# tested in Rust (console/tests/github_app.rs).
# openssl and curl are stubs: no key is read, no network is asked.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

t_console || t_bad "no console: $t_console_why"
# The console the commands under test run.
T_ENV_ALWAYS=(TEHAS_CONSOLE="$T_CONSOLE" TEHAS_CONSOLE_CMD="$T_CONSOLE")

lib=". '$T_ROOT/lib/config.sh' && . '$T_ROOT/lib/github-app.sh' && tehas_load"
kept=$T/home/tehas/state/github/token
key=$T/home/.config/tehas/github-app.pem

# openssl: dgst signs with a fixed signature.
t_stub openssl 'case "$1" in dgst) cat >/dev/null; printf "signature" ;; esac'
# curl: the token exchange answers a token that runs out in an hour, unless
# CURL_FAILS. Its word has a counter on the end, so a case can tell two apart.
t_stub curl '[ -z "${CURL_FAILS:-}" ] || exit 22
case "$*" in
*access_tokens*) n=$(($(cat "$T/mints" 2>/dev/null || echo 0) + 1)); echo "$n" >"$T/mints"
  printf "{\"token\":\"ghs_fresh%s\",\"expires_at\":\"%s\"}" "$n" "$(date -u -d "+1 hour" +%FT%TZ)" ;;
*/repos/*/installation*) printf "{\"id\":174742089}" ;;
*/app) printf "{\"slug\":\"tehas-app-bot\"}" ;;
esac'

app=(TEHAS_REPO=acme/widget TEHAS_GITHUB_APP_ID=5452597)
reset() {
  rm -rf "$T"/calls/* "$T/home/tehas/state" "$T/home/.config" "$T/mints"
  mkdir -p "$T/home/.config/tehas"
  printf 'a key\n' >"$key"
  chmod 600 "$key"
  T_ENV=()
  T_APP_WORLD=0 t_instance "${app[@]}"
  mkdir -p "$T/home/tehas/state/github"
  printf 'acme 174742089\n' >"$T/home/tehas/state/github/installation"
  printf 'tehas-app-bot[bot]\n' >"$T/home/tehas/state/github/login"
}
keep() { # <seconds left> [a word for the token]: a kept token that runs out then
  local word=${2:-ghs_kept}
  mkdir -p "$T/home/tehas/state/github"
  printf '%s\n' "$word" >"$kept"
  echo $(($(date +%s) + $1)) >"$kept.expires"
}

t_case "the app ID loads, and the login comes from the kept file"
reset
mkdir -p "$T/home/tehas/state/github"
printf 'tehas-app-bot[bot]\n' >"$T/home/tehas/state/github/login"
t_run "$lib && echo \"\$TEHAS_GITHUB_APP_ID \$TEHAS_BOT_LOGIN \$TEHAS_MILLWRIGHT_LOGIN\""
t_eq "$t_rc" 0
t_eq "$t_out" "5452597 tehas-app-bot[bot] tehas-app-bot[bot]"

t_case "an ID that is not a number is refused"
for bad in "TEHAS_GITHUB_APP_ID=app" "TEHAS_GITHUB_APP_ID=0"; do
  t_instance TEHAS_REPO=acme/widget "$bad"
  t_run "$lib"
  t_eq "$t_rc" 78
  t_contains "$t_out" "${bad%%=*} is not valid"
done

# An installed home for the shim and env.sh: the real commands at their
# installed paths, gh a stub that says the token it was given.
installed() {
  local h=$T/home/tehas
  mkdir -p "$h/lib" "$h/libexec" "$h/bin" "$h/shim"
  cp "$T_ROOT/lib/config.sh" "$T_ROOT/lib/github-app.sh" "$T_ROOT/lib/paths.sh" "$h/lib/"
  cp "$T_ROOT/bin/tehasbot" "$h/bin/"
  ln -sf "$T_CONSOLE" "$h/libexec/console"
  cp "$T_ROOT/host/shim/gh" "$h/shim/gh"
  cp "$T_ROOT/host/env.sh" "$h/env.sh"
  printf '#!/usr/bin/env bash\necho "gh $* token=${GH_TOKEN:-none}"\n' >"$h/bin/gh"
  chmod +x "$h/bin/gh" "$h/shim/gh" "$h/bin/tehasbot"
}

t_case "tehas_github_app_env drops GH_TOKEN, puts the shim first and gives git the shim's helper"
reset
t_run "GH_TOKEN=ghp_user; $lib && tehas_github_app_env && tehas_github_app_env
  echo \"token=\${GH_TOKEN:-none}\"; echo \"\$PATH\" | tr : '\n' | grep -c -x \"\$TEHAS_HOME/shim\"; echo \"\${PATH%%:*}\"
  echo \"\$GIT_CONFIG_COUNT|\$GIT_CONFIG_KEY_0|\$GIT_CONFIG_VALUE_0|\$GIT_CONFIG_KEY_1|\$GIT_CONFIG_VALUE_1\""
t_eq "$t_rc" 0
t_eq "$t_out" "token=none
1
$T/home/tehas/shim
2|credential.https://github.com.helper||credential.https://github.com.helper|!$T/home/tehas/shim/gh auth git-credential"

t_case "the shim gives gh the app's token, and each call asks for one"
reset
installed
t_run "TEHAS_GITHUB_APP_ID=5452597 GH_TOKEN=ghp_user $T/home/tehas/shim/gh pr list --repo acme/widget"
t_eq "$t_rc" 0
t_contains "$t_out" "gh pr list --repo acme/widget token=ghs_fresh"
t_lacks "$t_out" "ghp_user"

t_case "the shim runs no gh when no token could be had"
reset
installed
T_ENV=(CURL_FAILS=1)
t_run "TEHAS_GITHUB_APP_ID=5452597 $T/home/tehas/shim/gh pr list"
t_eq "$t_rc" 1
t_lacks "$t_out" "gh pr list"

# records every call it makes, including the one that names the installation.
case_no_token() { # <app given: 1 for the host's, 0 for none>
  reset
  installed
  # The host's own state as tehas_load leaves it for the commands it runs: the
  # app's three names exported, no GH_TOKEN of a user left in the environment,
  # and a token kept with half an hour left. The kept one is ghs_poll and a
  # token the program makes is ghs_fresh<n>, so gh's own words say which path
  # the shim took, and the stub curl's calls say how often it asked. An
  # exchange is counted by its own path: the stub records every call it makes,
  # including the one that names the installation.
  T_ENV=(TEHAS_GITHUB_APP_ID=5452597 "TEHAS_BOT_LOGIN=tehas-app-bot[bot]")
  keep 3000 ghs_poll
}

t_case "given TEHAS_GH_TOKEN the shim exports it as GH_TOKEN and asks for no token"
case_no_token 1
t_run "TEHAS_GH_TOKEN=ghs_123456789 \"$T/home/tehas/shim/gh\" pr list --repo acme/widget"
t_eq "$t_rc" 0
t_contains "$t_out" "gh pr list --repo acme/widget token=ghs_123456789"
t_lacks "$t_out" "token=ghs_fresh"
t_eq "$(t_calls curl)" ""

t_case "without TEHAS_GH_TOKEN the shim still asks for a token at every call"
case_no_token 1
# TEHAS_GH_TOKEN is unset, as it is for a poll that took no token: a name the
# caller's own environment left would be read here as the poll's. GH_TOKEN is
# unset too, as tehas_github_app_env leaves it with an app named. Neither kept
# token is left standing between the two calls, so each of them makes its own.
t_run "unset TEHAS_GH_TOKEN GH_TOKEN
rm -f '$T/home/tehas/state/github/token' '$T/home/tehas/state/github/token.expires'
\"$T/home/tehas/shim/gh\" pr list --repo acme/widget
rm -f '$T/home/tehas/state/github/token' '$T/home/tehas/state/github/token.expires'
\"$T/home/tehas/shim/gh\" pr list --repo acme/widget"
t_eq "$t_rc" 0
t_eq "$t_out" "gh pr list --repo acme/widget token=ghs_fresh1
gh pr list --repo acme/widget token=ghs_fresh2"
# Two calls of the shim, and the token program made a token for each of them.
t_eq "$(t_calls curl | grep -c access_tokens)" 2

t_case "an empty TEHAS_GH_TOKEN asks for a token as the name being unset does"
case_no_token 1
t_run "unset GH_TOKEN
rm -f '$T/home/tehas/state/github/token' '$T/home/tehas/state/github/token.expires'
TEHAS_GH_TOKEN= \"$T/home/tehas/shim/gh\" pr list"
t_eq "$t_rc" 0
t_contains "$t_out" "gh pr list token=ghs_fresh1"
t_eq "$(t_calls curl | grep -c access_tokens)" 1

t_case "env.sh with an app: the shim is first, git asks it, and the user token is gone"
reset
installed
t_run "export GH_TOKEN=ghp_user; . $T/home/tehas/env.sh; command -v gh; echo \"token=\${GH_TOKEN:-none}\"; git config --get-all credential.https://github.com.helper | tail -n 1"
t_eq "$t_out" "$T/home/tehas/shim/gh
token=none
!$T/home/tehas/shim/gh auth git-credential"

t_case "read-only: the shim runs no write, says what it would have done and keeps the line; a read still runs"
reset
installed
T_APP_WORLD=0 t_instance "${app[@]}"
t_run "export TEHAS_READ_ONLY=1 TEHAS_HOME=$T/home/tehas TEHAS_GH_TOKEN=ghp_user
$T/home/tehas/shim/gh issue edit 7 --repo acme/widget --add-label tehas:running; echo rc=\$?
$T/home/tehas/shim/gh api -X POST repos/acme/widget/issues/7/comments -f body=hello; echo rc=\$?
$T/home/tehas/shim/gh release create improve --repo acme/lab --prerelease; echo rc=\$?
$T/home/tehas/shim/gh release upload improve cycle.log --repo acme/lab --clobber; echo rc=\$?
$T/home/tehas/shim/gh issue view 7 --repo acme/widget"
t_eq "$t_rc" 0
# A call no write is known by is refused too: only the reads run (#608).
t_eq "$t_out" "read-only: would gh issue edit acme/widget#7
rc=0
read-only: would gh api POST acme/widget#7
rc=0
read-only: would gh release create acme/lab
rc=0
read-only: would gh release upload acme/lab
rc=0
gh issue view 7 --repo acme/widget token=ghp_user"
t_contains "$(cat "$T/home/tehas/state/read-only.log")" "read-only: would gh issue edit acme/widget#7"
t_eq "$(grep -c 'read-only: would' "$T/home/tehas/state/read-only.log")" 4
# The write log counts what reached GitHub, and nothing did.
t_eq "$(cat "$T/home/tehas/state/github-writes.log" 2>/dev/null)" ""

t_case "read-only with no console: the shim runs nothing, not even a read"
reset
installed
rm -f "$T/home/tehas/libexec/console"
t_run "TEHAS_READ_ONLY=1 GH_TOKEN=ghp_user $T/home/tehas/shim/gh issue view 7"
t_eq "$t_rc" 1
t_contains "$t_out" "TEHAS_READ_ONLY=1 and no tehas-gh at"
t_lacks "$t_out" "gh issue view 7 token"

t_case "env.sh on a read-only instance puts the shim first, once"
reset
installed
T_APP_WORLD=0 t_instance "${app[@]}" TEHAS_READ_ONLY=1
t_run ". $T/home/tehas/env.sh; . $T/home/tehas/env.sh; command -v gh; echo \"\$PATH\" | tr : '\\n' | grep -c -x \"$T/home/tehas/shim\""
t_eq "$t_out" "$T/home/tehas/shim/gh
1"

t_done
