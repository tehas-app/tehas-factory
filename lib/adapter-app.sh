# shellcheck shell=bash
# The factory's GitHub App, as a login shell acts as it. The token itself is
# made and kept by console/ops/src/github.rs (docs/specs/2026-10-24-github-app.md).
# host/env.sh sources it after tehas_load.
#
#   tehas_github_app_env    drop GH_TOKEN and give git the github.com credential
#                           helper tehasbot git-credential, as environment
#                           config, so every git push acts as the app. Puts
#                           nothing on PATH and writes no file.

# The key is the one console/core/src/sandbox.rs gives a container's git. The
# empty value first drops a helper git's files name, as the container's
# environment does.
tehas_github_app_env() {
  local key=credential.https://github.com.helper
  unset GH_TOKEN
  export GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=$key GIT_CONFIG_VALUE_0='' \
    GIT_CONFIG_KEY_1=$key GIT_CONFIG_VALUE_1="!$TEHAS_HOME/bin/tehasbot git-credential"
}
