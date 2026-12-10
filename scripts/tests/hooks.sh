#!/usr/bin/env bash
# Acceptance test for M0-03: the five hooks of spec 9.5 behave as the harness expects.
# Each hook is copied into a scratch repository and fed the JSON the harness sends on stdin.
# Exit 0 allows, exit 2 refuses (or, for the stop hook, keeps the agent working).
set -euo pipefail
cd "$(dirname "$0")/../.."

src="$PWD/scripts/hooks"
tmp=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/hooks.XXXXXX")" && pwd -P)
trap 'rm -r "$tmp"' EXIT
fail=0

repo="$tmp/repo"
hooks="$repo/scripts/hooks"
mkdir -p "$hooks" "$repo/migrations" "$repo/src" "$repo/docs"
for hook in guard-edit guard-shell format-touched stop-check session-start; do
  if [ ! -x "$src/$hook.sh" ]; then
    echo "FAIL scripts/hooks/$hook.sh is missing or not executable"
    exit 1
  fi
  cp "$src/$hook.sh" "$hooks/$hook.sh"
done

git -C "$repo" init --quiet --initial-branch=main
git -C "$repo" config user.email test@example.invalid
git -C "$repo" config user.name test
echo "create table a ();" > "$repo/migrations/0001_first.sql"
echo "fn main() {}" > "$repo/src/main.rs"
printf '[workspace.package]\nedition = "2024"\n' > "$repo/Cargo.toml"
git -C "$repo" add -A
git -C "$repo" commit --quiet -m base
echo "create table b ();" > "$repo/migrations/0002_new.sql"
ln -s migrations/0001_first.sql "$repo/alias.sql"
ln -s .env "$repo/settings.txt"

# run <hook> <json>: sets $status and $out (stdout and stderr together).
run() {
  status=0
  out=$(printf '%s' "$2" | "$hooks/$1.sh" 2>&1) || status=$?
}
expect() { # expect <wanted status> <label>
  if [ "$status" -ne "$1" ]; then
    echo "FAIL $2: exit $status, wanted $1"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}
edit() { jq -cn --arg p "$1" '{tool_name: "Edit", tool_input: {file_path: $p}}'; }
shell() { jq -cn --arg c "$1" '{tool_name: "Bash", tool_input: {command: $c}}'; }

# --- guard-edit.sh
for path in "$repo/.env" "$repo/.env.local" "$repo/.ENV" "$repo/web/.env.production" "$repo/settings.txt"; do
  run guard-edit "$(edit "$path")"
  expect 2 "guard-edit refuses ${path#"$repo"/}"
done
for path in "$repo/migrations/0001_first.sql" "$repo/src/../migrations/0001_first.sql" \
  "$repo/MIGRATIONS/0001_FIRST.sql" "$repo/alias.sql"; do
  run guard-edit "$(edit "$path")"
  expect 2 "guard-edit refuses the applied migration as ${path#"$repo"/}"
done
run guard-edit "$(jq -cn '{tool_name: "Edit", cwd: $c, tool_input: {file_path: "migrations/0001_first.sql"}}' --arg c "$repo")"
expect 2 "guard-edit refuses the applied migration by relative path"
for path in "$repo/migrations/0002_new.sql" "$repo/migrations/0003_not_yet.sql" "$repo/src/main.rs" \
  "$repo/src/new/deep/file.rs" "$repo/docs/environment.md"; do
  run guard-edit "$(edit "$path")"
  expect 0 "guard-edit allows ${path#"$repo"/}"
done
for json in '' 'not json' '{}' '{"tool_input":{"file_path":""}}' '{"tool_input":{"file_path":7}}'; do
  run guard-edit "$json"
  expect 2 "guard-edit refuses unreadable input '$json'"
done

