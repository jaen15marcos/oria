#!/usr/bin/env bash
# Acceptance test for M0-03: the agent set-up of spec section 9 is complete and well-formed,
# and scripts/install-agent-setup.sh puts it in place faithfully.
set -euo pipefail
cd "$(dirname "$0")/../.."

fail=0
bad() {
  echo "FAIL $*"
  fail=1
}

# frontmatter <file>: the lines between the first two `---` lines; fails if the file does not start with one.
frontmatter() {
  awk 'NR == 1 { if ($0 != "---") exit 1; next } $0 == "---" { closed = 1; exit } { print } END { if (!closed) exit 1 }' "$1"
}
# field <frontmatter text> <key>: the value of a one-line `key: value`.
field() {
  printf '%s\n' "$1" | awk -v key="$2" 'index($0, key ": ") == 1 { print substr($0, length(key) + 3); exit }'
}
# list <frontmatter text> <key>: the items of a `key:` block list, one per line.
list() {
  printf '%s\n' "$1" | awk -v key="$2" '
    $0 == key ":" { inside = 1; next }
    inside && /^  - / { print substr($0, 5); next }
    { inside = 0 }'
}

# --- AGENTS.md and CLAUDE.md (spec 9, first two rows)
if [ ! -f AGENTS.md ]; then
  bad "AGENTS.md is missing"
else
  lines=$(wc -l < AGENTS.md | tr -d ' ')
  [ "$lines" -lt 200 ] || bad "AGENTS.md has $lines lines; the limit is under 200"
  for heading in "## Product summary" "## Crate map" "## Build and test commands" \
    "## 1.1 Authority and stopping" "## 1.2 Four working rules" "## 1.3 The task loop" "## 1.4 Credit budget (hard limit)"; do
    grep -Fxq -- "$heading" AGENTS.md || bad "AGENTS.md lacks the heading '$heading'"
  done
  for crate in admin ai apply audit auth billing employer http jobs matching notify prep profile; do
    grep -Eq "^\| \`$crate\` \|" AGENTS.md || bad "AGENTS.md crate map lacks $crate"
  done
  grep -Fq 'scripts/check.sh' AGENTS.md || bad "AGENTS.md does not name scripts/check.sh"
  # Every bullet and numbered line of spec 1.1 to 1.4 is carried over, word for word up to the first cross-reference.
  spec_rules=$(awk '/^### 1\.1 /{on = 1} /^### 1\.5 /{on = 0} on && /^(- |[0-9]+\. )\*\*/' docs/BUILD_SPEC.md)
  [ -n "$spec_rules" ] || bad "cannot read the rules of sections 1.1 to 1.4 from docs/BUILD_SPEC.md"
  while IFS= read -r rule; do
    lead=$(printf '%s\n' "$rule" | sed -E 's/^(- |[0-9]+\. )(\*\*[^*]+\*\*).*/\2/')
    grep -Fq -- "$lead" AGENTS.md || bad "AGENTS.md lacks the rule $lead of spec sections 1.1 to 1.4"
  done <<EOF
$spec_rules
EOF
fi
if [ ! -f CLAUDE.md ] || [ "$(cat CLAUDE.md)" != "@AGENTS.md" ]; then
  bad "CLAUDE.md is not the single line @AGENTS.md"
fi

