#!/usr/bin/env bash
# Tests for scripts/select-tests.sh, the paths-to-checks map behind
# `scripts/verify.sh --changed` and --light, on the real workspace, and for
# those modes of the gate. How each path maps is tested beside the code, in
# console/xtask/src/select/tests.rs. The gate's cases run over a scratch
# checkout with fake test files of its own, so what is selected does not depend
# on the real suite.
# shellcheck disable=SC2016  # fake files and snippets are expanded when they run
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

repo=$T/checkout
T_ENV=(PATH="$T/bin:/usr/bin:/bin" TEHAS_TEST_JOBS=1 TEHAS_TEST_SPEED=1 TMPDIR="$T")

# The task, built once. The scratch checkout has no workspace, so its
# select-tests.sh runs this build over the checkout.
t_xtask || {
  echo "FAIL: $t_xtask_why"
  exit 1
}

fresh() {
  rm -rf "$repo"
  mkdir -p "$repo/scripts" "$repo/test/fixtures/headless-x" "$repo/lib" "$repo/libexec" "$repo/docs" "$repo/host/fun"
  cp "$T_ROOT/scripts/test.sh" "$T_ROOT/scripts/verify.sh" "$T_ROOT/scripts/target-ref.sh" "$repo/scripts/"
  printf '#!/usr/bin/env bash\nexec "%s" select-tests --root "$(cd "$(dirname "$0")/.." && pwd)" "$@"\n' "$T_XTASK" >"$repo/scripts/select-tests.sh"
  chmod +x "$repo/scripts/select-tests.sh"
  for s in check-generic check-bash-lines check-test-lines; do printf '#!/usr/bin/env bash\nexit 0\n' >"$repo/scripts/$s.sh" && chmod +x "$repo/scripts/$s.sh"; done
  echo 'print("## Architecture test")' >"$repo/scripts/architecture.py"
  : >"$repo/test/lib.sh"
  t_stub shellcheck 'exit 0'
  rm -f "$T/bin/cargo" "$T/cargo-args" "$T/cargo-fails"
}

# A fake test file that names <text> and leaves a mark when it runs.
fake() { # name text
  printf '#!/usr/bin/env bash\n# %s\ntouch "$T/ran-%s"\necho "%s: 1 cases, 0 failed"\n' "$2" "$1" "$1" >"$repo/test/$1"
}

# A cargo over a workspace of the real shape, as cargo metadata --no-deps gives
# it. report depends on the store for its tests, summary on report to build.
# `cargo test` writes down its arguments. The file named is the change.
workspace() { # path
  mkdir -p "$repo/$(dirname "$1")" && echo "// x" >"$repo/$1"
  cat >"$T/metadata.json" <<'EOF'
{"workspace_root": "/w", "packages": [
  {"name": "console", "manifest_path": "/w/Cargo.toml", "dependencies": [
    {"name": "serde_json", "kind": null},
    {"name": "tehas-core", "kind": null, "path": "/w/core"}]},
  {"name": "store", "manifest_path": "/w/store/Cargo.toml", "dependencies": [
    {"name": "tehas-core", "kind": null, "path": "/w/core"}]},
  {"name": "tehas-core", "manifest_path": "/w/core/Cargo.toml", "dependencies": []},
  {"name": "tehas-cycle", "manifest_path": "/w/cycle/Cargo.toml", "dependencies": [
    {"name": "tehas-core", "kind": null, "path": "/w/core"}]},
  {"name": "tehas-dispatch", "manifest_path": "/w/dispatch/Cargo.toml", "dependencies": [
    {"name": "tehas-core", "kind": null, "path": "/w/core"}]},
{"name": "tehas-mcp", "manifest_path": "/w/mcp/Cargo.toml", "dependencies": [
    {"name": "tehas-core", "kind": null, "path": "/w/core"}]},
  {"name": "tehas-plugin-gate", "manifest_path": "/w/plugin-gate/Cargo.toml", "dependencies": []},
  {"name": "report", "manifest_path": "/w/report/Cargo.toml", "dependencies": [
    {"name": "store", "kind": "dev", "path": "/w/store"}]},
  {"name": "summary", "manifest_path": "/w/summary/Cargo.toml", "dependencies": [
    {"name": "report", "kind": "build", "path": "/w/report"}]}
]}
EOF
  t_stub cargo 'case "$1" in
  metadata) cat "$T/metadata.json" ;;
  test)
    echo "$*" >>"$T/cargo-args"
    [ ! -e "$T/cargo-fails" ] || exit 101
    echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
    ;;
