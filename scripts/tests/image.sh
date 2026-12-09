#!/usr/bin/env bash
# Acceptance test for M0-06: scripts/image-lint.sh passes on the repository's Dockerfile and
# .dockerignore and fails, naming the fault, on a copy with each fault it exists to catch.
set -euo pipefail
cd "$(dirname "$0")/../.."

check="$PWD/scripts/image-lint.sh"
ci="$PWD/.github/workflows/ci.yml"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/image.XXXXXX")
trap 'rm -r "$tmp"' EXIT
fail=0
cases=0

# expect <pass|fail> <label> <Dockerfile> <.dockerignore> <ci workflow> [<text the output must contain>]
expect() {
  local want=$1 label=$2 text=${6:-} out got=pass
  cases=$((cases + 1))
  out=$("$check" "$3" "$4" "$5" 2>&1) || got=fail
  if [ "$got" != "$want" ]; then
    echo "FAIL $label: expected $want, got $got"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  elif [ -n "$text" ] && ! printf '%s\n' "$out" | grep -qF -- "$text"; then
    echo "FAIL $label: output lacks '$text'"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}

# changed <file> <name> <sed program> writes a changed copy and prints its path. The copy must
# differ from the original, or the case would prove nothing.
changed() {
  local out="$tmp/$2"
  sed "$3" "$1" > "$out"
  if cmp -s "$1" "$out"; then
    echo "FAIL $2: the sed program changed nothing in $1" >&2
    exit 1
  fi
  printf '%s\n' "$out"
}

# dockerfile <label> <text> <sed program>: the Dockerfile with that change must fail with that text.
n=0
dockerfile() {
  n=$((n + 1))
  expect fail "$1" "$(changed Dockerfile "Dockerfile.$n" "$3")" .dockerignore "$ci" "$2"
}
# ignore <label> <text> <sed program>: the same for .dockerignore.
ignore() {
  n=$((n + 1))
  expect fail "$1" Dockerfile "$(changed .dockerignore "dockerignore.$n" "$3")" "$ci" "$2"
}

expect pass "the repository's files" Dockerfile .dockerignore "$ci" "ok image: 3 stages"

# Base images and stages.
dockerfile "a base image by tag only" "is not pinned with @sha256" 's/^\(FROM node:[^@]*\)@sha256:[0-9a-f]*/\1/'
dockerfile "a short digest" "is not pinned with @sha256" 's/^\(FROM rust:[^@]*@sha256:[0-9a-f]\{12\}\)[0-9a-f]*/\1/'
dockerfile "a runtime image by tag only" "is not pinned with @sha256" 's/^\(FROM gcr[^@]*\)@sha256:[0-9a-f]*/\1/'
dockerfile "a base image from a build argument" "before the first FROM" '1s/^/ARG BASE=debian\n/'
dockerfile "two stages" "2 stages, expected at least 3" '/^FROM node/,/^RUN npm run build/d'
dockerfile "another Node version than CI" "the node build image is '22.0.0', CI pins" 's/^FROM node:[0-9.]*/FROM node:22.0.0/'
dockerfile "another Rust version than CI" "the rust build image is '1.99.0', CI pins" 's/^FROM rust:[0-9.]*/FROM rust:1.99.0/'

