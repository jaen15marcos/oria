#!/usr/bin/env bash
# Rules for the container image (spec 7.10: multi-stage, minimal runtime image, non-root user),
# decided from the Dockerfile and .dockerignore without a Docker daemon. Each rule says what
# must be there, so anything else fails. scripts/image-smoke.sh builds and runs the image.
# Usage: scripts/image-lint.sh [Dockerfile] [.dockerignore] [ci workflow]
set -euo pipefail

root="$(dirname "$0")/.."
dockerfile=${1:-"$root/Dockerfile"}
ignore=${2:-"$root/.dockerignore"}
ci=${3:-"$root/.github/workflows/ci.yml"}

fail=0
bad() {
  echo "FAIL image: $*"
  fail=1
}

for file in "$dockerfile" "$ignore" "$ci"; do
  if [ ! -f "$file" ]; then
    echo "FAIL image: there is no $file"
    exit 1
  fi
done

# One line per instruction: "<stage number> <INSTRUCTION> <arguments>". Comments and blank
# lines go, continued lines are joined, the instruction is upper-cased (Docker ignores its
# case), runs of blanks become one space.
instructions=$(awk '
  /^[ \t]*#/ { next }
  { line = line $0 }
  /\\[ \t]*$/ { sub(/\\[ \t]*$/, " ", line); next }
  {
    gsub(/[ \t]+/, " ", line); sub(/^ /, "", line); sub(/ $/, "", line)
    if (line != "") {
      word = line; sub(/ .*/, "", word); rest = line; sub(/^[^ ]+ ?/, "", rest)
      word = toupper(word)
      if (word == "FROM") stage++
      print stage + 0, word, rest
    }
    line = ""
  }
' "$dockerfile")

# A parser directive can name another build front end (an image that is not pinned) or change
# how lines continue. None is needed, so none is allowed, wherever it stands.
if grep -Eiq '^[[:space:]]*#[[:space:]]*(syntax|escape|check)[[:space:]]*=' "$dockerfile"; then
  bad "a parser directive (# syntax=, # escape=, # check=) is not allowed"
fi

stages=$(printf '%s\n' "$instructions" | awk '$2 == "FROM"' | grep -c . || true)
[ "$stages" -ge 3 ] || bad "$stages stages, expected at least 3 (front end, binary, runtime)"
if printf '%s\n' "$instructions" | grep -q '^0 '; then
  bad "an instruction before the first FROM (an ARG there can change a base image)"
fi

# Every base image is named with its digest, so it cannot change under the same tag.
names=" "
while read -r _ _ image as name extra; do
  [ -n "${image:-}" ] || continue
  if ! printf '%s\n' "$image" | grep -Eq '^[a-z0-9][a-z0-9./_-]*(:[A-Za-z0-9._-]+)?@sha256:[0-9a-f]{64}$'; then
    bad "base image '$image' is not pinned with @sha256:<digest>"
  fi
  if [ -n "${as:-}" ]; then
    if [ "$(printf '%s' "$as" | tr a-z A-Z)" != "AS" ] || [ -z "${name:-}" ] || [ -n "${extra:-}" ]; then
      bad "FROM $image $as ${name:-} ${extra:-}: expected 'FROM <image>@sha256:<digest> [AS <name>]'"
    else
      names="$names$name "
    fi
  fi
done <<< "$(printf '%s\n' "$instructions" | awk '$2 == "FROM"')"

# The build images carry the versions CI checks with.
version_in_ci() { sed -n "s/^  $1: \"\([0-9.]*\)\"\$/\1/p" "$ci"; }
for pair in "node NODE_VERSION" "rust RUST_TOOLCHAIN"; do
  image=${pair% *}
  want=$(version_in_ci "${pair#* }")
  got=$(printf '%s\n' "$instructions" | awk -v image="$image" '$2 == "FROM" && index($3, image ":") == 1 { v = $3; sub(/^[^:]*:/, "", v); sub(/[-@].*/, "", v); print v }')
  if [ -z "$want" ]; then
    bad "$ci does not pin ${pair#* }"
  elif [ "$got" != "$want" ]; then
    bad "the $image build image is '${got:-missing}', CI pins $want"
  fi
done

# The builds are repeatable: from the lockfiles, optimised. A RUN is one whole command from a
# short list, so nothing can be chained onto it or slipped in beside it.
builds=0
installs=0
while read -r _ word rest; do
  case "$word" in
    ADD) bad "ADD $rest: use COPY (ADD fetches addresses and unpacks archives)" ;;
    RUN)
      if printf '%s\n' "$rest" | grep -Eq '^npm ci( --[a-z-]+)*$'; then
        installs=$((installs + 1))
      elif [ "$rest" = "npm run build" ]; then
        :
      elif printf '%s\n' "$rest" | grep -Eq '^cargo build( --[a-z-]+( [a-z0-9_-]+)?)*$'; then
        builds=$((builds + 1))
        case " $rest " in *" --locked "*) ;; *) bad "cargo build without --locked: $rest" ;; esac
        case " $rest " in *" --release "*) ;; *) bad "cargo build without --release: $rest" ;; esac
      else
        bad "RUN is not one of 'npm ci [flags]', 'npm run build', 'cargo build [flags]': $rest"
      fi
      ;;
  esac