# With no main branch, an existing migration cannot be shown to be unapplied: refused.
git -C "$repo" branch --quiet -m main trunk
run guard-edit "$(edit "$repo/migrations/0002_new.sql")"
expect 2 "guard-edit refuses an existing migration when there is no main branch"
run guard-edit "$(edit "$repo/migrations/0003_not_yet.sql")"
expect 0 "guard-edit allows a new migration when there is no main branch"
run guard-edit "$(edit "$repo/src/main.rs")"
expect 0 "guard-edit allows an ordinary file when there is no main branch"
git -C "$repo" branch --quiet -m trunk main

# --- guard-shell.sh
while IFS= read -r cmd; do
  run guard-shell "$(shell "$cmd")"
  expect 2 "guard-shell refuses: $cmd"
done <<'EOF'
git push --force
git push --force origin main
git push -f origin main
git push origin main -f
git push -uf origin main
git push --force-with-lease
git push --force-if-includes origin main
git push origin +main
git push --mirror
git -C /somewhere push --force
cd x && git push "--force"
/usr/bin/git push --force
rm -rf target
rm -r target
rm -fR target
rm -Rf target
rm --recursive target
rm target -r
rm "-rf" target
\rm -rf target
'rm' -rf target
sudo rm -rf /
ls; rm -rf target
true && rm -r a b
/bin/rm -rf target
find . -name '*.tmp' -delete
find target -type f -delete
git clean -fd
git clean -fdx
git clean -df
git clean -d -f
git clean -f
git -C crates clean -xfd
git clean -fdx && head -n 5 log
git clean -fd; git log -n 1
git clean -fd | sort -n
git clean -fd $(echo -n)
git clean -fd -e -n
git clean -fd # -n
head -n 1 log && git clean -fd
EOF
while IFS= read -r cmd; do
  run guard-shell "$(shell "$cmd")"
  expect 0 "guard-shell allows: $cmd"
done <<'EOF'
git push
git push origin main
git push -u origin task/M0-03-agent-setup
git push --follow-tags
git status
rm notes.txt
rm -f notes.txt
cargo fmt --all
cargo test --workspace --locked
git commit -m "perform a cleanup"
find . -name '*.rs'
ls -R crates
git clean -n
git clean -nd
git clean --dry-run -d
git clean -d -n && git status
EOF
run guard-shell "$(shell "$(printf 'echo one\nrm -rf target')")"
expect 2 "guard-shell refuses a recursive delete on a second line"
run guard-shell "$(shell "$(printf 'git clean -fd\nhead -n 5 log')")"
expect 2 "guard-shell refuses git clean when the -n belongs to a command on the next line"
for json in '' 'not json' '{}' '{"tool_input":{"command":7}}'; do
  run guard-shell "$json"
  expect 2 "guard-shell refuses unreadable input '$json'"
done

# --- format-touched.sh
printf 'fn   main( ) {  }\n' > "$repo/src/main.rs"
run format-touched "$(edit "$repo/src/main.rs")"
expect 0 "format-touched formats a Rust file"
if [ "$(cat "$repo/src/main.rs")" != "fn main() {}" ]; then
  echo "FAIL format-touched left src/main.rs unformatted: $(cat "$repo/src/main.rs")"
  fail=1
fi
printf 'fn main( {\n' > "$repo/src/broken.rs"
run format-touched "$(edit "$repo/src/broken.rs")"
expect 2 "format-touched reports a Rust file that does not parse"
printf 'if true; then\n' > "$repo/broken.sh"
run format-touched "$(edit "$repo/broken.sh")"
expect 2 "format-touched reports a shell syntax error"
printf 'echo ok\n' > "$repo/fine.sh"
run format-touched "$(edit "$repo/fine.sh")"
expect 0 "format-touched accepts a valid shell file"
printf '{"a": }\n' > "$repo/broken.json"
run format-touched "$(edit "$repo/broken.json")"
expect 2 "format-touched reports invalid JSON"
printf '{"a": 1}\n' > "$repo/fine.json"
run format-touched "$(edit "$repo/fine.json")"
expect 0 "format-touched accepts valid JSON"
printf 'fn   main( ) {  }\n' > "$tmp/outside.rs"
run format-touched "$(edit "$tmp/outside.rs")"
expect 0 "format-touched ignores a file outside the repository"
if [ "$(cat "$tmp/outside.rs")" != "fn   main( ) {  }" ]; then
  echo "FAIL format-touched changed a file outside the repository"
  fail=1