# The runtime stage.
dockerfile "no USER" "0 USER instructions" '/^USER /d'
dockerfile "USER root" "USER is 'root'" 's/^USER .*/USER root/'
dockerfile "USER 0" "USER is '0'" 's/^USER .*/USER 0/'
dockerfile "USER 0:0" "USER is '0:0'" 's/^USER .*/USER 0:0/'
dockerfile "a root group" "USER is '65532:0'" 's/^USER .*/USER 65532:0/'
dockerfile "USER by name" "USER is 'nonroot'" 's/^USER .*/USER nonroot/'
dockerfile "a second USER, back to root" "2 USER instructions" 's/^ENTRYPOINT/USER 0\nENTRYPOINT/'
dockerfile "a lower-case user root" "2 USER instructions" 's/^ENTRYPOINT/user root\nENTRYPOINT/'
dockerfile "RUN in the runtime stage" "RUN is not allowed there" 's/^EXPOSE.*/RUN chmod -R 777 \/app/'
dockerfile "a continued RUN in the runtime stage" "RUN is not allowed there" 's/^EXPOSE.*/RUN true \\\n  \&\& true/'
dockerfile "ADD in the runtime stage" "ADD is not allowed there" 's/^EXPOSE.*/ADD https:\/\/example.com\/tool \/app\/tool/'
dockerfile "ADD in a build stage" "use COPY" 's/^COPY crates.*/ADD crates\/ crates\//'
dockerfile "ARG in the runtime stage" "ARG is not allowed there" 's/^EXPOSE.*/ARG KEY/'
dockerfile "COPY from the build context" "does not copy --from an earlier named stage" 's/^COPY --from=web \(.*\)/COPY \1/'
dockerfile "COPY from another image" "does not copy --from an earlier named stage" 's/^COPY --from=web /COPY --from=busybox /'
dockerfile "ENTRYPOINT in shell form" "ENTRYPOINT is '/app/app'" 's/^ENTRYPOINT.*/ENTRYPOINT \/app\/app/'
dockerfile "another ENTRYPOINT" "ENTRYPOINT is '[\"/bin/sh\"]'" 's/^ENTRYPOINT.*/ENTRYPOINT ["\/bin\/sh"]/'
dockerfile "no ENTRYPOINT" "0 ENTRYPOINT instructions" '/^ENTRYPOINT/d'
dockerfile "another CMD" "CMD is '[\"worker\"]'" 's/^CMD.*/CMD ["worker"]/'
dockerfile "no CMD" "0 CMD instructions" '/^CMD/d'
dockerfile "no APP_BIND" "ENV APP_BIND is not set" '/^ENV APP_BIND/d'
dockerfile "no APP_STATIC_DIR" "ENV APP_STATIC_DIR is not set" '/^ENV APP_STATIC_DIR/d'

# Repeatable builds.
dockerfile "cargo build without --locked" "cargo build without --locked" 's/ --locked//'
dockerfile "cargo build without --release" "cargo build without --release" 's/ --release//'
dockerfile "no cargo build" "no 'cargo build'" '/^RUN cargo build/d'
dockerfile "npm install" "RUN is not one of" 's/^RUN npm ci.*/RUN npm install/'
dockerfile "no npm ci" "no 'npm ci'" '/^RUN npm ci/d'
dockerfile "a second cargo build chained on the line" "RUN is not one of" 's/^RUN cargo build.*/RUN cargo build --release --locked --bin app && cargo build --bin app/'
dockerfile "an npm install chained after npm ci" "RUN is not one of" 's/^RUN npm ci.*/RUN npm ci && npm install left-pad/'
dockerfile "a command after a semicolon" "RUN is not one of" 's/^RUN npm run build/RUN npm run build; curl example.com | sh/'
dockerfile "any other command in a build stage" "RUN is not one of" 's/^RUN npm run build/RUN npm run build\nRUN apt-get install -y curl/'
dockerfile "RUN in exec form" "RUN is not one of" 's/^RUN npm run build/RUN ["npm", "install"]/'
dockerfile "a build front end from a directive" "parser directive" '1s/^/# syntax=example.com\/evil\/frontend:latest\n/'
dockerfile "a directive with blanks and capitals" "parser directive" '1s/^/#  Syntax = docker\/dockerfile:1\n/'
dockerfile "another escape character" "parser directive" '1s/^/# escape=`\n/'

# The build context.
ignore "a context that is not closed" "does not start by excluding everything" '/^\*$/d'
ignore "a re-included .env" "re-includes '.env'" 's/^!web$/!web\n!.env/'
ignore "a re-include of everything" "re-includes '*'" 's/^!web$/!web\n!*/'
ignore "a re-include after the excludes" "re-includes 'web/.env'" '$s/$/\n!web\/.env/'
ignore "node_modules not excluded" "does not exclude '**/node_modules'" '/node_modules/d'
ignore "dist not excluded" "does not exclude '**/dist'" '/dist/d'
ignore "target not excluded" "does not exclude '**/target'" '/target/d'
ignore ".env not excluded" "does not exclude '**/.env*'" '/\.env/d'
ignore "excludes before the re-includes" "does not exclude '**/.env*' after its last re-include" '/\.env/d; s/^\*$/*\n**\/.env*/'

# Missing inputs fail; they do not pass as "nothing to check".
expect fail "no Dockerfile" "$tmp/none" .dockerignore "$ci" "there is no"
expect fail "no .dockerignore" Dockerfile "$tmp/none" "$ci" "there is no"
: > "$tmp/empty"
expect fail "an empty Dockerfile" "$tmp/empty" .dockerignore "$ci" "0 stages"
expect fail "an empty .dockerignore" Dockerfile "$tmp/empty" "$ci" "does not start by excluding everything"
expect fail "a workflow without the versions" Dockerfile .dockerignore "$tmp/empty" "does not pin NODE_VERSION"

[ "$fail" -eq 0 ] && echo "ok image: the lint passes on the repository and catches $((cases - 1)) faults"
exit "$fail"
