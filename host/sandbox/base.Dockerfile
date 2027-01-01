# The base of the tehas sandbox image: pi-rukas's runtime, built by tehas from
# the pi-rukas commit the host follows. sandbox/build.sh builds it from the
# host's pi-rukas clone (git archive of that commit, with this file added at
# its root), then builds host/sandbox/Dockerfile on top of it.
#
# It follows pi-rukas's .devcontainer/Dockerfile step by step, minus what a
# cycle never runs or what tehas's own layer installs again at pinned versions:
#   - ubuntu:24.04, not devcontainers/base: no VS Code features.
#   - vscode is made at the tehas user's uid in the first layer, so the remap of
#     host/sandbox/Dockerfile finds nothing to copy (it stored every file twice).
#   - rustup only: tehas's layer installs the pinned toolchain.
#   - ubuntu by digest, and node, bun, rustup, pi, ctx7 and parallel-cli at
#     the versions host/versions.env names: each download is checked against
#     its sha256 there before it runs, and each npm tool is installed from its
#     tree in host/npm, as bootstrap.sh installs them on the host. Nothing is
#     piped from the network into a shell, and nothing is taken at latest.
#   - apt over https, not ubuntu's plain http (the stage ubuntu-https).
#   - node in /opt/tehas-node, and the npm tools started by it by its path,
#     so an instance layer may put a product's own node first on PATH.
#   - vipune and double-o are built in a stage of their own; only the binaries
#     reach the image. That stage is ubuntu:24.04 too: vipune's embeddings link
#     the onnxruntime that ort-sys downloads, which needs the glibc (2.38 or
#     newer) and libstdc++ of the image it runs in; on Debian bookworm (glibc
#     2.36) it does not link.
#   - no glab, no wigolo, no codebase-memory-mcp from main, no huggingface_hub
#     and no model download: tehas's layer fetches the model itself.
#   - no docker.io: a cycle is never given a Docker socket, so neither the
#     engine nor the client has anything to talk to.
#   - pi-rukas's children start with --no-extensions and load its bundles from
#     their --extension paths, not its TypeScript (see
#     PI_ENSEMBLE_CHILD_EXTENSION_LOAD below); the registration points at the
#     bundles for a pi that discovers its extensions, such as the session of
#     `tehas dev`.
# Kept: git, node, bun, pi, ctx7, parallel-cli, vipune, oo, rg, fd,
# tini, the build tools, the pi-rukas checkout with its extension's
# packages, its prompts and bundles and the entrypoint, and the everyday
# tools the devcontainer base brought.
#
# pi is PI_VERSION, which may not be older than the version pi-rukas's own
# recipe pins: that file in the checkout is upstream's floor. vipune and oo are
# the versions host/versions.env names, the ones tehas's layer checks.
#
# The ubuntu digest is the index of ubuntu:24.04, from
# `docker buildx imagetools inspect ubuntu:24.04`. The stage ubuntu-https
# names it, and the two stages that run on ubuntu stand on that stage.
# The npm trees are the build context named npm (sandbox/build.sh passes
# host/npm as it is installed on the host).

# Where the image takes vipune and oo from: the stage cargo-tools-out below by
# default, or the context prebuilt-tools, a directory holding the two binaries
# a release built once and carries in its tarball (libexec/tools; release.yml
# builds them with this file's cargo-tools-out). sandbox/build.sh sets it when
# the installed release has them; then the stage that compiles them is not
# built at all.
ARG TOOLS_FROM=cargo-tools-out

