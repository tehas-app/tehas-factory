#!/usr/bin/env bash
# Tests for host/shim/gh: the gh of a host, which runs gh itself with the
# GitHub App's token. The one law here answers the read-only marker of the
# host (#608): a write verb under TEHAS_READ_ONLY=1 is refused before gh
# runs, the shim says what it would have done, and the run ends well so the
# work goes on. A call the rule reads runs gh as any other. The api rule is the
# sandbox shim's too: test/gh_shim_test.sh asks both shims every api call it reads.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

shim="$T_ROOT/host/shim/gh"

t_case "a write verb under the read-only marker is refused before gh runs"
cat >"$T/bin/gh" <<'S'
#!/bin/sh
printf '%s\n' "$*" >>"$T/shim-ran"
S
chmod +x "$T/bin/gh"
rm -f "$T/shim-ran"
T_ENV=(TEHAS_HOME="$T" TEHAS_GH_TOKEN=dummy TEHAS_READ_ONLY=1)
t_run "'$shim' issue edit owner/repo 7 --title held-back"
t_eq "$t_rc" 0
t_contains "$t_out" "read-only: would gh issue edit"
if [ -e "$T/shim-ran" ]; then t_bad "the stub gh ran although the call was refused"; fi

t_done