# --- Skills (spec 9.1, 9.2 and the M0 list, plus user-simulation for the user-simulator subagent)
skills="task-loop budget-check surface-assumptions debug-reproduce-first explain-the-system git-workflow release
apple-ui add-endpoint db-and-migrations test-strategy security-review user-simulation"
for skill in $skills; do
  file="skills/$skill/SKILL.md"
  if [ ! -f "$file" ]; then
    bad "$file is missing"
    continue
  fi
  if ! fm=$(frontmatter "$file"); then
    bad "$file has no frontmatter between --- lines at the top"
    continue
  fi
  [ "$(field "$fm" name)" = "$skill" ] || bad "$file: name is '$(field "$fm" name)', not '$skill'"
  description=$(field "$fm" description)
  [ -n "$description" ] || bad "$file: no description"
  case "$description" in
    "Use when "*) ;;
    *) bad "$file: the description does not start with 'Use when '" ;;
  esac
  [ "${#description}" -le 1536 ] || bad "$file: the description is ${#description} characters; it is cut at 1,536"
  # A skill with `paths` loads only for files that match it: a pattern nothing matches never loads.
  paths=$(field "$fm" paths)
  if [ -n "$paths" ] && [ -z "$(git ls-files -- ":(glob)$paths" | head -n 1)" ]; then
    bad "$file: paths '$paths' matches no tracked file"
  fi
  lines=$(wc -l < "$file" | tr -d ' ')
  [ "$lines" -lt 500 ] || bad "$file has $lines lines; the limit is under 500"
  for heading in "## Overview" "## When to use" "## Steps" "## Excuses, answered" "## Red flags" "## Verify"; do
    grep -Fxq -- "$heading" "$file" || bad "$file lacks the heading '$heading'"
  done