esac'
}

# The real workspace, read by the real cargo: the selection's lines that match,
# in $picked. A selector that fails or picks none is the case's failure, with
# its exit code and last words. Call it in no subshell, which loses both.
real_pick() { # pattern path...
  local out rc=0
  out=$(bash "$T_ROOT/scripts/select-tests.sh" "${@:2}" 2>&1) || rc=$?
  picked=$(grep -E "$1" <<<"$out") && [ "$rc" = 0 ] && return
  t_bad "no selection for ${*:2}: exit $rc, last words: $(tail -n 5 <<<"$out")"
  return 1
}
real_crates() {
  cargo metadata --offline --no-deps --format-version 1 --manifest-path "$T_ROOT/console/Cargo.toml"
}

t_case "a selector that fails or picks nothing is named with its exit code and its last words"
mkdir -p "$T/sel/scripts"
printf 'echo "crate console"\necho "no space left" >&2\nexit "$1"\n' >"$T/sel/scripts/select-tests.sh"
out=$(T_ROOT=$T/sel real_pick '^crate ' 7 2>&1) && t_bad "a failed selector passed"
t_contains "$out" "no selection for 7: exit 7, last words: crate console"$'\n'"no space left"
t_contains "$(T_ROOT=$T/sel real_pick '^node ' 0 2>&1)" "no selection for 0: exit 0, last words: crate console"

t_case "the real workspace: an MCP change selects the crates that read its tools"
# analytics/tests/sessions_contract.rs reads the snapshot with the MCP
# server's tools and the console's surface test reads the tool table, so an
# MCP change selects the server, the console package and their dependents.
real_pick '^(cargo|crate )' console/mcp/src/tools.rs && t_eq "$picked" "$(printf 'crate %s\n' analytics console store tehas-cycle tehas-dispatch tehas-mcp tehas-operator tehas-ops tehas-plugin tehas-plugin-gate tehas-xtask)"

t_case "the real workspace: a store change selects the crates that run the store"
real_pick '^(cargo|crate )' console/store/src/db.rs && t_eq "$picked" "$(printf 'crate %s\n' analytics console store tehas-cycle tehas-dispatch tehas-operator tehas-ops tehas-plugin tehas-plugin-gate tehas-xtask)"

t_case "the real workspace: a core change selects the whole workspace"
real_pick '^(cargo|crate )' console/core/src/lib.rs && t_eq "$picked" "cargo"

# A cargo whose offline build fails until the locked crates are fetched, as on
# a fresh runner (#5791). Its run prints one selection line.
t_case "a crate not fetched yet is fetched once, and a fetch that fails is named"
mkdir -p "$T/sel/scripts" "$T/selbin"
cp "$T_ROOT/scripts/select-tests.sh" "$T/sel/scripts/"
printf '#!/usr/bin/env bash\necho "$1" >>%q/cargo-calls\ncase $1 in build) [ -e %q/fetched ] ;; fetch) [ ! -e %q/no-net ] && touch %q/fetched ;; run) [ -e %q/fetched ] && echo "test test/a_test.sh" ;; esac\n' \
  "$T/sel" "$T/sel" "$T/sel" "$T/sel" "$T/sel" >"$T/selbin/cargo"
chmod +x "$T/selbin/cargo"
t_eq "$(PATH="$T/selbin:$PATH" bash "$T/sel/scripts/select-tests.sh" x 2>&1)" "test test/a_test.sh"
t_eq "$(tr '\n' ' ' <"$T/sel/cargo-calls")" "build fetch build run "
rm -f "$T/sel/cargo-calls" "$T/sel/fetched" && touch "$T/sel/no-net"
out=$(PATH="$T/selbin:$PATH" bash "$T/sel/scripts/select-tests.sh" x 2>&1) && t_bad "a failed fetch selected: $out"
t_contains "$out" "cargo could not fetch the workspace's locked crates"
t_eq "$(tr '\n' ' ' <"$T/sel/cargo-calls")" "build fetch "
rm -rf "$T/sel" "$T/selbin"