# ubuntu with apt over https. Its sources name plain http, where a body changed
# on the way reaches apt with the right size and the wrong sum, a hash mismatch
# that no retry cures. The image holds no CA certificates and they come from
# apt, so ca-certificates alone is fetched over http, which the archive's signed
# index still checks by hash. Then the archive and security sources move to
# https, and the build stops if a source still names http. Every later apt
# step, of this file, of the sandbox layer and of an instance's
# sandbox.Dockerfile, fetches over https.
FROM ubuntu:24.04@sha256:2198e4c65076e9cb0b3d695219df667c0e3b0072da64ca3c2648aca17dcecaf5 AS ubuntu-https
ENV DEBIAN_FRONTEND=noninteractive
RUN for try in 1 2; do \
      apt-get update -o Acquire::Retries=5 \
      && apt-get install -y -o Acquire::Retries=5 --no-install-recommends ca-certificates \
      && break; \
      [ "$try" = 1 ] || exit 1; \
      echo "base: apt failed, trying once more in 30 seconds" >&2; \
      rm -rf /var/lib/apt/lists/*; sleep 30; \
    done \
 && rm -rf /var/lib/apt/lists/* \
 && sed -i 's|http://archive.ubuntu.com/|https://archive.ubuntu.com/|; s|http://security.ubuntu.com/|https://security.ubuntu.com/|' /etc/apt/sources.list.d/ubuntu.sources \
 && if grep -rqsE '^[^#]*http://' /etc/apt/sources.list /etc/apt/sources.list.d; then \
      echo "base: an apt source still names http://" >&2; exit 1; \
    fi

FROM ubuntu-https AS cargo-tools
ARG VIPUNE_VERSION
ARG OO_VERSION
ARG RUST_VERSION
ARG RUSTUP_VERSION
ARG RUSTUP_SHA256
ENV DEBIAN_FRONTEND=noninteractive RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
# Each apt step retries its fetches, then tries the whole step once more after
# a pause: a mirror caught mid-sync answers with a hash mismatch that a retry
# seconds later does not fix. A body changed on the way is another cause, which
# the pause does not cure: https, from the stage above, does.
RUN for try in 1 2; do \
      apt-get update -o Acquire::Retries=5 \
      && apt-get install -y -o Acquire::Retries=5 --no-install-recommends ca-certificates curl pkg-config libssl-dev g++ make perl \
      && break; \
      [ "$try" = 1 ] || exit 1; \
      echo "base: apt failed, trying once more in 30 seconds" >&2; \
      rm -rf /var/lib/apt/lists/*; sleep 30; \
    done \
 && rm -rf /var/lib/apt/lists/*
RUN test -n "$RUST_VERSION" \
 && curl -fsSL --proto '=https' --tlsv1.2 "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/x86_64-unknown-linux-gnu/rustup-init" -o /tmp/rustup-init \
 && echo "${RUSTUP_SHA256}  /tmp/rustup-init" | sha256sum -c - \
 && chmod +x /tmp/rustup-init \
 && /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION" \
 && rm -f /tmp/rustup-init
RUN test -n "$VIPUNE_VERSION" && test -n "$OO_VERSION" \
 && cargo install --locked vipune --version "$VIPUNE_VERSION" --root /out \
 && cargo install --locked double-o --version "$OO_VERSION" --root /out
# The binaries run here, in the distro of the image, so one that does not start
# stops the base build rather than the first cycle. vipune names a scratch store,
# as the sandbox layer's check does; its embeddings are read there.
RUN db=$(mktemp -d) && /out/bin/vipune version --db-path "$db/v.db" && rm -rf "$db" \
 && /out/bin/oo --help >/dev/null

# The two binaries alone, at the root: what release.yml exports into the
# tarball, and what the image copies when nothing ready made is given.
FROM scratch AS cargo-tools-out
COPY --from=cargo-tools /out/bin/vipune /out/bin/oo /

FROM ${TOOLS_FROM} AS tools

FROM ubuntu-https
ARG TEHAS_UID
ARG NODE_VERSION
ARG NODE_SHA256
ARG BUN_VERSION
ARG BUN_SHA256
ARG RUSTUP_VERSION
ARG RUSTUP_SHA256
ARG PI_VERSION
ARG PI_LOCK_SHA256
ARG CTX7_VERSION
ARG CTX7_LOCK_SHA256
ARG PARALLEL_CLI_VERSION
ARG PARALLEL_CLI_LOCK_SHA256
ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8 LC_ALL=C.UTF-8
USER root

# pi-rukas's package list, plus what the devcontainer base brought that the
# image relies on: procps and openssh-client.
RUN for try in 1 2; do \
      apt-get update -o Acquire::Retries=5 \
      && apt-get install -y -o Acquire::Retries=5 --no-install-recommends \
        ca-certificates curl wget gnupg lsb-release \
        git jq tree less unzip xz-utils \
        build-essential pkg-config libssl-dev \
        python3 python3-pip \
        sudo procps openssh-client \
        ripgrep fd-find \
        util-linux \
        tini \
      && break; \
      [ "$try" = 1 ] || exit 1; \
      echo "base: apt failed, trying once more in 30 seconds" >&2; \
      rm -rf /var/lib/apt/lists/*; sleep 30; \
    done \
 && rm -rf /var/lib/apt/lists/* \
 && ln -sf /usr/bin/fdfind /usr/local/bin/fd

# ubuntu:24.04 has a user "ubuntu" at 1000; it goes so the ids cannot clash.
RUN test -n "$TEHAS_UID" \
 && { userdel -r ubuntu 2>/dev/null || true; } \
 && groupadd -g "$TEHAS_UID" vscode \
 && useradd -m -u "$TEHAS_UID" -g vscode -s /bin/bash vscode \
 && echo 'vscode ALL=(ALL) NOPASSWD:ALL' >/etc/sudoers.d/vscode && chmod 440 /etc/sudoers.d/vscode

# node with the npm it ships, in a prefix of its own and linked into
# /usr/local/bin. An instance layer may put a product's node ahead of it on
# PATH; pi and the npm tools below still run this one (new-project.md, The
# product's Node).
RUN curl -fsSL "https://nodejs.org/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-x64.tar.xz" -o /tmp/node.tar.xz \
 && echo "${NODE_SHA256}  /tmp/node.tar.xz" | sha256sum -c - \
 && mkdir -p /opt/tehas-node \
 && tar -xJf /tmp/node.tar.xz -C /opt/tehas-node --strip-components=1 --no-same-owner \
 && for b in node npm npx; do ln -sf "/opt/tehas-node/bin/$b" "/usr/local/bin/$b"; done \
 && mkdir -p /opt/tehas-node/etc && printf 'prefix=/usr/local\n' >/opt/tehas-node/etc/npmrc \
 && test "$(npm prefix -g)" = /usr/local \
 && rm -f /tmp/node.tar.xz \
 && node --version && npm --version

RUN curl -fsSL "https://github.com/oven-sh/bun/releases/download/bun-v${BUN_VERSION}/bun-linux-x64.zip" -o /tmp/bun.zip \
 && echo "${BUN_SHA256}  /tmp/bun.zip" | sha256sum -c - \
 && unzip -q /tmp/bun.zip -d /tmp \
 && install -m 755 /tmp/bun-linux-x64/bun /usr/local/bin/bun \
 && ln -sf bun /usr/local/bin/bunx \
 && rm -rf /tmp/bun.zip /tmp/bun-linux-x64 \
 && bun --version

ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL --proto '=https' --tlsv1.2 "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/x86_64-unknown-linux-gnu/rustup-init" -o /tmp/rustup-init \
 && echo "${RUSTUP_SHA256}  /tmp/rustup-init" | sha256sum -c - \
 && chmod +x /tmp/rustup-init \
 && /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain none \
 && rm -f /tmp/rustup-init \
 && chmod -R a+rwX "$CARGO_HOME" "$RUSTUP_HOME"

COPY --from=tools /vipune /oo /usr/local/bin/
# Built here or ready made, they start in this image's distro and answer the
# versions pinned: one that does not stops the base build rather than the
# first cycle.
ARG VIPUNE_VERSION
ARG OO_VERSION
RUN db=$(mktemp -d) \
 && test "$(vipune version --db-path "$db/v.db" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1)" = "$VIPUNE_VERSION" \
 && rm -rf "$db" \
 && test "$(oo --version | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1)" = "$OO_VERSION"

# Each npm tool from its pinned tree, as bootstrap.sh installs it: the lockfile
# has to be the file whose sha256 versions.env records, and package.json and the
# lockfile have to name the version there; npm ci then refuses any package whose
# hash is not the lockfile's. parallel-web-cli keeps its install script, which
# fetches its binary; the others run none.
# Pi is asked once, with no network and the words of a cycle's child, whether it
# leaves the settings of a project alone that nobody trusted: a cycle rests on it,
# and a later Pi could have another default. Told to trust, it has to show them,
# or the question proves nothing.
COPY --from=npm pi/package.json pi/package-lock.json /opt/npm/pi/
COPY --from=npm ctx7/package.json ctx7/package-lock.json /opt/npm/ctx7/
COPY --from=npm parallel-web-cli/package.json parallel-web-cli/package-lock.json /opt/npm/parallel-web-cli/
RUN --mount=type=bind,source=.devcontainer/Dockerfile,target=/tmp/upstream.Dockerfile \
    floor=$(grep -oE '@earendil-works/pi-coding-agent@[0-9]+\.[0-9]+\.[0-9]+' /tmp/upstream.Dockerfile | head -n 1 | sed 's/.*@//') \
 && if [ -z "$floor" ]; then echo "base: pi-rukas's recipe pins no pi-coding-agent version" >&2; exit 1; fi \
 && if [ "$(printf '%s\n%s\n' "$floor" "$PI_VERSION" | sort -V | head -n 1)" != "$floor" ]; then \
      echo "base: versions.env names pi $PI_VERSION, older than the $floor pi-rukas's recipe pins" >&2; exit 1; fi \
 && pin() { \
      cd "/opt/npm/$1" \
      && echo "$4  package-lock.json" | sha256sum -c - \
      && node -e 'const [p, v] = process.argv.slice(1), j = require("./package.json"), l = require("./package-lock.json"); if (j.dependencies[p] !== v || l.packages[""].dependencies[p] !== v || l.packages["node_modules/" + p].version !== v) { console.error("base: the npm pin " + p + " is not " + v); process.exit(1) }' "$2" "$3" \
      && pkg=$2 && shift 4 && npm ci --no-fund --no-audit "$@" \
      && bins=$(node -p 'const p = process.argv[1], b = require("./node_modules/" + p + "/package.json").bin; typeof b === "string" ? p.split("/").pop() : Object.keys(b || {}).join(" ")' "$pkg") \
      && test -n "$bins" \
      && for bin in $bins; do \
           real=$(readlink -f "node_modules/.bin/$bin") && test -x "$real" || exit 1; \
           if head -n 1 "$real" | grep -q '^#!.*node'; then \
             printf '#!/bin/sh\nexec /opt/tehas-node/bin/node %s "$@"\n' "$real" >"/usr/local/bin/$bin" && chmod 755 "/usr/local/bin/$bin" || exit 1; \
           else ln -sf "$real" "/usr/local/bin/$bin" || exit 1; fi; \
         done; \
    } \
 && pin pi @earendil-works/pi-coding-agent "$PI_VERSION" "$PI_LOCK_SHA256" --ignore-scripts \
 && pin ctx7 ctx7 "$CTX7_VERSION" "$CTX7_LOCK_SHA256" --ignore-scripts \
 && pin parallel-web-cli parallel-web-cli "$PARALLEL_CLI_VERSION" "$PARALLEL_CLI_LOCK_SHA256" \
 && command -v pi >/dev/null && command -v ctx7 >/dev/null && command -v parallel-cli >/dev/null \
 && mkdir /tmp/no-node && printf '#!/bin/sh\nexit 97\n' >/tmp/no-node/node && chmod 755 /tmp/no-node/node \
 && { PATH=/tmp/no-node:$PATH pi --version >/dev/null || { echo "base: pi does not start with another node first on PATH" >&2; exit 1; }; } \
 && rm -rf /tmp/no-node \
 && t=/tmp/trust && mkdir -p $t/home/.pi/agent $t/repo/.pi \
 && printf '{"providers":{"x":{"baseUrl":"http://127.0.0.1:9","api":"openai-completions","apiKey":"x","models":[{"id":"m"}]}}}' >$t/home/.pi/agent/models.json \
 && printf '{"enabledModels":["of-the-project-*"]}' >$t/repo/.pi/settings.json \
 && takes() { (cd $t/repo && echo '{"type":"get_state"}' | HOME=$t/home timeout 60 pi --mode rpc --no-extensions -e builtin:mcp --no-session --offline --provider x --model m "$@" 2>&1) | grep -q of-the-project; } \
 && if takes; then echo "base: pi $PI_VERSION takes the settings of a project that nobody trusted" >&2; exit 1; fi \
 && { takes --approve || { echo "base: pi $PI_VERSION does not show whose settings it takes: mend this check" >&2; exit 1; }; } \
 && rm -rf $t \
 && rm -rf /root/.npm

ENV PI_ENSEMBLE_DIR=/opt/pi-rukas
# pi-rukas runs the pi this names, the pinned one the npm step put there.
# Without it pi-rukas takes pi from PATH and warns of that in every cycle's
# log; when it names no executable, pi-rukas refuses to start.
ENV PI_ENSEMBLE_PI_BIN=/usr/local/bin/pi
COPY --chown=vscode:vscode . ${PI_ENSEMBLE_DIR}
ARG GITHUB_SHA=
RUN set -e; if printf '%s' "$GITHUB_SHA" | grep -Eq '^[0-9a-f]{40}$'; then \
      mkdir -p ${PI_ENSEMBLE_DIR}/.pi && printf '%s\n' "$GITHUB_SHA" > ${PI_ENSEMBLE_DIR}/.pi/pi-rukas-commit; \
    fi

USER vscode
ENV PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin HOME=/home/vscode
RUN cd ${PI_ENSEMBLE_DIR}/extension && bun install --frozen-lockfile && rm -rf /home/vscode/.bun/install/cache
# The steps of pi-rukas's own recipe that a cycle needs, taken by hand:
# pi-rukas has no installer of its own after 2.2.0, and these work on 2.2.0
# too. bootstrap.sh takes the same steps on the host. Not `pi install`: it
# registers the checkout as a package, and pi would load the extension twice,
# from there and from the link below. No mcp.json and no settings.json: a
# container is given the host's, read-only.
RUN cd ${PI_ENSEMBLE_DIR} && bash build.sh standard
# The prompts lean starts its seats with.
RUN for role in developer explore adversarial-developer code-review-specialist; do \
      test -s "${PI_ENSEMBLE_DIR}/dist/prompts/standard/$role.md" \
      || { echo "base: ${PI_ENSEMBLE_DIR}/dist/prompts/standard/$role.md is missing or empty: lean starts its $role with it, and pi-rukas's build.sh did not write it" >&2; exit 1; }; \
    done
# The bundles a child loads in aot mode. Without them aot falls back to
# compiling the TypeScript, 15 s per child, so a missing bundle fails the build
# here instead. build:aot touches .built only after its last bun build, so the
# marker is what proves every bundle is there: a build that died halfway leaves
# none.
RUN cd ${PI_ENSEMBLE_DIR}/extension && bun run build:aot
RUN test -f ${PI_ENSEMBLE_DIR}/extension/aot/.built \
 || { echo "base: no aot bundles: the pi-rukas followed is too old to build them (v0.16.11 or later)" >&2; exit 1; }
# For a pi that discovers extensions by scanning its agent dir, such as the
# session of `tehas dev`: it loads the bundles too. A cycle's children start
# with --no-extensions and load only what --extension names, which
# PI_ENSEMBLE_CHILD_EXTENSION_LOAD points at the bundles. Explicit source paths
# still compile: that is development.
RUN mkdir -p "$HOME/.pi/agent/extensions" \
 && ln -sfn ${PI_ENSEMBLE_DIR}/extension/aot "$HOME/.pi/agent/extensions/pi-rukas" \
 && test "$(readlink -f "$HOME/.pi/agent/extensions/pi-rukas")" = ${PI_ENSEMBLE_DIR}/extension/aot
# The skills, where pi finds them. The review passes of 2.2.0 read theirs here;
# a later pi-rukas reads them from its own checkout.
RUN mkdir -p "$HOME/.pi/agent/skills" \
 && for skill in ${PI_ENSEMBLE_DIR}/skill/*/; do ln -s "${skill%/}" "$HOME/.pi/agent/skills/" || exit 1; done \
 && test -s "$HOME/.pi/agent/skills/code-review-security/SKILL.md"
