#!/usr/bin/env bash
# Tests for libexec/setup, the first setup of an instance: what it asks
# GitHub and the model endpoint, the files it writes and their modes, that a
# second run changes nothing, that it never overwrites a setting without
# --force, and that no token, key or code is ever on a command line. The
# factory acts as a GitHub App, given (--app-id, --app-key-file) or made
# (--new-app). A scratch platform tree stands in for the install: its
# install.sh, the host's tehas and check-product record that they ran.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

plat=$T/plat
mkdir -p "$plat/libexec" "$plat/host"
cp "$T_ROOT/libexec/setup" "$plat/libexec/setup"
t_console || t_bad "no console: $t_console_why"
cp "$T_CONSOLE" "$plat/libexec/console"
cp -R "$T_ROOT/lib" "$plat/lib"
setup="$plat/libexec/setup"
cfg=$T/home/.config/tehas
build=$T/home/tehas/sandbox/build.sh

# The platform's own steps, each recording its run.
printf '#!/usr/bin/env bash\necho install.sh $* >>"$T/calls/steps"\n' >"$plat/install.sh"
mkdir -p "$T/home/tehas/bin"
printf '#!/usr/bin/env bash\necho $* >>"$T/calls/steps"\n' >"$T/home/tehas/bin/tehas"
# The token command of the rig: the asker runs it with a cleared
# environment, so the record's path is baked in at write time. It answers
# every row ask with one line of a token; the check says nothing. It looks
# for itself (tehas-app/tehas-factory#5240): it answers only where
# instance.env names the app, under its name of 2.1 too, and a key file
# stands before the labels ask for the token, and ends 78 else.
printf '#!/usr/bin/env bash\necho "$*" >>"%s/calls/tehasbot"\ncase "$*" in *--check) exit 0 ;; esac\ngrep -q "^TEHAS_[A-Z]*_APP_ID=" "%s/instance.env" 2>/dev/null && ls "%s"/*-app.pem >/dev/null 2>&1 || exit 78\necho ghs_rig_token\n' "$T" "$cfg" "$cfg" >"$T/home/tehas/bin/tehasbot"
mkdir -p "$(dirname "$build")"
printf '#!/usr/bin/env bash\necho build $* >>"$T/calls/steps"\n' >"$build"
# The credential helper install.sh carries: the road asks for it first.
printf '#!/usr/bin/env bash\necho helper\n' >"$T/home/tehas/sandbox/tehas-git-credential"
chmod +x "$plat/install.sh" "$T/home/tehas/bin/tehas" "$T/home/tehas/bin/tehasbot" \
  "$build" "$T/home/tehas/sandbox/tehas-git-credential"

printf 'ghp_secret_token\n' >"$T/token"
printf 'sk_model_key\n' >"$T/model-key"
printf 'an app key\n' >"$T/app.pem"

# The home as a finished install leaves it: its env.sh says the first install
# is done, so a run of setup does not run install.sh before the clone.
mkdir -p "$T/home/tehas"
: >"$T/home/tehas/env.sh"

# The key of git's credential helper for github.com, the one
# console/cycle/tests/work_caps.rs pins on a container's git. A change to its
# spelling fails there or here, not on a host.
HK=credential.https://github.com.helper

# gh: the app's bot has the ID 9191, a new issue is number 7. The product
# clone is no longer its: an answer of the clone line would be a gh asked to
# clone, and the stub answers nothing else.
stub_gh() {
  t_stub gh 'case "$*" in
  "api users/"*"[bot] --jq .id") echo 9191 ;;
  *) exit 1 ;;
esac'
}

# git: the clone of the product through the one host function is answered by
# making the checkout, and its line must carry the factory's helper and its
# origin (a case reads both from t_calls git). The read of the origin that
# the one host function guards answers the address the remote names itself,
# as the Rust rig of setup.rs answers it by TEHAS_GIT_ORIGINS: the harness
# rides an insteadOf to reach its local origin, and the guard must see the
# address the fetch is written for, not that rewrite. Every other call runs
# the host's git, so a fetch of a local origin is really fetched, rewrite
# and all.
GIT_REAL=$(command -v git)
stub_git() {
  t_stub git "$(printf '%s' 'case "$*" in
*" clone -q https://github.com/"*) mkdir -p "${@: -1}/.git" ;;
*" remote get-url "*) tree=.; if [ "$1" = -C ]; then tree=$2; fi
  exec "@GIT@" -C "$tree" config --get "remote.${@: -1}.url" ;;
*) exec "@GIT@" "$@" ;;
esac' | sed -e "s|@GIT@|$GIT_REAL|g")"
}

# curl: the endpoint's model list (MODELS, space separated). What it was given
# on stdin is kept: the model's key goes there and not on the line, and so do
# the app's JWT and the URL of a manifest's conversion. For the app: GET /app
# answers APP_ANSWER, by default the slug tehas-app; a minted token has the
# permissions PERMS, by default write on all three that setup needs; the app is
# installed on APP_REPOS (acme/widget acme/other), holding write on the same
# three, which the check of the App reads, else GitHub answers 404.
# The owner question and the conversion no longer call curl: the child's
# credential port answers them from the world file (tehas-app/
# tehas-factory#5240).
stub_curl() {
  t_stub curl 'in=$(cat)
case "$*" in
*access_tokens) printf "%s\n" "$in" >>"$T/calls/app-auth"; f=${APP_REPOS:-acme/widget acme/other}; f=${f%% *}; case "$*" in *repositories*) a=",\"repository_selection\":\"selected\",\"repositories\":[{\"id\":123456,\"full_name\":\"$f\"}]";; *) a= ;; esac; printf "{\"token\":\"ghs_minted\",\"expires_at\":\"2099-01-01T00:00:00Z\",\"permissions\":%s%s}\n" "${PERMS:-{\"contents\":\"write\",\"issues\":\"write\",\"pull_requests\":\"write\"\}}" "$a"; exit 0 ;;
*/app/installations) printf "%s\n" "$in" >>"$T/calls/app-auth"; printf "%s\n" "${INSTALLS:-[{\"id\":88\}]}"; exit 0 ;;
*/repos/*/installation)
  printf "%s\n" "$in" >>"$T/calls/app-auth"
  all="$*"; repo=${all##*/repos/}; repo=${repo%/installation}
  for r in ${APP_REPOS:-acme/widget acme/other}; do
    [ "$r" != "$repo" ] || { echo "{\"id\":88,\"permissions\":{\"contents\":\"write\",\"issues\":\"write\",\"pull_requests\":\"write\"}}"; exit 0; }
  done
  echo "curl: (22) The requested URL returned error: 404" >&2; exit 22 ;;