fi
run format-touched "$(edit "$repo/src/gone.rs")"
expect 0 "format-touched ignores a file that no longer exists"

# --- stop-check.sh
printf '#!/usr/bin/env bash\necho "all checks passed"\n' > "$repo/scripts/check.sh"
chmod +x "$repo/scripts/check.sh"
run stop-check '{"hook_event_name":"Stop","stop_hook_active":false}'
expect 0 "stop-check lets the agent stop when check.sh passes"
printf '#!/usr/bin/env bash\necho "FAIL the-broken-thing"\nexit 1\n' > "$repo/scripts/check.sh"
run stop-check '{"hook_event_name":"Stop","stop_hook_active":false}'
expect 2 "stop-check keeps the agent working when check.sh fails"
if ! printf '%s\n' "$out" | grep -q 'the-broken-thing'; then
  echo "FAIL stop-check does not show the output of the failing check"
  fail=1
fi
run stop-check '{"hook_event_name":"Stop","stop_hook_active":true}'
# The owner's guard (2026-12-09): a stop is blocked at most once per turn, so a check the agent
# cannot fix never keeps a session running and spending credit.
expect 0 "stop-check lets the second stop of a turn through while check.sh fails"
if ! printf '%s\n' "$out" | grep -q 'docs/STATUS.md'; then
  echo "FAIL stop-check does not say to record what still fails when it lets a second stop through"
  fail=1
fi
run stop-check '{"hook_event_name":"Stop","stop_hook_active": true}'
expect 0 "stop-check reads stop_hook_active with a space after the colon"
rm "$repo/scripts/check.sh"
run stop-check '{"hook_event_name":"Stop"}'
expect 2 "stop-check blocks when check.sh is missing"

# --- session-start.sh
run session-start '{"hook_event_name":"SessionStart"}'
expect 0 "session-start without docs/budget.md"
if ! printf '%s\n' "$out" | grep -q 'docs/budget.md is missing'; then
  echo "FAIL session-start does not say that docs/budget.md is missing"
  fail=1
fi
cat > "$repo/docs/budget.md" <<'EOF'
# Budget

| Date | Task | Cost (US$) | Running total (US$) | Note |
|---|---|---|---|---|
| 2026-12-09 | session start | | 0.00 | Owner's figure |
| 2026-12-09 | M0-01 | 3.00 est. | 3.00 est. | Build |
| 2026-12-09 | session start | | 41.37 | Owner's figure, with 99.99 in the note |
| 2026-12-09 | note only | | | A row with no total |
EOF
run session-start '{"hook_event_name":"SessionStart"}'
expect 0 "session-start with docs/budget.md"
for want in 'running total US\$41\.37 ' 'US\$70 ' 'US\$90 ' 'US\$95 '; do
  if ! printf '%s\n' "$out" | grep -Eq -- "$want"; then
    echo "FAIL session-start output lacks $want"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
done

# A hook is run by its first line: anything before the #! leaves the choice of shell to the caller.
for hook in "$src"/*.sh; do
  if [ "$(head -c 2 "$hook")" != "#!" ]; then
    echo "FAIL $hook does not begin with its #! line"
    fail=1
  fi
done
blank="$tmp/blank.sh"
printf '\n#!/usr/bin/env bash\n' > "$blank"
if [ "$(head -c 2 "$blank")" = "#!" ]; then
  echo "FAIL the first-line test accepts a file that begins with an empty line"
  fail=1
fi

[ "$fail" -eq 0 ] && echo "ok hooks: edit guard, shell guard, format, stop check, session start"
exit "$fail"