RUN test ! -e "$HOME/.pi/agent/npm/node_modules/pi-mcp-adapter" \
 && test ! -e "$HOME/.pi/agent/extensions/pi-mcp-adapter"

USER root
RUN ln -sf ${PI_ENSEMBLE_DIR}/bin/pi-rukas-headless /usr/local/bin/pi-rukas-headless \
 && pi-rukas-headless --capabilities > /tmp/caps.json && jq -e .schemaVersion /tmp/caps.json >/dev/null && rm -f /tmp/caps.json

USER vscode
RUN mkdir -p /home/vscode/.pi/agent/sessions /home/vscode/.pi/agent/ensemble-runs /home/vscode/.pi/agent/review-state \
             /home/vscode/.vipune /home/vscode/.cache /home/vscode/.bun /home/vscode/.cargo
USER root
RUN mkdir -p /commandhistory && chown vscode:vscode /commandhistory
COPY --chown=vscode:vscode .devcontainer/entrypoint.sh /usr/local/bin/pi-rukas-entrypoint
RUN chmod +x /usr/local/bin/pi-rukas-entrypoint

# Everyday tools an agent may reach for: what the devcontainer base had on its
# PATH, less man pages, zsh, gettext tooling, glab and the VS Code helpers, and
# a few common ones neither image had.
RUN for try in 1 2; do \
      apt-get update -o Acquire::Retries=5 \
      && apt-get install -y -o Acquire::Retries=5 --no-install-recommends \
        rsync lsof strace iproute2 net-tools psmisc zip bsdextrautils gettext-base \
        vim-tiny nano htop ncdu sq \
        zstd p7zip-full gawk yq sqlite3 bc dnsutils netcat-openbsd iputils-ping git-lfs tmux \
      && break; \
      [ "$try" = 1 ] || exit 1; \
      echo "base: apt failed, trying once more in 30 seconds" >&2; \
      rm -rf /var/lib/apt/lists/*; sleep 30; \
    done \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /workspace
ENV PI_ENSEMBLE_SANDBOX_MODE=1
# A child pi loads pi-rukas from the bundles built above, not from its
# TypeScript. An instance setting of the same name wins.
ENV PI_ENSEMBLE_CHILD_EXTENSION_LOAD=aot
ENTRYPOINT ["/usr/bin/tini", "-s", "--", "/usr/local/bin/pi-rukas-entrypoint"]
CMD ["pi"]