*/app) printf "%s\n" "$in" >>"$T/calls/app-auth"; printf "%s\n" "${APP_ANSWER:-{\"slug\":\"tehas-app\"\}}"; exit 0 ;;
*/installation/repositories*) printf "{\"repositories\":[{\"id\":123456,\"full_name\":\"acme/widget\"}]}\n"; exit 0 ;; # the id setup records (#3437)
esac
printf "%s\n" "$in" >"$T/curl-stdin"
printf "{\"data\":["
sep=""
for m in ${MODELS:-m1}; do printf "%s{\"id\":\"%s\"}" "$sep" "$m"; sep=,; done
printf "]}\n"'
}
stub_all() {
  rm -rf "$T/calls" && mkdir -p "$T/calls"
  stub_gh
  stub_curl
  stub_git
  t_stub systemctl
  t_stub openssl 'case "$1" in dgst) cat >/dev/null; printf signature ;; esac'
}
fresh() {
  rm -rf "$cfg" "$T/home/.gitconfig" "$T/home/tehas/repos" "$T/home/tehas/state"
  # The real store beside its database, as install.sh leaves them (#3437).
  t_store_home "$T/home/tehas"
  stub_all
}

args=(--repo acme/widget --labelers "alice bob" --app-id 77 --app-key-file "$T/app.pem" --endpoint http://gb1:8086/v1)
# Every run of setup reads the host's git config as the host has it: t_run
# starts from an empty environment and carries over only what T_ENV names, so
# git's environment-level config - the scope that outranks every file - is not
# there unless a case puts those entries in T_ENV itself. One entry per value,
# quoted, because t_run hands T_ENV to env as separate words.
run_setup() { t_run "$setup $(printf '%q ' "$@") </dev/null"; }
# run_setup_given <stdin line> [options]: what the owner pastes back.
run_setup_given() {
  local line=$1
  shift
  t_run "printf '%s\\n' $(printf '%q' "$line") | $setup $(printf '%q ' "$@")"
}
# The page in the one data link a run printed.
linked_page() { grep -o 'data:text/html;base64,[A-Za-z0-9+/=]*' <<<"$t_out" | head -n 1 | sed 's/^data:text\/html;base64,//' | base64 -d; }

# The setup asks the adapter child for the App's facts, the group question
# and the manifest's conversion since tehas-app/tehas-factory#5240: the
# platform's libexec gets the program and the fake the laws of adapter-api
# serve with answers over the project's folder, the road plant_adapter of
# test/serve_lib.sh plants for the install's home.
# shellcheck source=test/serve_lib.sh
. "$(dirname "$0")/serve_lib.sh" || exit 1
WORLD=$T/world.json
# world_write [no-made]: the groups, the App's bot with its id and owner, the
# answer of a made app; with no-made the made answer stands nowhere and
# the port refuses the conversion as GitHub refuses a spent code.
world_write() {
  # The made login is the slug bare: the App's bot suffix comes with the
  # account read, as it did when the conversion rode curl.
  local made=
  [ "${1:-}" = no-made ] || made=',"made_id":"9","made_login":"widget-factory","made_key":"-----BEGIN RSA PRIVATE KEY-----\nk\n-----END RSA PRIVATE KEY-----","made_client_id":"ci_client_1","made_client_secret":"cs_secret"'
  printf '{"cred":{"groups":["acme"],"app_id":"9191","app_login":"tehas-app[bot]","app_on":["acme"]%s}}\n' "$made" >"$WORLD"
}
# plant_child <dir>: the child planter of one libexec. On the child start
# it records the arguments it was started with (the check says no code
# and no key stands among them), stands a served fake of the world under
# a fresh directory, says ready as child.rs reads it, and holds the
# caller's pipe; the fake appends each credential call's method word.
plant_child() {
  [ -n "${T_SERVE_BIN:-}" ] || t_bad "serve-fake did not build offline: $(tail -n 1 "$T/serve-build.log" 2>/dev/null)"
  cat >"$1/tehas-adapter" <<EOF
#!/bin/sh
PATH=/usr/bin:/bin
for a in "\$@"; do printf '%s\\n' "\$a" >>"$T/calls/child"; done
[ "\$1" = --child ] || { echo "plant: not the child start" >&2; exit 64; }
sock=
forw=
prev=
for a in "\$@"; do
  [ "\$prev" = --socket ] && sock=\$a
  [ "\$prev" = --for ] && forw=\$a
  prev=\$a
done
owner=\${forw%%/*}
name=\${forw#*/}
if [ -z "\$sock" ] || [ -z "\$owner" ] || [ -z "\$name" ] || [ "\$owner" = "\$forw" ]; then
  echo "plant: --child asks no socket or --for names no owner/name (\$forw)" >&2
  exit 64
fi
d=\$(mktemp -d "$T_SOCK/child-XXXXXX")
s="\$d/\$owner/\$name"  # the caller reads the child's sockets under the project's two steps
mkdir -p "\$s"
chmod 700 "\$d/\$owner" "\$s"
mkfifo "\$d/in"
TEHAS_TEST_SERVE_CRED_FILE="$T/calls/cred" $T_SERVE_BIN "$WORLD" "\$s" <"\$d/in" 2>>"$T/serve-child.log" &
sf=\$!
exec 3<>"\$d/in"
for w in \$(seq 200); do [ -e "\$s/ready" ] && break; kill -0 "\$sf" 2>/dev/null || { echo "plant: the served fake died before binding, its words were: \$(cat "$T/serve-child.log" 2>/dev/null | tail -n 3)" >&2; exit 78; }; sleep 0.05; done
[ -e "\$s/ready" ] || { echo "plant: the served fake wrote no ready line, its words were: \$(cat "$T/serve-child.log" 2>/dev/null)" >&2; exit 78; }
echo "ready \$d"
cat >/dev/null
exec 3>&-
wait \$sf
EOF
  chmod +x "$1/tehas-adapter"
}
world_write
plant_child "$plat/libexec"

# The five files of the account that a plugins run of bootstrap.sh writes
# for it: the four callers' drop ins and the person's own socket file.
# While one of them is missing the setup says the root step and starts no
# dispatcher, so the rig plants them as standing, as the host whose root
# step has gone has them; the case of the fresh install takes them away
# (tehas-app/tehas-factory#5605).
plug_home=$T/home/.config/systemd/user
plugins_files() {
  local u
  for u in tehas-dispatch.service tehas-cycle@.service tehas-mcp.service tehas-plugin-gate.service; do
    mkdir -p "$plug_home/$u.d"
    printf '# Written by bootstrap.sh for the instance aaaaaaaa (%s). Run it again to change this file: an edit here is lost.\n[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=%s\n' \
      "$T/inst" "$T/sock" >"$plug_home/$u.d/tehas-adapter.conf"
  done
  mkdir -p "$cfg" "$T/sock"
  printf '# Written by bootstrap.sh for the instance aaaaaaaa (%s). Run bootstrap.sh again to change this file: an edit here is lost.\nTEHAS_ADAPTER_SOCK_DIR=%s\n' \
    "$T/inst" "$T/sock" >"$cfg/adapter-sock.env"
}

t_case "a first run with an app writes the settings, the model list and the app's key, and starts the factory"
fresh
# The files of a host whose root step has gone: they stand through the
# runs that follow, so those see the dispatcher they know.
plugins_files
run_setup "${args[@]}"
t_eq "$t_rc" 0
t_eq "$(grep -v -e '^#' -e '^$' "$cfg/instance.env")" 'TEHAS_REPO=acme/widget
TEHAS_ALLOWED_LABELERS="alice bob"
PI_ENSEMBLE_SUBAGENT_PROVIDER=main
PI_ENSEMBLE_SUBAGENT_MODEL=m1
TEHAS_ADAPTER_APP_ID=77'
t_eq "$(jq -cS . "$cfg/models.json")" '{"providers":{"main":{"api":"openai-completions","apiKey":"unused","baseUrl":"http://gb1:8086/v1","models":[{"id":"m1"}]}}}'
t_eq "$(cat "$cfg/adapter-app.pem") $(stat -c %a "$cfg/adapter-app.pem")" "an app key 600"
t_eq "$(stat -c %a "$cfg/instance.env")" 600
t_eq "$([ -e "$cfg/env" ] && echo written)" ""
t_eq "$(stat -c %a "$cfg")" 700
t_eq "$(cat "$T/home/tehas/state/github/login")" "tehas-app[bot]"
t_eq "$(git config -f "$T/home/.gitconfig" user.name)" "tehas-app[bot]"
t_eq "$(git config -f "$T/home/.gitconfig" user.email)" "9191+tehas-app[bot]@users.noreply.github.com"
t_eq "$([ -d "$T/home/tehas/repos/widget/.git" ] && echo cloned)" cloned
t_eq "$(t_calls steps)" "install.sh
labels
build --if-moved"
# The clone asks the read row, then the App check runs: the row's answer,
# not an in-process mint, signs the clone.
t_eq "$(t_calls tehasbot)" "adapter-token --read
adapter-token --check"
t_contains "$(t_calls systemctl)" "--user enable --now tehas-dispatch.timer tehas-dispatch.path"
t_contains "$t_out" "the app tehas-app is installed on acme/widget and may write to it"
t_contains "$t_out" "bin/tehas is not installed, so the product's gates were not run"
t_contains "$t_out" "http://127.0.0.1:8080/"
t_contains "$(t_calls curl)" "https://api.github.com/repos/acme/widget/installation"
t_contains "$(t_calls curl)" '--data {"repositories":["widget"]} -H Accept: application/vnd.github+json https://api.github.com/app/installations/88/access_tokens'
t_contains "$(t_calls git)" "credential.helper=!$T/home/tehas/sandbox/tehas-git-credential https://github.com clone -q https://github.com/acme/widget.git $T/home/tehas/repos/widget"
t_eq "$(t_calls app-auth | grep -c 'Authorization: Bearer ')" "$(t_calls app-auth | grep -c .)"

t_case "no token or key is on any command line, and the obsolete app settings are not written"
t_lacks "$(cat "$T"/calls/*)" "ghs_minted"
t_lacks "$(t_calls curl)" "Authorization"
t_lacks "$(cat "$cfg/instance.env")" "TEHAS_GITHUB_APP_INSTALLATION"
t_lacks "$(cat "$cfg/instance.env")" "TEHAS_BOT_LOGIN"

t_case "a second run changes nothing and makes no issue"
before=$(cd "$cfg" && sha256sum instance.env models.json adapter-app.pem; git config -f "$T/home/.gitconfig" -l)
stub_all
run_setup "${args[@]}"
t_eq "$t_rc $(cd "$cfg" && sha256sum instance.env models.json adapter-app.pem; git config -f "$T/home/.gitconfig" -l)" "0 $before"
t_lacks "$(t_calls gh)" "issue create"
t_contains "$(t_calls steps)" "build --if-moved"

t_case "the settings and the app already there fill what the command line leaves out"
stub_all
run_setup --endpoint http://gb1:8086/v1
t_eq "$t_rc $(cd "$cfg" && sha256sum instance.env models.json adapter-app.pem; git config -f "$T/home/.gitconfig" -l)" "0 $before"

t_case "an assignee with no adapter program standing is 78 before the clone, with no gh of the person's asked"
stub_all
cp "$cfg/instance.env" "$T/instance.env.kept"
echo TEHAS_ASSIGNEE=alice >>"$cfg/instance.env"
# A checkout of the real kind: the platform's libexec carries no adapter
# program. Setup looks once, before its first call of the child (the
# App check, the group question, the made app, the assignee and the
# labels), and ends 78 with the advice, before anything is written,
# cloned or asked of GitHub (tehas-app/tehas-factory#5240).
mv "$plat/libexec/tehas-adapter" "$T/tehas-adapter.kept"
run_setup --endpoint http://gb1:8086/v1
mv "$T/tehas-adapter.kept" "$plat/libexec/tehas-adapter"
t_eq "$t_rc" 78
t_contains "$t_out" "no adapter host stands for this instance"
t_contains "$t_out" "install tehas from a release package"
t_lacks "$(t_calls steps)" "install.sh"
t_lacks "$(t_calls git)" "clone"
t_eq "$(t_calls gh)$(t_calls app-auth)" ""
mv "$T/instance.env.kept" "$cfg/instance.env"

t_case "a different setting is refused with 78 and nothing changes, until --force"
stub_all
run_setup --repo acme/widget --labelers "carol" --endpoint http://gb1:8086/v1
t_eq "$t_rc" 78
t_contains "$t_out" "TEHAS_ALLOWED_LABELERS"
t_contains "$t_out" "--force"
t_eq "$(cd "$cfg" && sha256sum instance.env models.json adapter-app.pem; git config -f "$T/home/.gitconfig" -l)" "$before"
t_eq "$(t_calls gh)$(t_calls curl)" ""
run_setup --repo acme/widget --labelers "carol" --endpoint http://gb1:8086/v1 --force --no-build
t_eq "$t_rc $(grep '^TEHAS_ALLOWED_LABELERS=' "$cfg/instance.env")" '0 TEHAS_ALLOWED_LABELERS="carol"'
t_eq "$(grep -c '^TEHAS_ALLOWED_LABELERS=' "$cfg/instance.env")" 1

t_case "options setup no longer takes are unknown, 64, named, before any call"
fresh
run_setup "${args[@]}" --token-file "$T/token"
t_eq "$t_rc" 64
t_contains "$t_out" "--token-file is no longer used: the factory acts as the adapter's app. Run tehas setup --new-app or give --app-id and --app-key-file."
run_setup "${args[@]}" --app-installation 88 --no-build
t_eq "$t_rc" 64
t_contains "$t_out" "--app-installation is no longer used"
run_setup --repo acme/widget --labellers alice --app-id 77 --app-key-file "$T/app.pem" --endpoint http://gb1:8086/v1
t_eq "$t_rc" 64
t_contains "$t_out" "--labellers is now --labelers, spelled as TEHAS_ALLOWED_LABELERS"
t_contains "$t_out" "usage: tehas setup"
t_eq "$(t_calls gh)$(t_calls curl)" ""
t_eq "$([ -e "$cfg/instance.env" ] && echo written)" ""

t_case "a missing setting with nothing to ask on is 78, before any call"
fresh
run_setup --repo acme/widget --app-id 77 --app-key-file "$T/app.pem" --endpoint http://gb1:8086/v1
t_eq "$t_rc" 78
t_contains "$t_out" "--labelers"
t_eq "$([ -e "$cfg/instance.env" ] && echo written)" ""
t_eq "$(t_calls gh)$(t_calls curl)" ""

t_case "a malformed repository or endpoint is 78, before any call"
fresh
run_setup --repo "acme widget" --labelers alice --app-id 77 --app-key-file "$T/app.pem" --endpoint http://gb1:8086/v1
t_eq "$t_rc" 78
t_contains "$t_out" "owner/name"
run_setup --repo acme/widget --labelers alice --app-id 77 --app-key-file "$T/app.pem" --endpoint gb1:8086
t_eq "$t_rc" 78
t_contains "$t_out" "http"
t_eq "$(t_calls gh)$(t_calls curl)" ""

t_case "no app at all is 78 naming both ways, before any call"
fresh
run_setup --repo acme/widget --labelers alice --endpoint http://gb1:8086/v1
t_eq "$t_rc" 78
t_contains "$t_out" "give --new-app to make one, or --app-id <id> --app-key-file <key>"
t_eq "$(t_calls gh)$(t_calls curl)" ""
t_eq "$([ -e "$cfg" ] && echo written)" ""

t_case "several models and no --model is 78 naming them; --model picks one; one not offered is 1"
fresh
T_ENV=(MODELS="m1 m2")
run_setup "${args[@]}"
t_eq "$t_rc" 78
t_contains "$t_out" "m1 m2"
t_eq "$([ -e "$cfg/instance.env" ] && echo written)" ""
run_setup "${args[@]}" --model m2 --no-build
t_eq "$t_rc $(grep '^PI_ENSEMBLE_SUBAGENT_MODEL=' "$cfg/instance.env")" "0 PI_ENSEMBLE_SUBAGENT_MODEL=m2"
fresh
run_setup "${args[@]}" --model m3
t_eq "$t_rc" 1
t_contains "$t_out" "does not offer m3"
T_ENV=()

t_case "a model key goes in env, models.json names it, and curl gets it on stdin"
fresh
run_setup "${args[@]}" --model-key-file "$T/model-key" --no-build
t_eq "$t_rc $(grep '^TEHAS_MODEL_KEY_MAIN=' "$cfg/env")" "0 TEHAS_MODEL_KEY_MAIN=sk_model_key"
t_eq "$(jq -r .providers.main.apiKey "$cfg/models.json")" '$TEHAS_MODEL_KEY_MAIN'
t_contains "$(cat "$T/curl-stdin")" "Authorization: Bearer sk_model_key"
t_lacks "$(cat "$T"/calls/*)" "sk_model_key"
t_lacks "$(cat "$cfg/models.json" "$cfg/instance.env")" "sk_model_key"

t_case "a model key in env that a shell would expand is 78, and the line names the key, not the value"
fresh
mkdir -p "$cfg"
# shellcheck disable=SC2016  # the line is written as the operator wrote it
printf '%s\n' 'TEHAS_MODEL_KEY_MAIN=$(cat /run/secret-key)' >"$cfg/env"
run_setup "${args[@]}" --no-build
t_eq "$t_rc" 78
t_contains "$t_out" "TEHAS_MODEL_KEY_MAIN holds a \$ or a backtick: the file is read, not run as shell"
t_lacks "$t_out" "secret-key"
t_eq "$(t_calls gh)$(t_calls curl)" ""

t_case "a value setup reuses from instance.env that a shell would expand is 78, before any call"
fresh
mkdir -p "$cfg"
# shellcheck disable=SC2016  # the line is written as the operator wrote it
printf '%s\n' 'PI_ENSEMBLE_SUBAGENT_MODEL="$MODEL"' >"$cfg/instance.env"
run_setup "${args[@]}" --no-build
t_eq "$t_rc" 78
t_contains "$t_out" "PI_ENSEMBLE_SUBAGENT_MODEL holds a \$ or a backtick: the file is read, not run as shell"
t_eq "$(t_calls gh)$(t_calls curl)" ""

t_case "a git identity that is there is kept"
fresh
git config -f "$T/home/.gitconfig" user.name "Someone"
git config -f "$T/home/.gitconfig" user.email "someone@example.org"
run_setup "${args[@]}" --no-build
t_eq "$t_rc $(git config -f "$T/home/.gitconfig" user.name)" "0 Someone"
t_contains "$t_out" "kept"

# The factory's git carries its helper on the line of the call it starts
# (tehas-app/tehas-factory#5560): nothing is written to git's files, and gh
# is never asked to make a clone or write a helper.
t_case "the clone carries the factory's own helper, and nothing is written to git's files"
fresh
run_setup "${args[@]}" --no-build
t_eq "$t_rc" 0
t_contains "$(t_calls git)" "credential.helper=!$T/home/tehas/sandbox/tehas-git-credential https://github.com"
t_lacks "$(t_calls gh)" "repo clone"
t_lacks "$(t_calls gh)" "auth setup-git"
t_eq "$(git config -f "$T/home/.gitconfig" --get-all "$HK")" ""

t_case "the product's gates run in the sandbox when check-product is there; --no-build skips both"
fresh
mkdir -p "$plat/bin"
printf '#!/usr/bin/env bash\necho $* >>"$T/calls/steps"\n' >"$plat/bin/tehas"
chmod +x "$plat/bin/tehas"
run_setup "${args[@]}"
t_eq "$t_rc" 0
t_contains "$(t_calls steps)" "check-product --sandbox"
fresh
run_setup "${args[@]}" --no-build
t_lacks "$(t_calls steps)" "build"
t_lacks "$(t_calls steps)" "check-product"
rm -f "$plat/bin/tehas"

t_case "the follow-ups install.sh left owed are run and taken off the record; --no-build leaves the image's"
fresh
# As install.sh records them when a unit file, the instance's sandbox.Dockerfile
# and the labels changed. The timer runs, so its step restarts it.
printf '#!/usr/bin/env bash\necho install.sh $* >>"$T/calls/steps"\nmkdir -p "$T/home/tehas/state"\nprintf "units tehas-dispatch.timer\\nsandbox\\nlabels\\n" >"$T/home/tehas/state/update-pending"\n' >"$plat/install.sh"
t_stub systemctl '[ "$2" != is-active ] || echo active'
run_setup "${args[@]}"
t_eq "$t_rc $(t_calls steps | tail -n 1)" "0 build"
t_lacks "$(t_calls steps)" "build --if-moved"
t_contains "$(t_calls systemctl)" "--user restart tehas-dispatch.timer"
t_eq "$([ -e "$T/home/tehas/state/update-pending" ] && echo there)" ""
fresh
t_stub systemctl '[ "$2" != is-active ] || echo inactive'
run_setup "${args[@]}" --no-build
t_eq "$t_rc" 0
t_lacks "$(t_calls systemctl)" "restart"
t_eq "$(cat "$T/home/tehas/state/update-pending")" "sandbox"
printf '#!/usr/bin/env bash\necho install.sh $* >>"$T/calls/steps"\n' >"$plat/install.sh"
rm -f "$T/home/tehas/state/update-pending"

t_case "a product check that failed stops setup with 1, not its own 3"
fresh
printf '#!/usr/bin/env bash\necho $* >>"$T/calls/steps"\n[ "$1" != check-product ] || exit 3\n' >"$plat/bin/tehas"
chmod +x "$plat/bin/tehas"
run_setup "${args[@]}"
t_eq "$t_rc" 1
t_contains "$t_out" "tehas check-product --sandbox failed (exit 3)"
rm -f "$plat/bin/tehas"

# A checkout setup finds, as tehas state unpack leaves it: a real clone of a
# bare origin whose URL ends in the repository, one commit behind. The gates
# record the commit they were given.
g() { git -c user.name=t -c user.email=t@example.com "$@"; }
behind_origin() {
  rm -rf "$T/src" "$T/origin" && mkdir -p "$T/src" "$T/home/tehas/repos"
  g -C "$T/src" init -q --initial-branch=main && echo a >"$T/src/a"
  g -C "$T/src" add -A && g -C "$T/src" commit -qm one
  g clone -q --bare "$T/src" "$T/origin/acme/widget.git"
  g clone -q "$T/origin/acme/widget.git" "$T/home/tehas/repos/widget"
  g -C "$work" remote set-url origin https://github.com/acme/widget.git
  g -C "$work" config "url.$T/origin/acme/widget.git/.insteadOf" https://github.com/acme/widget.git
  echo b >"$T/src/a" && g -C "$T/src" commit -qam two
  g -C "$T/src" push -q "$T/origin/acme/widget.git" main
}
work=$T/home/tehas/repos/widget
mkdir -p "$plat/bin"
printf '#!/usr/bin/env bash\necho $* $(git -C "$T/home/tehas/repos/widget" rev-parse HEAD origin/HEAD) >>"$T/calls/steps"\n' >"$plat/bin/tehas"
chmod +x "$plat/bin/tehas"

t_case "a checkout behind origin is fast-forwarded before the gates, which run on the new head"
fresh
behind_origin
from=$(git -C "$work" rev-parse HEAD)
to=$(git -C "$T/src" rev-parse HEAD)
run_setup "${args[@]}"
t_eq "$t_rc $(git -C "$work" rev-parse HEAD)" "0 $to"
t_contains "$t_out" "tehas setup: fast-forwarded the product checkout $work ${from:0:12} -> ${to:0:12}"
t_eq "$(grep check-product "$T/calls/steps")" "check-product --sandbox $to $to"
t_lacks "$(t_calls git)" "clone -q"
# The fetch of origin goes through the one host function too: helper and
# origin on the line, no token on it.
t_contains "$(t_calls git)" "credential.helper=!$T/home/tehas/sandbox/tehas-git-credential https://github.com fetch --quiet --prune origin"
t_lacks "$(t_calls git)" "ghs_"

t_case "a second setup on a current checkout changes nothing and makes no commit"
stub_all
refs=$(git -C "$work" for-each-ref; git -C "$work" rev-list --count --all; git -C "$work" status --porcelain)
run_setup "${args[@]}"
t_eq "$t_rc" 0
t_contains "$t_out" "tehas setup: the product checkout $work is up to date at ${to:0:12}"
t_eq "$(git -C "$work" for-each-ref; git -C "$work" rev-list --count --all; git -C "$work" status --porcelain)" "$refs"

t_case "a checkout with commits of its own is left as it is and named, and setup goes on with status 0"
fresh
behind_origin
g -C "$work" commit -q --allow-empty -m local
to=$(git -C "$T/src" rev-parse HEAD)
mine=$(git -C "$work" rev-parse HEAD)
run_setup "${args[@]}"
t_eq "$t_rc $(git -C "$work" rev-parse HEAD)" "0 $mine"
t_contains "$t_out" "tehas setup: no fast-forward of the product checkout $work (it cannot fast-forward to origin/main at ${to:0:12}"
t_contains "$t_out" "the checkout was left as it is"
t_contains "$(t_calls steps)" "check-product --sandbox"

t_case "--no-build fast-forwards the checkout too, and runs no gates"
fresh
behind_origin
to=$(git -C "$T/src" rev-parse HEAD)
run_setup "${args[@]}" --no-build
t_eq "$t_rc $(git -C "$work" rev-parse HEAD)" "0 $to"
t_lacks "$(t_calls steps)" "check-product"
rm -rf "$T/src" "$T/origin"
rm -f "$plat/bin/tehas"

t_case "--control-issue is accepted and ignored: still no issue is made"
fresh
run_setup "${args[@]}" --control-issue 3 --no-build
t_eq "$t_rc" 0
t_contains "$t_out" "--control-issue is ignored: setup makes no control issue"
t_lacks "$(t_calls gh)" "issue create"
t_lacks "$(cat "$cfg/instance.env")" "TEHAS_CONTROL_ISSUE"

app_args=("${args[@]}")

t_case "an answer for GET /app with no slug writes nothing, exit 1"
fresh
T_ENV=("APP_ANSWER={}")
run_setup "${app_args[@]}" --no-build
T_ENV=()
t_eq "$t_rc" 1
t_contains "$t_out" "the code host's answer for app 77 held no slug"
t_contains "$t_out" "nothing was written"
t_eq "$([ -e "$cfg/instance.env" ] && echo written)" ""

t_case "a first app run installs before it clones, because the helper the line names is the install's"
fresh
rm "$T/home/tehas/env.sh"
printf '#!/usr/bin/env bash\necho install.sh $* >>"$T/calls/steps"\n: >"$T/home/tehas/env.sh"\n' >"$plat/install.sh"
run_setup "${app_args[@]}" --no-build
t_eq "$t_rc $(grep -c '^install.sh' "$T/calls/steps")" "0 2"
t_contains "$(t_calls git)" "clone -q https://github.com/acme/widget.git"
printf '#!/usr/bin/env bash\necho install.sh $* >>"$T/calls/steps"\n' >"$plat/install.sh"
chmod +x "$plat/install.sh"

t_case "a run past the first install runs install.sh once, after the clone, and asks for no shim"
fresh
run_setup "${app_args[@]}" --no-build
t_eq "$t_rc $(grep -c '^install.sh' "$T/calls/steps")" "0 1"
t_eq "$([ -e "$T/home/tehas/shim" ] && echo shim)" ""

t_case "another app key is refused with 78 until --force, which replaces the key and drops the old token"
printf 'another key\n' >"$T/app2.pem"
stub_all
mkdir -p "$T/home/tehas/state/github" "$T/home/tehas/state/adapter-read" "$T/home/tehas/state/adapter-lend" "$T/home/tehas/state/adapter-release"
echo ghs_old | tee "$T/home/tehas/state/adapter-lend/token" "$T/home/tehas/state/adapter-read/token" "$T/home/tehas/state/adapter-release/token" >"$T/home/tehas/state/github/token"
run_setup "${app_args[@]}" --app-key-file "$T/app2.pem" --no-build
t_eq "$t_rc" 78
t_contains "$t_out" "adapter-app.pem"
t_eq "$(cat "$cfg/adapter-app.pem")" "an app key"
t_eq "$(t_calls gh)$(t_calls curl)" ""
run_setup "${app_args[@]}" --app-key-file "$T/app2.pem" --no-build --force
t_eq "$t_rc $(cat "$cfg/adapter-app.pem") $(stat -c %a "$cfg/adapter-app.pem")" "0 another key 600"
t_eq "$(ls "$T"/home/tehas/state/github/token "$T"/home/tehas/state/adapter-lend/token "$T"/home/tehas/state/adapter-read/token "$T"/home/tehas/state/adapter-release/token 2>/dev/null)" ""

t_case "another app ID is refused with 78 until --force, which forgets what was kept for the old app"
stub_all
printf 'acme 11\n' | tee "$T/home/tehas/state/adapter-release/installation" >"$T/home/tehas/state/github/installation"
printf 'old-app[bot]\n' >"$T/home/tehas/state/github/login"
run_setup "${app_args[@]}" --app-id 78 --app-key-file "$T/app2.pem" --no-build
t_eq "$t_rc" 78
t_contains "$t_out" "TEHAS_ADAPTER_APP_ID"
run_setup "${app_args[@]}" --app-id 78 --app-key-file "$T/app2.pem" --no-build --force
t_eq "$t_rc $(grep '^TEHAS_ADAPTER_APP_ID=' "$cfg/instance.env")" "0 TEHAS_ADAPTER_APP_ID=78"
t_eq "$(cat "$T/home/tehas/state/github/login")" "tehas-app[bot]"
t_eq "$(ls "$T"/home/tehas/state/github{,-release}/installation 2>/dev/null)" ""

t_case "a run on a home as 2.1 left it finds the app and its key, and renames nothing"
sed -i 's/^TEHAS_ADAPTER_APP_ID/TEHAS_GITHUB_APP_ID/' "$cfg/instance.env" && mv "$cfg/adapter-app.pem" "$cfg/github-app.pem" && before=$(sha256sum "$cfg"/*) && run_setup --no-build
t_eq "$t_rc $(sha256sum "$cfg"/*)" "0 $before"

t_case "a key path with a ~ and a comment is the file the load reads: the advice works as typed, and a key there keeps its mode"
echo 'TEHAS_GITHUB_APP_KEY=~/named.pem # ours' >>"$cfg/instance.env" && run_setup --no-build
t_contains "$t_rc $t_out" "its key is not at $T/home/named.pem: give --app-id 78 --app-key-file <key>"
run_setup --no-build --app-id 78 --app-key-file "$T/app2.pem"
t_eq "$t_rc $(cat "$T/home/named.pem") $(stat -c %a "$T/home/named.pem")" "0 another key 600"
chmod 640 "$T/home/named.pem" && before=$(sha256sum "$cfg"/*) && run_setup --no-build
t_eq "$t_rc $(stat -c %a "$T/home/named.pem") $(grep -c 'TEHAS_GITHUB_APP_KEY' <<<"$t_out") $(sha256sum "$cfg"/*)" "0 640 1 $before"

t_case "an app not installed on the repository stops with 1, names it and the link, and writes nothing"
fresh
# The store's database is the harness's, laid by fresh: the run adds nothing.
before=$(ls -A "$T/home/tehas/state" 2>/dev/null)
T_ENV=(APP_REPOS=acme/other)
run_setup "${app_args[@]}" --no-build
T_ENV=()
t_eq "$t_rc" 1
t_contains "$t_out" "the adapter's app is not installed on acme/widget; install it at https://github.com/apps/tehas-app/installations/new"
t_contains "$t_out" "nothing was written"
t_eq "$([ -e "$cfg" ] && echo written)" ""
t_eq "$(ls -A "$T/home/tehas/state" 2>/dev/null)" "$before"
t_eq "$(TEHAS_HOME="$T/home/tehas" "$T/home/tehas/libexec/store" project-pin --show | jq -r .id)" "null" # the run recorded no id
t_lacks "$(t_calls gh)" "issue create"

t_case "a repository the releases come from has to be public or carry the app; of the factory's own it says nothing"
for named in Acme/Widget acme/reviews; do
  fresh
  mkdir -p "$cfg" && printf 'TEHAS_RELEASE_REPO=%s\n' "$named" >"$cfg/instance.env"
  run_setup "${app_args[@]}" --no-build
  t_eq "$t_rc:$(grep -o "TEHAS_RELEASE_REPO names .*" <<<"$t_out")" "0:$([ "$named" = Acme/Widget ] ||
    echo "TEHAS_RELEASE_REPO names acme/reviews: its releases are read without an account unless the app is installed on it, so it has to be public, or private with the app on it; behind an industry it has to be public")"
done

t_case "an installation without write on contents, issues or pull requests stops with 1 and writes nothing"
for p in contents issues pull_requests; do
  fresh
  T_ENV=("PERMS=$(jq -cn --arg p "$p" '{contents: "write", issues: "write", pull_requests: "write"} | .[$p] = "read"')")
  run_setup "${app_args[@]}" --no-build
  T_ENV=()
  t_eq "$t_rc" 1
  t_contains "$t_out" "may not write $p"
  t_eq "$([ -e "$cfg" ] && echo written)" ""
done

t_case "half of the app options, or a made app and a given one, is 64 before any call"
fresh
for part in "--app-id 77" "--app-key-file $T/app.pem" "--new-app --app-id 77 --app-key-file $T/app.pem" "--app-name x" "--app-owner acme"; do
  # shellcheck disable=SC2086  # the options are split on purpose
  run_setup --repo acme/widget --labelers alice --endpoint http://gb1:8086/v1 $part
  t_eq "$t_rc" 64
done
t_eq "$(t_calls gh)$(t_calls curl)" ""
t_eq "$([ -e "$cfg" ] && echo written)" ""

new_args=(--repo acme/widget --labelers "alice bob" --new-app --endpoint http://gb1:8086/v1 --no-build)
manifest_app='{"slug":"widget-factory"}'

t_case "--new-app makes the app from the pasted code and writes its key and ID together"
fresh
T_ENV=("APP_ANSWER=$manifest_app")
run_setup_given abc123 "${new_args[@]}"
T_ENV=()
t_eq "$t_rc $(head -n 1 "$cfg/adapter-app.pem")" "0 -----BEGIN RSA PRIVATE KEY-----"
t_eq "$(stat -c %a "$cfg/adapter-app.pem")" 600
t_eq "$(grep '^TEHAS_ADAPTER_APP_ID=' "$cfg/instance.env")" "TEHAS_ADAPTER_APP_ID=9"
t_eq "$(grep -c '^TEHAS_ADAPTER_APP_ID=' "$cfg/instance.env")" 1
t_eq "$(cat "$T/home/tehas/state/github/login")" "widget-factory[bot]"
t_eq "$(git config -f "$T/home/.gitconfig" user.email)" "9191+widget-factory[bot]@users.noreply.github.com"
t_contains "$t_out" "made the adapter's app widget-factory: TEHAS_ADAPTER_APP_ID=9 written to"
t_contains "$t_out" "Install the app on acme: https://github.com/apps/widget-factory/installations/new"
t_contains "$t_out" "new-app.html on this host is the same page. Copy it to the machine your browser runs on"
t_eq "$([ -e "$cfg/new-app.html" ] && echo kept)" ""
t_eq "$(t_calls tehasbot)" "adapter-token --read
adapter-token --check"

t_case "the link posts the manifest to the organisation's new-app form, and names the app after the repository"
page=$(linked_page)
t_contains "$page" 'method="post"'
t_contains "$page" 'action="https://github.com/organizations/acme/settings/apps/new?state='
t_contains "$page" 'submit()'
manifest=$(sed -n 's/.*name="manifest" value="\([^"]*\)".*/\1/p' <<<"$page" | sed -e 's/&quot;/"/g' -e 's/&amp;/\&/g')
t_eq "$(jq -c '[.name, .url, .redirect_url, .hook_attributes.active, .default_events, (.default_permissions | keys)]' <<<"$manifest")" '["widget-factory","https://github.com/acme","https://github.com/acme",false,[],["actions","checks","contents","issues","metadata","pull_requests","statuses"]]'
state=$(sed -n 's/.*?state=\([0-9a-f]*\)".*/\1/p' <<<"$page")
t_eq "$([ "${#state}" -ge 32 ] && echo long)" long

t_case "the code goes to the child's port on standard input only, and no key or secret is printed"
t_lacks "$(t_calls child)" "abc123"
t_lacks "$(t_calls child)" "BEGIN"
t_lacks "$t_out" "BEGIN"
t_lacks "$t_out" "cs_secret"
t_lacks "$t_out" "wh_secret"
t_lacks "$(cat "$cfg/instance.env" "$cfg/models.json")" "secret"

t_case "a second --new-app finds the app the instance names and only checks it"
stub_all
T_ENV=("APP_ANSWER=$manifest_app")
run_setup "${new_args[@]}"
T_ENV=()
t_eq "$t_rc" 0
t_contains "$t_out" "instance.env names the app 9 and its key is at $cfg/adapter-app.pem: it is checked, no new app is made"
t_lacks "$t_out" "made the adapter's app"
t_lacks "$(t_calls cred)" "app-made"  # the port was asked no made app
t_lacks "$t_out" "data:text/html"

t_case "a key with no app ID in instance.env refuses --new-app and points to --app-id"
fresh
mkdir -p "$cfg"
printf 'a key\n' >"$cfg/adapter-app.pem"
run_setup "${new_args[@]}"
t_eq "$t_rc" 78
t_contains "$t_out" "give --app-id <id> --app-key-file $cfg/adapter-app.pem; --new-app does not make a second app"
t_eq "$(t_calls curl)" ""

t_case "an app ID whose key is gone refuses --new-app"
fresh && mkdir -p "$cfg"
printf 'TEHAS_ADAPTER_APP_ID=9\n' >"$cfg/instance.env"
run_setup "${new_args[@]}"
t_eq "$t_rc" 78
t_contains "$t_out" "instance.env names the app 9, and its key is not at $cfg/adapter-app.pem"
t_eq "$(t_calls curl)" ""

t_case "whatever line gives the key's path, a given key lies where the load reads it, and no app is made whose key would lie elsewhere"
echo "TEHAS_ADAPTER_APP_KEY=$T/home/far.pem" >"$T/home/other.env"
for line in "export\tTEHAS_ADAPTER_APP_KEY=$T/home/far.pem" "export X=1 TEHAS_ADAPTER_APP_KEY=$T/home/far.pem" "X=1; TEHAS_ADAPTER_APP_KEY=$T/home/far.pem" ". $T/home/other.env"; do
  fresh && mkdir -p "$cfg" && rm -f "$T/home/far.pem" && echo rig >"$cfg/rig-app.pem"  # the rig's token command wants a key there
  printf '%b\n' "$line" >"$cfg/instance.env" && run_setup_given abc123 "${new_args[@]}"
  t_eq "$t_rc $(t_calls cred) $(grep -c "at $T/home/far.pem, and no file is there.*no app was made" <<<"$t_out")" "78  1"
  run_setup "${args[@]}" --no-build
  t_eq "$t_rc $(grep -c "the app's key installed at $T/home/far.pem" <<<"$t_out")" "0 1"
  t_run "eval \"\$('$plat/libexec/console' settings load 1000)\" && cat \"\$TEHAS_ADAPTER_APP_KEY\""
  t_eq "$t_out" "an app key"
done

t_case "an address with another state, or none, is refused and no app is made"
for pasted in "https://github.com/acme?code=abc123&state=0123456789abcdef0123456789abcdef" "https://github.com/acme?code=abc123" "abc 123"; do
  fresh
  run_setup_given "$pasted" "${new_args[@]}"
  t_eq "$t_rc" 78
  t_contains "$t_out" "no app was made, run tehas setup --new-app again"
  t_lacks "$(t_calls cred)" "app-made"  # a foreign state never spends the code
  t_eq "$([ -e "$cfg/adapter-app.pem" ] && echo written)" ""
done

t_case "a code GitHub does not take is exit 1, says a code works once, and writes no key or ID"
fresh
world_write no-made  # the port holds no made answer: the code is refused
run_setup_given abc123 "${new_args[@]}"
world_write
t_eq "$t_rc" 1
t_contains "$t_out" "a code lasts one hour and works once"
t_eq "$(t_calls cred | grep -c '^app-made$')" 1  # the port was asked, once, and refused
t_eq "$([ -e "$cfg/adapter-app.pem" ] && echo written)" ""
t_lacks "$(cat "$cfg/instance.env" 2>/dev/null)" "TEHAS_ADAPTER_APP_ID"

t_case "a user's app posts to the user's form, with the name given"
fresh
T_ENV=("APP_ANSWER=$manifest_app")  # the world names no alice: the group question answers a person
run_setup_given abc123 "${new_args[@]}" --app-owner alice --app-name "Widget bot"
T_ENV=()
t_eq "$t_rc" 0
page=$(linked_page)
t_contains "$page" 'action="https://github.com/settings/apps/new?state='
t_contains "$page" '&quot;name&quot;:&quot;Widget bot&quot;'
t_contains "$page" '&quot;url&quot;:&quot;https://github.com/alice&quot;'

t_case "the page is never written through a link, and the run goes on with the data link"
fresh
mkdir -p "$cfg"
echo kept >"$T/elsewhere"
ln -s "$T/elsewhere" "$cfg/new-app.html"
T_ENV=("APP_ANSWER=$manifest_app")
run_setup_given abc123 "${new_args[@]}"
T_ENV=()
t_eq "$t_rc $(cat "$T/elsewhere")" "0 kept"
t_contains "$t_out" "could not write $cfg/new-app.html"
t_lacks "$t_out" "on this host is the same page"

t_case "a link where the key would go stops --new-app before a code is asked for"
fresh
mkdir -p "$cfg"
ln -s "$T/nowhere.pem" "$cfg/adapter-app.pem"
run_setup_given abc123 "${new_args[@]}"
t_eq "$t_rc" 78
t_contains "$t_out" "the new app's key cannot go to $cfg/adapter-app.pem"
t_lacks "$t_out" "data:text/html"
t_lacks "$(t_calls cred)" "app-made"  # a key that cannot be written spends no code
t_eq "$([ -e "$T/nowhere.pem" ] && echo written)" ""

t_case "--new-app with the model key on standard input is 78: the code comes there"
fresh
run_setup "${new_args[@]}" --model-key-file -
t_eq "$t_rc" 78
t_contains "$t_out" "--new-app reads the code on standard input"

t_case "a step that fails stops the run with its status"
fresh
printf '#!/usr/bin/env bash\nexit 78\n' >"$plat/install.sh"
run_setup "${args[@]}" --no-build
t_eq "$t_rc" 78
t_contains "$t_out" "install.sh"
t_eq "$(t_calls systemctl)" ""
printf '#!/usr/bin/env bash\necho install.sh $* >>"$T/calls/steps"\n' >"$plat/install.sh"

t_case "an unknown option is 64"
run_setup --bogus
t_eq "$t_rc" 64

t_case "no console beside the command and no checkout to build it is 78, before any call"
fresh
mv "$plat/libexec/console" "$T/console-aside"
run_setup "${args[@]}"
mv "$T/console-aside" "$plat/libexec/console"
t_eq "$t_rc" 78
t_contains "$t_out" "run install.sh"
t_eq "$(t_calls gh)$(t_calls curl)" ""
t_eq "$([ -e "$cfg" ] && echo written)" ""

t_case "a checkout's first setup loads with the console it built, and install.sh is not given that console"
fresh
tree=$T/checkout
mkdir -p "$tree/libexec" "$tree/console"
cp "$T_ROOT/libexec/setup" "$tree/libexec/setup"
plant_child "$tree/libexec"
cp -R "$T_ROOT/lib" "$tree/lib"
: >"$tree/console/Cargo.toml"
printf '#!/usr/bin/env bash\necho "install.sh hook=${TEHAS_SETTINGS_CMD:-none}" >>"$T/calls/steps"\n' >"$tree/install.sh"
chmod +x "$tree/install.sh"
t_stub cargo 'mkdir -p "$CARGO_TARGET_DIR/release" && cp "$T/plat/libexec/console" "$CARGO_TARGET_DIR/release/console"'
t_run "unset TEHAS_SETTINGS_CMD; $tree/libexec/setup $(printf '%q ' "${args[@]}") --no-build </dev/null"
t_eq "$t_rc" 0
t_lacks "$t_out" "no console at"
t_eq "$(t_calls steps)" "install.sh hook=none
labels"

t_case "a checkout's first setup with an app loads with the console it built too"
fresh
rm -f "$T/target/release/console"
t_run "unset TEHAS_SETTINGS_CMD; $tree/libexec/setup $(printf '%q ' "${app_args[@]}") --no-build </dev/null"
t_eq "$t_rc" 0
t_lacks "$t_out" "no console at"
t_eq "$(t_calls steps)" "install.sh hook=none
labels"

# The root step of the adapter host: the unit of the host and the files
# that lead the programs to it are root's to write, and the installer ran
# the plugins part before there was an instance. Over the served child of
# the rig, a fresh install with no upstream walks to the end of the setup,
# says the command with the account and the repository filled in as the
# last thing it prints, and starts no dispatcher (tehas-app/tehas-factory#5605).
t_case "a fresh install without an upstream ends with the root step and starts no dispatcher"
fresh
rm -rf "$plug_home" && rm -f "$cfg/adapter-sock.env"
run_setup "${args[@]}"
t_eq "$t_rc" 0
t_contains "$t_out" "tehas setup: the last step is root's:"$'\n  sudo git '
t_contains "$(tail -n 2 <<<"$t_out")" " && sudo /opt/tehas/bootstrap.sh plugins $(id -un) --repo acme/widget"$'\n  then reboot, or '
t_lacks "$(t_calls systemctl)" "dispatch"
t_case "a setup with the real install.sh owes no follow-up after it, and install.sh --check exits 0"
fresh
# A checkout's files: the install copies them and records the follow-ups of
# each. The recipe and the gates stand in for Docker, the labels for a site.
real=$T/real
mkdir -p "$real" && cp -R "$T_ROOT/install.sh" "$T_ROOT/lib" "$T_ROOT/host" "$T_ROOT/bin" "$T_ROOT/libexec" "$real/"
t_console_source "$real"
cp "$T_CONSOLE" "$real/libexec/console"
printf '#!/usr/bin/env bash\necho build $* >>"$T/calls/steps"\n' >"$real/host/sandbox/build.sh"
sed -i '1a case ${1-} in check-product | labels) exit 0 ;; esac' "$real/bin/tehas"
rm -rf "$T/home/tehas" && t_store_home "$T/home/tehas" && behind_origin
plant_child "$real/libexec"
# The record of ids asks the home's adapter program, a child host whose
# world answers the logins this run lists.
printf '{"accounts":{"alice":%s,"bob":%s,"tehas-app[bot]":9191}}\n' "$(t_uid alice)" "$(t_uid bob)" >"$T/ids-world.json"
mkdir -p "$T/home/tehas/libexec" && th=$T/home/tehas plant_home_child "$T/ids-world.json"
t_stub_cargo
t_stub docker
t_stub systemctl '[ "$2" != is-active ] || echo inactive'
T_ENV=(BOOTSTRAP_ETC="$T/etc" BOOTSTRAP_BIN="$T/usr-local-bin" T_IN_TEST=1 CONSOLE_BIN="$T_CONSOLE")
t_run "$real/libexec/setup $(printf '%q ' "${args[@]}") </dev/null"
t_eq "$t_rc $([ -e "$T/home/tehas/state/update-pending" ] && echo there)" "0 "
t_run "$real/install.sh --check"
t_eq "$t_rc" 0
t_lacks "$t_out" "Follow-ups"
T_ENV=()

t_done
