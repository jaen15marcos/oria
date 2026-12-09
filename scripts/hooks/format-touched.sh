#!/usr/bin/env bash
# PostToolUse hook for the editing tools (spec 9.5): format and lint the touched file.
# Reads the harness JSON on stdin. Exit 2 shows stderr to the agent so it fixes the file.
set -uo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd -P)
report() {
  echo "scripts/hooks/format-touched.sh: $*" >&2
  exit 2
}

input=$(cat)
path=$(printf '%s' "$input" | jq -r '.tool_input.file_path // empty' 2>/dev/null) || exit 0
[ -n "$path" ] && [ -f "$path" ] || exit 0

file="$(cd "$(dirname "$path")" && pwd -P)/$(basename "$path")"
case "$file" in
  "$root"/*) rel=${file#"$root"/} ;;
  *) exit 0 ;;
esac
case "$rel" in
  target/* | .tools/* | .git/* | */node_modules/*) exit 0 ;;
esac

case "$rel" in
  *.rs)
    edition=$(sed -n 's/^edition = "\([0-9]*\)"$/\1/p' "$root/Cargo.toml" 2>/dev/null | head -n 1)
    out=$(rustfmt --edition "${edition:-2024}" "$file" 2>&1) || report "rustfmt failed on $rel
$out"
    case "$rel" in
      crates/*/*)
        crate=${rel#crates/}
        crate=${crate%%/*}
        out=$(cargo clippy --manifest-path "$root/crates/$crate/Cargo.toml" --all-targets --locked -- -D warnings 2>&1) ||
          report "clippy failed on crate $crate
$(printf '%s\n' "$out" | tail -n 40)"
        ;;
    esac
    ;;
  *.sh)
    out=$(bash -n "$file" 2>&1) || report "shell syntax error in $rel
$out"
    if command -v shellcheck >/dev/null 2>&1; then
      out=$(shellcheck "$file" 2>&1) || report "shellcheck findings in $rel
$out"
    fi
    ;;
  *.json)
    out=$(jq empty "$file" 2>&1) || report "$rel is not valid JSON
$out"
    ;;
  web/*.ts | web/*.tsx | web/*.css)
    bin="$root/web/node_modules/.bin"
    if [ -x "$bin/prettier" ]; then
      out=$("$bin/prettier" --write "$file" 2>&1) || report "prettier failed on $rel
$out"
    fi
    case "$rel" in
      *.ts | *.tsx)
        if [ -x "$bin/eslint" ]; then
          out=$(cd "$root/web" && "$bin/eslint" "$file" 2>&1) || report "eslint findings in $rel
$out"
        fi
        ;;
    esac
    ;;
esac
exit 0