# The tests that run a built program take it from the run, so a change under
# console/ needs them. A helper of test/lib.sh that copies a program in
# (t_cycle) is enough to be one, as in sandbox_argv_test.sh.
t_case "the real workspace: a cycle change selects the shell tests that run a built program"
real_pick '^test ' console/cycle/src/main.rs &&
  t_contains "$picked" "test test/sandbox_argv_test.sh"

# Every shell test loads the settings through the console beside it, so a path
# under core/ is a change to all of them, and one that names no program of the
# workspace runs too. The heavy files are named too, as omit lines: they reach
# core through the settings, and stay left to the full gate.
t_case "the real workspace: a core change selects every shell test"
real_pick '^(test|omit) ' console/core/src/settings/load.rs
for f in refresh_test.sh login_test.sh config_test.sh sandbox_argv_test.sh adapter_app_test.sh; do
  t_contains "$picked" "est test/$f"
done
[ "$(grep -cE '^(test|omit) test/' <<<"$picked")" = "$(find "$T_ROOT/test" -maxdepth 1 -name '*_test.sh' | wc -l)" ] ||
  t_bad "a core change did not name every shell test file"

t_case "the real workspace: each crate of cargo metadata is selected by a path in it"
while IFS=$'\t' read -r name dir; do
  case "$name" in
    console) path=console/src/x.rs ;;
    tehas-core | tehas-xtask | tehas-lean) continue ;;
    *) path=$dir/src/x.rs ;;
  esac
  real_pick '^(cargo|crate )' "$path" && t_contains "$picked" "crate $name"