done <<< "$instructions"
[ "$builds" -ge 1 ] || bad "no 'cargo build' in the Dockerfile"
[ "$installs" -ge 1 ] || bad "no 'npm ci' in the Dockerfile"

# The last stage is what runs. It only receives files from the earlier stages and settings.
users=0
entrypoints=0
commands=0
settings=" "
while read -r stage word rest; do
  [ "$stage" = "$stages" ] || continue
  case "$word" in
    FROM | EXPOSE | LABEL | WORKDIR) ;;
    COPY)
      from=$(printf '%s\n' "$rest" | sed -n 's/^--from=\([^ ]*\) .*/\1/p')
      case "$names" in
        *" ${from:-?} "*) ;;
        *) bad "runtime stage: 'COPY $rest' does not copy --from an earlier named stage" ;;
      esac
      ;;
    ENV) settings="$settings${rest%%[= ]*} " ;;
    USER)
      users=$((users + 1))
      user=$rest
      ;;
    ENTRYPOINT)
      entrypoints=$((entrypoints + 1))
      [ "$rest" = '["/app/app"]' ] || bad "runtime stage: ENTRYPOINT is '$rest', expected [\"/app/app\"]"
      ;;
    CMD)
      commands=$((commands + 1))
      [ "$rest" = '["web"]' ] || bad "runtime stage: CMD is '$rest', expected [\"web\"]"
      ;;
    *) bad "runtime stage: $word is not allowed there ($word $rest)" ;;
  esac
done <<< "$instructions"

if [ "$users" -ne 1 ]; then
  bad "runtime stage: $users USER instructions, expected exactly one"
elif ! printf '%s\n' "$user" | grep -Eq '^[1-9][0-9]*(:[1-9][0-9]*)?$'; then
  bad "runtime stage: USER is '$user', expected a numeric user (and group) that is not 0"
fi
[ "$entrypoints" -eq 1 ] || bad "runtime stage: $entrypoints ENTRYPOINT instructions, expected exactly one"
[ "$commands" -eq 1 ] || bad "runtime stage: $commands CMD instructions, expected exactly one"
for key in APP_BIND APP_STATIC_DIR; do
  case "$settings" in
    *" $key "*) ;;
    *) bad "runtime stage: ENV $key is not set" ;;
  esac
done

# The build context: everything is excluded, a short list comes back, and inside that list
# the things that never belong in an image are excluded again.
rules=$(grep -v '^[[:space:]]*#' "$ignore" | grep -v '^[[:space:]]*$' || true)
[ "$(printf '%s\n' "$rules" | head -n 1)" = "*" ] || bad "$ignore does not start by excluding everything ('*')"
last_include=0
number=0
while IFS= read -r rule; do
  number=$((number + 1))
  case "$rule" in
    '!Cargo.toml' | '!Cargo.lock' | '!crates' | '!web') last_include=$number ;;
    '!'*) bad "$ignore re-includes '${rule#!}', which is not one of Cargo.toml, Cargo.lock, crates, web" && last_include=$number ;;
  esac
done <<< "$rules"
for rule in '**/node_modules' '**/dist' '**/target' '**/.env*'; do
  at=$(printf '%s\n' "$rules" | grep -nxF -- "$rule" | tail -n 1 | cut -d: -f1 || true)
  if [ -z "$at" ] || [ "$at" -lt "$last_include" ]; then
    bad "$ignore does not exclude '$rule' after its last re-include"
  fi
done

[ "$fail" -eq 0 ] && echo "ok image: $stages stages, pinned base images, a locked build, a non-root runtime stage, a closed build context"
exit "$fail"
