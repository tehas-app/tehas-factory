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

t_case "the shim runs no gh when no token could be had"
reset
installed
T_ENV=(CURL_FAILS=1)
t_run "TEHAS_GITHUB_APP_ID=5452597 $T/home/tehas/shim/gh pr list"
t_eq "$t_rc" 1
t_lacks "$t_out" "gh pr list"

t_case "env.sh with an app: the shim is first, git asks it, and the user token is gone"
reset
installed
t_run "export GH_TOKEN=ghp_user; . $T/home/tehas/env.sh; command -v gh; echo \"token=\${GH_TOKEN:-none}\"; git config --get-all credential.https://github.com.helper | tail -n 1"
t_eq "$t_out" "$T/home/tehas/shim/gh
token=none
!$T/home/tehas/shim/gh auth git-credential"

t_case "read-only with no console: the shim runs nothing, not even a read"
reset
installed
rm -f "$T/home/tehas/libexec/console"
t_run "TEHAS_READ_ONLY=1 GH_TOKEN=ghp_user $T/home/tehas/shim/gh issue view 7"
t_eq "$t_rc" 1
t_contains "$t_out" "TEHAS_READ_ONLY=1 and no console"
t_lacks "$t_out" "gh issue view 7 token"

t_case "env.sh on a read-only instance puts the shim first, once"
reset
installed
T_APP_WORLD=0 t_instance "${app[@]}" TEHAS_READ_ONLY=1
t_run ". $T/home/tehas/env.sh; . $T/home/tehas/env.sh; command -v gh; echo \"\$PATH\" | tr : '\\n' | grep -c -x \"$T/home/tehas/shim\""
t_eq "$t_out" "$T/home/tehas/shim/gh
1"

t_done