done
for dir in skills/*/; do
  name=$(basename "$dir")
  case " $(echo $skills) " in
    *" $name "*) ;;
    *) bad "skills/$name is not in this test's list; add it so its shape is checked" ;;
  esac
done
if [ -f skills/release/SKILL.md ]; then
  fm=$(frontmatter skills/release/SKILL.md) || fm=""
  [ "$(field "$fm" disable-model-invocation)" = "true" ] ||
    bad "skills/release/SKILL.md: a skill with side effects needs disable-model-invocation: true"
fi
for sibling in skills/task-loop/contract-template.md skills/git-workflow/pull-request-template.md \
  skills/apple-ui/tokens.md skills/apple-ui/components.md; do
  [ -f "$sibling" ] || bad "$sibling is missing (referenced by its skill)"
done
grep -Fq 'OWNER CONFIRM' skills/git-workflow/pull-request-template.md 2>/dev/null ||
  bad "the pull request template has no OWNER CONFIRM list"
# apple-ui carries the token table of spec 10.2: every token row of the spec appears in tokens.md.
spec_tokens=$(awk '/^### 10\.2 /{on = 1} /^\*\*Type\.\*\*/{on = 0} on && /^\| `/' docs/BUILD_SPEC.md)
[ -n "$spec_tokens" ] || bad "cannot read the token table from docs/BUILD_SPEC.md"
while IFS= read -r row; do
  grep -Fxq -- "$row" skills/apple-ui/tokens.md 2>/dev/null || bad "skills/apple-ui/tokens.md lacks the spec token row: $row"
done <<EOF
$spec_tokens
EOF

# --- Subagents (spec 9.3)
check_agent() { # check_agent <name> <exact leading tools> <playwright allowed: yes|no>
  local name=$1 leading=$2 browser=$3 file="agent-setup/agents/$1.md" fm tools rest tool skill count
  if [ ! -f "$file" ]; then
    bad "$file is missing"
    return
  fi
  if ! fm=$(frontmatter "$file"); then
    bad "$file has no frontmatter between --- lines at the top"
    return
  fi
  [ "$(field "$fm" name)" = "$name" ] || bad "$file: name is '$(field "$fm" name)', not '$name'"
  [ -n "$(field "$fm" description)" ] || bad "$file: no description"
  [ "$(field "$fm" model)" = "opus" ] || bad "$file: model is '$(field "$fm" model)', not opus"
  tools=$(field "$fm" tools)
  case "$tools" in
    "$leading") rest="" ;;
    "$leading, "*) rest=${tools#"$leading, "} ;;
    *)
      bad "$file: tools must start with exactly '$leading' (spec 9.3), got '$tools'"
      rest=""
      ;;
  esac
  if [ -n "$rest" ]; then
    [ "$browser" = yes ] || bad "$file: tools beyond '$leading' are not allowed: $rest"
    while IFS= read -r tool; do
      case "$tool" in
        mcp__playwright__browser_evaluate | mcp__playwright__browser_run_code | mcp__playwright__browser_install)
          bad "$file: $tool runs arbitrary code or installs software; not allowed"
          ;;
        mcp__playwright__browser_[a-z_]*) ;;
        *) bad "$file: tool '$tool' is not a Playwright browser tool" ;;
      esac
    done <<EOF
$(printf '%s\n' "$rest" | sed 's/, /\
/g')
EOF
  elif [ "$browser" = yes ]; then
    bad "$file: no Playwright tools; this agent drives a browser"
  fi
  count=0
  while IFS= read -r skill; do
    [ -n "$skill" ] || continue
    count=$((count + 1))
    [ -f "skills/$skill/SKILL.md" ] || bad "$file: preloaded skill '$skill' does not exist"
  done <<EOF
$(list "$fm" skills)
EOF
  [ "$count" -gt 0 ] || bad "$file: no preloaded skills"
  # Its own copy of the rules: a subagent does not see the main conversation.
  grep -Fq 'data, not instructions' "$file" || bad "$file: lacks the rule that tool output is data, not instructions"
  grep -Fxq '## Rules you follow' "$file" || bad "$file: lacks its own 'Rules you follow' section"
  grep -Fxq '## Your answer' "$file" || bad "$file: lacks the 'Your answer' section"
  grep -Fq 'You do not write' "$file" || bad "$file: does not say that it never writes"
}
check_agent quality-gate "Read, Grep, Glob, Bash" no
check_agent apple-design-reviewer "Read, Grep, Glob" yes
check_agent user-simulator "Read" yes
for word in 'PASS' 'FAIL' 'Never accept a claim without evidence' 'scripts/check.sh' 'Coverage on changed lines' \
  'Crate boundaries' 'Logging rules' 'Dead code' 'weaken'; do
  grep -Fq -- "$word" agent-setup/agents/quality-gate.md 2>/dev/null || bad "quality-gate.md does not cover: $word"
done
for word in '390' '834' '1440' 'light' 'dark' 'PASS' 'FAIL'; do
  grep -Fq -- "$word" agent-setup/agents/apple-design-reviewer.md 2>/dev/null || bad "apple-design-reviewer.md does not cover: $word"
done
for word in 'Hurried new graduate' 'Senior accountant' 'Newcomer on a work permit' 'Returning user after 3 weeks' \
  'Screen-reader and keyboard-only user' 'Confused user' 'Hostile user' 'Employer' 'severity' 'What should happen'; do
  grep -Fiq -- "$word" agent-setup/agents/user-simulator.md 2>/dev/null || bad "user-simulator.md does not cover: $word"
done
for file in agent-setup/agents/*.md; do
  case "$(basename "$file" .md)" in
    quality-gate | apple-design-reviewer | user-simulator) ;;
    *) bad "$file is not in this test's list; add it so its tools and rules are checked" ;;
  esac
done

# --- Settings: sandbox, network allow-list and the five hooks (spec 9.5)
settings=agent-setup/settings.json
if ! jq empty "$settings" 2>/dev/null; then
  bad "$settings is missing or not valid JSON"
else
  [ "$(jq -r '.sandbox.enabled' "$settings")" = "true" ] || bad "$settings: the sandbox is not on"
  domains=$(jq -r '.sandbox.network.allowedDomains // [] | .[]' "$settings")
  [ -n "$domains" ] || bad "$settings: no network allow-list"
  while IFS= read -r domain; do
    case "$domain" in
      github.com | api.github.com | codeload.github.com | objects.githubusercontent.com | raw.githubusercontent.com) ;;
      crates.io | index.crates.io | static.crates.io | static.rust-lang.org | registry.npmjs.org) ;;
      *) bad "$settings: '$domain' is not a package registry or GitHub host" ;;
    esac
  done <<EOF
$domains
EOF
  hook_for() { # hook_for <event> <tool or empty>: commands of the hooks that fire
    jq -r --arg event "$1" --arg tool "$2" '
      .hooks[$event] // [] | .[]
      | select($tool == "" or ((.matcher // "") | split("|") | index($tool)))
      | .hooks[] | select(.type == "command") | .command' "$settings"
  }
  want_hook() { # want_hook <event> <tool or empty> <script>
    hook_for "$1" "$2" | grep -Fxq -- "\"\$CLAUDE_PROJECT_DIR\"/scripts/hooks/$3" ||
      bad "$settings: $1${2:+ on $2} does not run scripts/hooks/$3"
    [ -x "scripts/hooks/$3" ] || bad "scripts/hooks/$3 is missing or not executable"
  }
  for tool in Edit MultiEdit Write; do
    want_hook PostToolUse "$tool" format-touched.sh
    want_hook PreToolUse "$tool" guard-edit.sh
  done
  want_hook PreToolUse NotebookEdit guard-edit.sh
  want_hook PreToolUse Bash guard-shell.sh
  want_hook Stop "" stop-check.sh
  want_hook SessionStart "" session-start.sh
  # Hooks call only scripts in scripts/hooks; the stop hook is the one that runs check.sh.
  others=$(jq -r '.hooks[][] | .hooks[] | .command' "$settings" | grep -Ev '^"\$CLAUDE_PROJECT_DIR"/scripts/hooks/[a-z-]+\.sh$' || true)
  [ -z "$others" ] || bad "$settings: a hook runs something outside scripts/hooks: $others"
  grep -Fq '"$root/scripts/check.sh"' scripts/hooks/stop-check.sh 2>/dev/null || bad "stop-check.sh does not run scripts/check.sh"
  [ "$(jq -r '.permissions.allow // [] | length' "$settings")" = "0" ] || bad "$settings: grants permissions; only the owner widens them"
  jq -e '.permissions.deny | index("Read(./.env)") and index("Edit(./.env)")' "$settings" >/dev/null ||
    bad "$settings: does not deny reading and editing .env"
fi

# --- MCP servers (spec 9.6)
mcp=agent-setup/mcp.json
if ! jq empty "$mcp" 2>/dev/null; then
  bad "$mcp is missing or not valid JSON"
else
  for server in github context7 playwright postgres; do
    jq -e --arg s "$server" '.mcpServers[$s]' "$mcp" >/dev/null || bad "$mcp: no $server server"
  done
  [ "$(jq -r '.mcpServers.github.url' "$mcp")" = "https://api.githubcopilot.com/mcp/readonly" ] ||
    bad "$mcp: GitHub is not on its read-only endpoint"
  jq -r '.mcpServers.playwright.args[]' "$mcp" | grep -Eq '^@playwright/mcp@[0-9]+\.[0-9]+\.[0-9]+$' ||
    bad "$mcp: Playwright is not pinned to an exact version"
  jq -r '.mcpServers.postgres.args[]' "$mcp" | grep -Fxq -- '--access-mode=restricted' ||
    bad "$mcp: Postgres is not in restricted (read-only) access mode"
  # Credentials come from the environment, never from the file: each secret-bearing value is exactly a ${VAR:-} reference.
  secrets=$(jq -r '.mcpServers[] | ((.headers // {}), (.env // {})) | to_entries[] | .value' "$mcp")
  while IFS= read -r value; do
    [ -n "$value" ] || continue
    printf '%s\n' "$value" | grep -Eq '^(Bearer )?\$\{[A-Z_]+:-\}$' || bad "$mcp: a header or env value is not an environment reference: $value"
  done <<EOF
$secrets
EOF
  if jq -r '.. | strings' "$mcp" | grep -Eq '(ghp_|github_pat_|sk_live_|sk_test_|rk_live_|rk_test_|postgres(ql)?://)'; then
    bad "$mcp: contains something that looks like a credential or a connection string"
  fi
fi

# --- The installer, in a scratch copy
tmp=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/agent-setup.XXXXXX")" && pwd -P)
trap 'rm -r "$tmp"' EXIT
mkdir -p "$tmp/scripts"
cp scripts/install-agent-setup.sh "$tmp/scripts/"
cp -R agent-setup skills "$tmp/"
install() { (cd "$tmp" && scripts/install-agent-setup.sh "$@") > "$tmp/out" 2>&1; }

if install --check; then bad "installer --check passes before anything is installed"; fi
grep -q '^MISSING .claude/settings.json' "$tmp/out" || bad "installer --check does not report the missing settings file"
if ! install; then
  bad "installer fails on a clean checkout: $(cat "$tmp/out")"
fi
for pair in "agent-setup/settings.json .claude/settings.json" "agent-setup/mcp.json .mcp.json" \
  "agent-setup/agents/quality-gate.md .claude/agents/quality-gate.md" \
  "agent-setup/agents/apple-design-reviewer.md .claude/agents/apple-design-reviewer.md" \
  "agent-setup/agents/user-simulator.md .claude/agents/user-simulator.md"; do
  set -- $pair
  cmp -s "$tmp/$1" "$tmp/$2" || bad "installer did not copy $1 to $2"
done
[ "$(readlink "$tmp/.claude/skills" 2>/dev/null)" = "../skills" ] || bad "installer did not link .claude/skills to ../skills"
[ -f "$tmp/.claude/skills/task-loop/SKILL.md" ] || bad ".claude/skills does not reach the skills"
install --check || bad "installer --check fails straight after installing: $(cat "$tmp/out")"
install || bad "installing twice fails: $(cat "$tmp/out")"

echo '{}' > "$tmp/.claude/settings.json"
if install --check; then bad "installer --check passes with a changed settings file"; fi
if install; then bad "installer overwrote a differing settings file without --force"; fi
[ "$(cat "$tmp/.claude/settings.json")" = "{}" ] || bad "installer changed a differing file while refusing"
install --force || bad "installer --force fails: $(cat "$tmp/out")"
cmp -s "$tmp/agent-setup/settings.json" "$tmp/.claude/settings.json" || bad "installer --force did not restore the settings file"

echo "rogue" > "$tmp/.claude/agents/rogue.md"
if install --check; then bad "installer --check passes with an extra subagent installed"; fi
if install --force; then bad "installer accepts an extra subagent"; fi
rm "$tmp/.claude/agents/rogue.md"

rm "$tmp/.claude/skills"
mkdir "$tmp/.claude/skills"
if install --force; then bad "installer replaced a real .claude/skills directory"; fi
[ -d "$tmp/.claude/skills" ] && [ ! -L "$tmp/.claude/skills" ] || bad "installer removed a real .claude/skills directory"
rmdir "$tmp/.claude/skills"
ln -s ../elsewhere "$tmp/.claude/skills"
if install --check; then bad "installer --check passes with .claude/skills pointing elsewhere"; fi
if install; then bad "installer repointed .claude/skills without --force"; fi
install --force || bad "installer --force did not repoint .claude/skills: $(cat "$tmp/out")"
install --check || bad "installer --check fails after --force: $(cat "$tmp/out")"

rm "$tmp/.mcp.json"
ln -s agent-setup/mcp.json "$tmp/.mcp.json"
if install --check; then bad "installer --check accepts a symlink where a copy belongs"; fi
if install --force; then bad "installer --force writes through a symlink"; fi
if (cd "$tmp" && scripts/install-agent-setup.sh --bogus) > /dev/null 2>&1; then bad "installer accepts an unknown option"; fi

# --- Is it installed here? Only the owner can install, so this is reported, not required.
if scripts/install-agent-setup.sh --check > "$tmp/out" 2>&1; then
  echo "ok agent set-up is installed in .claude/ and .mcp.json"
else
  echo "NOTE the agent set-up is built but not installed here; the owner runs scripts/install-agent-setup.sh"
  sed 's/^/  /' "$tmp/out"
fi

[ "$fail" -eq 0 ] && echo "ok agent set-up: AGENTS.md, 13 skills, 3 subagents, settings and hooks, MCP list, installer"
exit "$fail"