done < <(real_crates | jq -r '.workspace_root as $r | .packages[] |
  [.name, "console" + (.manifest_path | ltrimstr($r) | rtrimstr("/Cargo.toml"))] | @tsv')

# A crate whose tests run a sibling's program from beside them is first in a
# pair of `runs` (the selector's tests hold the pairs); these calls run none.
# tehas-cycle's one call finds the lib/ beside its libexec/. The xtask's one
# names itself, to run each check of scripts/test.sh as its own test-task. The
# adapter host's one finds the component beside its program, the operator's one
# the JavaScript engine. The ids' two ask for the adapter of a release's tree,
# which a test's build folder never is. The others run their own test binary
# again as a child: the adapter's config law, with TEHAS_ADAPTER_LAW_FROM_ENV
# set; its agent config law, which answers the agent's environment; its confine
# laws, which fence themselves under a marker word; its record law, which writes
# the record of served calls; the token asker's finding laws, which stand in the
# law's own folder and name the program beside it; the operator site's session laws, which hold the site and
# read the environment; the entry's package laws, which hold the staged package
# and stub the host's reads; the laws of the judged store, which move the
# version; the update way's law, which updates a plain host, and the one of the
# industry before it, which updates one behind an industry; and the law of the
# plugin operator's user units, which reads its setting. That last file is held
# to its one call, word for word: a second one there is red.
t_case "the real workspace: the list of programs names every crate that calls current_exe"
dirs=$(real_crates | jq -r '.workspace_root as $r | .packages[] |
  [(.manifest_path | ltrimstr($r) | rtrimstr("/Cargo.toml") | ltrimstr("/")), .name] | @tsv')
own_lib=$T_ROOT/console/cycle/src/main.rs
t_contains "$(grep -A2 current_exe "$own_lib")" '.join("lib")'
own_task=$T_ROOT/console/xtask/src/main.rs
t_contains "$(grep -A5 current_exe "$own_task")" 'run::main(&root, paths, &me)'
own_component=$T_ROOT/console/adapter/src/config.rs
t_contains "$(grep -A4 component_beside "$own_component")" 'join(tehas_core::features::ADAPTER_COMPONENT)'
own_child=$T_ROOT/console/adapter/src/config/env_tests.rs; t_contains "$(grep -A3 current_exe "$own_child")" '.env(CHILD, want)'
t_contains "$(grep 'const CHILD' "$own_child")" '"TEHAS_ADAPTER_LAW_FROM_ENV"'
own_ops=$T_ROOT/console/ops/src/github/tests/upstream_tests.rs; t_contains "$(grep -A3 current_exe "$own_ops")" 'github::tests::upstream_tests::the_child_says_the_ask'
own_rukas=$T_ROOT/console/ops/src/rukas.rs; t_contains "$(grep -A3 current_exe "$own_rukas")" 'rukas::tests::the_child_asks_upstream' # itself again, in a folder it made
own_holds=$T_ROOT/console/ops/src/holds.rs; t_contains "$(grep -A3 current_exe "$own_holds")" 'holds::tests::the_child_says_the_verb'
own_view=$T_ROOT/console/ops/src/plugin/narrow_tests.rs; t_contains "$(grep -A8 current_exe "$own_view")" 'plugin::narrow::tests::the_view_has_no_other_bits'
own_setup=$T_ROOT/console/ops/src/setup.rs; t_contains "$(grep -A3 current_exe "$own_setup")" 'setup::tests::the_files_home_child'
own_asker=$T_ROOT/console/core/src/token_ask.rs; t_contains "$(grep -A3 current_exe "$own_asker")" 'token_ask::tests::the_child_names_the_program'; own_store=$T_ROOT/console/store/src/tests.rs; t_contains "$(grep -A3 current_exe "$own_store")" '.map(|dir| dir.join("store"))'; own_pairs=$T_ROOT/console/xtask/src/select/tests.rs; t_contains "$(grep -A1 current_exe "$own_pairs")" 'line.contains("current_exe")' # the store's own program; and the word, sought in the sources
own_sums=$T_ROOT/console/core/tests/mask_kept_sums.rs; t_contains "$(grep -A3 current_exe "$own_sums")" '"a_program_given_the_sums_alone_hides_the_client_secret_and_short_ones"'; own_law=$T_ROOT/console/cycle/tests/secret_settings/mod.rs; t_contains "$(grep -A4 current_exe "$own_law")" '.args(["--exact", name, "--nocapture"])'; own_poll=$T_ROOT/console/dispatch/tests/settings_secret_poll.rs; t_contains "$(grep -A1 current_exe "$own_poll")" '.args(["--exact", name, "--nocapture"])' # itself again, with no home; and a part of the settings each
t_eq "$(grep -c current_exe "$own_poll")" 2; t_contains "$(grep -A1 current_exe "$own_poll")" '.join("tehas-cycle")' # its second finds the program of a finish, which `runs` names
own_ask=$T_ROOT/console/core/src/question.rs; t_contains "$(grep -A1 current_exe "$own_ask")" 'question::tests::{name}' # itself again, with secrets of its own
own_cut=$T_ROOT/console/core/src/plan.rs; t_contains "$(grep -A1 current_exe "$own_cut")" '"plan::tests::a_plan_is_masked_before_it_is_cut"'; own_apart_git=$T_ROOT/console/core/src/git_call.rs; t_contains "$(grep -A3 current_exe "$own_apart_git")" 'git_call::tests::the_child_reads' # and these two
own_reader=$T_ROOT/console/core/src/testing.rs; t_contains "$(cat "$own_reader")" 'is_harness().then(crate::plugin::apart::asked)'; t_eq "$(grep -c current_exe "$own_reader") $(grep -A1 'fn is_harness' "$own_reader" | grep -c current_exe)" "4 1"; t_contains "$(grep -A3 current_exe "$own_reader")" '"testing::tests::a_test_program_has_none_of_the_machines_settings"'; t_contains "$(grep -A3 current_exe "$own_reader")" '"testing::tests::the_runs_that_a_test_starts_share_one_copy_of_a_program"'; t_contains "$(grep -A1 current_exe "$own_reader")" 'me.args(["--exact", law])'; t_contains "$(grep -A1 'let law' "$own_reader")" '"testing::tests::a_test_program_does_not_reach_the_tools_of_the_machine"' # a test program that reads a plugin's code for itself, and itself again, with a machine's settings, with another PATH and for one copy of a program
own_apart=$T_ROOT/console/core/src/plugin/apart/tests.rs; t_eq "$(grep -A4 current_exe "$own_apart" | grep -cE '[.]arg[(]WORD[)]|COPY|a_replaced_program_reads_on') $(grep -c current_exe "$own_apart")" "4 4" # itself as that reader, or a copy of itself
own_kinds=$T_ROOT/console/core/src/mask/cut_tests.rs; t_contains "$(grep -A1 current_exe "$own_kinds")" 'mask::cut_tests::{test}'; own_window=$T_ROOT/console/core/src/mask/window_tests.rs; t_contains "$(grep -A1 current_exe "$own_window")" 'mask::window_tests::{name}'; own_escaped=$T_ROOT/console/core/src/mask/escaped_tests.rs; t_contains "$(grep -A1 current_exe "$own_escaped")" 'mask::escaped_tests::{name}'; own_ways=$T_ROOT/console/core/src/mask/ways_tests.rs; t_eq "$(grep -A1 current_exe "$own_ways" | grep -cE '"--exact", (KEY|NAME)[]]') $(grep -c current_exe "$own_ways")" "2 2"; own_memory=$T_ROOT/console/core/tests/mask_memory.rs; t_contains "$(grep -A3 current_exe "$own_memory")" '.env(CASE, case.to_string())' # each itself again, with secrets of its own, the last for its memory
own_dev=$T_ROOT/console/src/dev.rs
t_contains "$(grep -A3 current_exe "$own_dev")" 'tokens_cmd_from'
t_contains "$(grep -A4 'fn tokens_cmd_from' "$own_dev")" 'dev::tests::the_child_walks_the_dev_session_road'
own_plan=$T_ROOT/console/src/plan/start.rs
t_contains "$(grep -A3 current_exe "$own_plan")" 'tokens_cmd_from'
t_contains "$(grep -A1 'fn tokens_cmd_from' "$own_plan")" 'child_cmd(exe, "the_child_walks_the_plan_session_road"'; t_contains "$(grep -A5 'fn child_cmd' "$own_plan")" '"plan::start::tests::{child}"'
own_entry=$T_ROOT/console/ops/src/update/entry.rs; t_contains "$(grep -A3 current_exe "$own_entry")" 'update::entry::tests::the_entry_child'
own_ids=$T_ROOT/console/ops/src/ids.rs; t_contains "$(grep -A5 current_exe "$own_ids")" 'program_of_the_release('
own_judge=$T_ROOT/console/ops/src/update/judge.rs; t_contains "$(grep -A3 current_exe "$own_judge")" 'update::judge::tests::the_move_child'
own_confine=$T_ROOT/console/adapter/src/confine.rs
t_contains "$(grep -A3 current_exe "$own_confine")" 'confine::tests::{name}'
t_contains "$(grep 'const MARK' "$own_confine")" '"TEHAS_ADAPTER_CONFINE_LAW"'
own_agent=$T_ROOT/console/adapter/src/config/agent_tests.rs
t_contains "$(grep -A3 current_exe "$own_agent")" 'config::agent_tests::agent_env_in_a_child'
t_contains "$(grep 'const CHILD' "$own_agent")" '"TEHAS_ADAPTER_LAW_AGENT_ENV"'
own_record=$T_ROOT/console/adapter/src/child_tests.rs
t_contains "$(grep -A3 current_exe "$own_record")" '.arg(LAW)'
t_contains "$(grep 'const LAW' "$own_record")" '"child_tests::a_fenced_child_writes_its_served_call_to_the_record"'
own_cause=$T_ROOT/console/analytics/src/tests.rs; t_contains "$(grep -B1 -A1 current_exe "$own_cause")" '"tests::a_cause_shows_nothing_that_the_mask_of_its_line_hides"' # itself again, with secrets of its own
own_panic=$T_ROOT/console/mcp/src/read/program.rs; t_contains "$(grep -B1 -A1 current_exe "$own_panic")" 'read::program::tests::a_panic_says_where_and_not_what'; own_park=$T_ROOT/console/mcp/src/park.rs; t_contains "$(grep -B6 -A1 current_exe "$own_park")" 'park::tests::no_line_of_a_value_with_line_ends_is_given' # itself again, for a hook of the whole process, and with a secret of its own
own_health=$T_ROOT/console/ops/src/supervise.rs; t_contains "$(grep -A1 current_exe "$own_health")" '.args([LAW, "--exact"])'; t_contains "$(grep -A1 'const LAW' "$own_health")" 'supervise::tests::the_health_step_reads_the_environment_of_its_process'; own_way=$T_ROOT/console/ops/src/update/way.rs; t_contains "$(grep -A4 current_exe "$own_way")" 'update::way::tests::the_plain_child'
own_ahead=$T_ROOT/console/ops/src/update/ahead.rs; t_contains "$(grep -A4 current_exe "$own_ahead")" 'update::ahead::tests::the_child_that_updates'
own_engine=$T_ROOT/console/operator/src/main.rs
t_contains "$(grep -A1 current_exe "$own_engine")" 'with_file_name("engine").join("engine.wasm")'
own_units=$T_ROOT/console/operator/tests/it/user_units/mod.rs
t_eq "$(grep -A3 current_exe "$own_units" | tr -s ' ')" $' let mut law = Command::new(std::env::current_exe().expect("this test program"));\n law.args([\n "--exact",\n "gate_real_laws::with_no_program_installed_nothing_listens",'
called=$(grep -rl --include='*.rs' --exclude-dir=target current_exe "$T_ROOT/console" |
  grep -vxF -e "$own_lib" -e "$own_task" -e "$own_component" -e "$own_child" -e "$own_ops" -e "$own_rukas" -e "$own_holds" -e "$own_health" -e "$own_view" -e "$own_setup" -e "$own_asker" -e "$own_sums" -e "$own_ask" -e "$own_cut" -e "$own_apart_git" -e "$own_reader" -e "$own_apart" -e "$own_kinds" -e "$own_window" -e "$own_escaped" -e "$own_ways" -e "$own_memory" -e "$own_dev" -e "$own_plan" -e "$own_entry" -e "$own_ids" -e "$own_judge" -e "$own_confine" -e "$own_agent" -e "$own_record" -e "$own_way" -e "$own_ahead" -e "$own_cause" -e "$own_panic" -e "$own_engine" -e "$own_units" -e "$own_law" -e "$own_poll" -e "$own_park" -e "$own_store" -e "$own_pairs" | while read -r f; do
  rel=${f#"$T_ROOT"/console/}
  name=$(awk -F'\t' -v d="${rel%%/*}" '$1 == d { print $2 }' <<<"$dirs")
  echo "${name:-console}"
done | LC_ALL=C sort -u)
listed=$(sed -n '/^pub const RUNS/,/;$/p' "$T_ROOT/console/xtask/src/select.rs" | grep -o '("[a-z-]*"' | tr -d '("' | LC_ALL=C sort -u)
t_eq "$called" "$listed"

t_case "the real workspace: a change to the selector asks for the full gate"
t_eq "$(bash "$T_ROOT/scripts/select-tests.sh" console/xtask/src/select.rs)" "full console/xtask/src/select.rs is part of the gate itself"

t_case "the real checkout: a model of the plain dashboard selects the node tests that run it"
real_pick '^node ' host/fun/factory/tehas-factory-state.model.js
t_contains "$picked" "node test/dashboard_view_test.mjs"
t_contains "$picked" "node test/dashboard_host_test.mjs"

t_case "the real checkout: a changelog fragment selects the tests that name changelog.d"
real_pick . changelog.d/1606.md changelog.d/my-branch.md
t_contains "$picked" "test test/changelog_test.sh"
t_lacks "$picked" "full "

t_case "the real script: a path no test names asks for the full gate, and no path is a usage error"
# Built here, so this file does not name it.
nowhere=nowhere/un"named"
t_eq "$(bash "$T_ROOT/scripts/select-tests.sh" "$nowhere")" "full no test names $nowhere"
t_run "bash '$T_ROOT/scripts/select-tests.sh'"
t_eq "$t_rc" 64
t_contains "$t_out" "usage: scripts/select-tests.sh <path>..."

# verify.sh --changed over a scratch git repository: origin/main is the first
# commit, and what is on top of it is the change.
gitrepo() {
  fresh
  fake a_test.sh "lib/config.sh"
  fake b_test.sh "nothing"
  printf '#!/usr/bin/env bash\n# lib\n' >"$repo/lib/config.sh"
  t_run "cd '$repo' && git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -qm base && git update-ref refs/remotes/origin/main HEAD"
  rm -f "$T"/ran-*
}

t_case "verify.sh --changed runs the test files of an uncommitted change and not the others"
gitrepo
printf '# more\n' >>"$repo/lib/config.sh"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "note  1 changed paths since"
t_contains "$t_out" "1 test files"
t_contains "$t_out" "ok    shellcheck and the shell tests of the change"
t_contains "$t_out" "skip  the workspace's tests (the change touches nothing under console/)"
[ -e "$T/ran-a_test.sh" ] || t_bad "a_test.sh did not run"
[ ! -e "$T/ran-b_test.sh" ] || t_bad "b_test.sh ran"

t_case "verify.sh --changed counts an untracked file as changed"
gitrepo
fake c_test.sh "new"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
[ -e "$T/ran-c_test.sh" ] || t_bad "the new c_test.sh did not run"
[ ! -e "$T/ran-a_test.sh" ] || t_bad "a_test.sh ran"

t_case "verify.sh --changed with no change runs no test file and says so, and is refused where TEHAS_VERIFY_REFUSE_EMPTY=1 asks"
gitrepo
t_run "cd '$repo' && bash scripts/verify.sh --changed"; t_eq "$t_rc" 0; t_contains "$t_out" "note  0 changed paths"; t_contains "$t_out" "skip  the tests of the change (nothing differs from the merge base with origin/main;"; t_lacks "$t_out" "ok    shellcheck"
t_run "cd '$repo' && TEHAS_VERIFY_REFUSE_EMPTY=1 bash scripts/verify.sh --changed"; t_eq "$t_rc" 1; t_contains "$t_out" "FAIL  the change: the work is already in origin/main: nothing differs from the merge base with it, so there is nothing to compare"
[ ! -e "$T/ran-a_test.sh" ] || t_bad "a_test.sh ran"

t_case "verify.sh --changed names a change with no test file and no linted script as a skip, not ok"
gitrepo
printf '# notes\n' >"$repo/docs/notes.md"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "0 test files"
t_contains "$t_out" "skip  shellcheck and the shell tests (no test file or shell script among the change)"
t_lacks "$t_out" "ok    shellcheck and the shell tests"
[ ! -e "$T/ran-a_test.sh" ] || t_bad "a_test.sh ran"

t_case "verify.sh --changed fails when a selected test file fails"
gitrepo
printf '#!/usr/bin/env bash\necho "FAIL: broke"\nexit 1\n' >"$repo/test/a_test.sh"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  shellcheck and the shell tests of the change"

t_case "verify.sh --changed runs the whole suite when the change needs the full gate"
gitrepo
printf '# changed\n' >>"$repo/test/lib.sh"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_contains "$t_out" "note  the full gate: test/lib.sh is part of the gate itself"
t_contains "$t_out" "ok    shellcheck and the shell tests"
[ -e "$T/ran-a_test.sh" ] && [ -e "$T/ran-b_test.sh" ] || t_bad "not every test file ran"

t_case "verify.sh --changed without origin/main runs the whole suite, and its architecture test fails"
gitrepo
t_run "cd '$repo' && git update-ref -d refs/remotes/origin/main && TEHAS_VERIFY_STOP=0 bash scripts/verify.sh --changed"
t_contains "$t_out" "note  the full gate: there is no merge base with origin/main"; t_contains "$t_out" "FAIL  the architecture test"
[ -e "$T/ran-b_test.sh" ] || t_bad "b_test.sh did not run"

t_case "verify.sh --changed names the heavy files it leaves to the full gate"
gitrepo
fake update_test.sh "lib/config.sh"
t_run "cd '$repo' && git add -A && git -c user.name=t -c user.email=t@t commit -qm u && git update-ref refs/remotes/origin/main HEAD"
printf '# more\n' >>"$repo/lib/config.sh"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "note  left to the full gate: update_test.sh"
[ ! -e "$T/ran-update_test.sh" ] || t_bad "update_test.sh ran"

t_case "verify.sh --changed tests only the crates of the change, on one line"
gitrepo
workspace console/mcp/src/tools.rs
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "front page files, the crates tehas-mcp"
t_eq "$(grep -c 'the tests of' <<<"$t_out")" 1
t_contains "$t_out" "ok    the tests of tehas-mcp"
t_lacks "$t_out" "  the workspace's tests" # a step, in any state; a note on the room of /tmp names them too
t_eq "$(cat "$T/cargo-args")" "test --locked --quiet --manifest-path console/Cargo.toml -p tehas-mcp"

t_case "verify.sh --changed gives cargo every crate of the change"
gitrepo
workspace console/dispatch/src/poll.rs
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    the tests of console store tehas-cycle tehas-dispatch tehas-plugin-gate"
t_eq "$(cat "$T/cargo-args")" "test --locked --quiet --manifest-path console/Cargo.toml -p console -p store -p tehas-cycle -p tehas-dispatch -p tehas-plugin-gate"

t_case "verify.sh --changed fails when a crate's tests fail"
gitrepo
workspace console/mcp/src/tools.rs
touch "$T/cargo-fails"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the tests of tehas-mcp"

t_case "verify.sh --changed tests the whole workspace for a change to the lock"
gitrepo
workspace console/Cargo.lock
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "front page files, the workspace"
t_contains "$t_out" "ok    the workspace's tests"
t_eq "$(cat "$T/cargo-args")" "test --locked --quiet --manifest-path console/Cargo.toml --workspace"

t_case "verify.sh --changed tests the whole workspace when metadata cannot be read"
gitrepo
workspace console/mcp/src/tools.rs
echo "not json" >"$T/metadata.json"
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    the workspace's tests"
t_eq "$(cat "$T/cargo-args")" "test --locked --quiet --manifest-path console/Cargo.toml --workspace"

t_case "verify.sh --light tests less than --changed: the crate a file changed in and the tests that name it"
gitrepo
fake c_test.sh "reads src/db.rs"
fake db_x_test.sh "nothing"
t_run "cd '$repo' && git add -A && git -c user.name=t -c user.email=t@t commit -qm c && git update-ref refs/remotes/origin/main HEAD"
workspace console/store/src/db.rs
t_run "cd '$repo' && bash scripts/verify.sh --changed"
t_eq "$t_rc" 0
t_eq "$(cat "$T/cargo-args")" "test --locked --quiet --manifest-path console/Cargo.toml -p console -p report -p store -p summary -p tehas-cycle -p tehas-dispatch -p tehas-plugin-gate"
for f in a b c db_x; do
  [ -e "$T/ran-${f}_test.sh" ] || t_bad "--changed: ${f}_test.sh did not run"
done
rm -f "$T"/ran-* "$T/cargo-args"
t_run "cd '$repo' && bash scripts/verify.sh --light"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    the tests of store"
t_eq "$(cat "$T/cargo-args")" "test --locked --quiet --manifest-path console/Cargo.toml -p store"
[ -e "$T/ran-c_test.sh" ] || t_bad "--light: c_test.sh, which names the file, did not run"
for f in a b db_x; do
  [ ! -e "$T/ran-${f}_test.sh" ] || t_bad "--light: ${f}_test.sh ran"
done

t_case "the plain and the full gate test the whole workspace, whatever the change"
for mode in "" --full; do
  gitrepo
  workspace console/mcp/src/tools.rs
  t_run "cd '$repo' && bash scripts/verify.sh $mode"
  t_contains "$t_out" "ok    the workspace's tests"
  t_eq "$(cat "$T/cargo-args")" "test --locked --quiet --no-fail-fast --manifest-path console/Cargo.toml --workspace"
done

t_done
