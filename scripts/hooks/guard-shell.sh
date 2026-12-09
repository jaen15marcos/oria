#!/usr/bin/env bash
# PreToolUse hook for shell commands (spec 9.5): refuse force-push and recursive delete.
# Reads the harness JSON on stdin. Exit 2 refuses the command and shows stderr to the agent.
# This reads the literal command text. It is a seat belt against a careless command, not a
# security boundary: the sandbox and branch protection are. It errs towards refusing.
set -uo pipefail

refuse() {
  echo "refused by scripts/hooks/guard-shell.sh: $*" >&2
  exit 2
}

input=$(cat)
cmd=$(printf '%s' "$input" | jq -er '.tool_input.command | select(type == "string")' 2>/dev/null) ||
  refuse "cannot read the command from the hook input"

# Drop quotes and backslashes so a quoted or escaped flag reads like a plain one; one line.
flat=$(printf '%s' "$cmd" | tr -d "'\"\\\\" | tr '\n\t' '  ')
has() { printf '%s\n' "$flat" | grep -Eq -- "$1"; }

start='(^|[^[:alnum:]_-])'
end='([[:space:]]|$)'

if has "${start}git${end}" && has "${start}push${end}"; then
  if has "[[:space:]](--force[[:alnum:]-]*|--mirror|-[[:alnum:]]*f[[:alnum:]]*)([[:space:]=]|\$)" ||
    has "[[:space:]][+][^[:space:]]+"; then
    refuse "force-push is not allowed; history on the remote is never rewritten (spec 9.5)"
  fi
fi

if has "${start}rm[[:space:]]+([^;&|]*[[:space:]])?(-[[:alnum:]]*[rR][[:alnum:]]*|--recursive)${end}"; then
  refuse "recursive delete is not allowed; remove named files one at a time (spec 9.5)"
fi

if has "${start}find[[:space:]].*[[:space:]]-delete${end}"; then
  refuse "find -delete is a recursive delete; remove named files one at a time (spec 9.5)"
fi

# `git clean` deletes untracked (and with -x, ignored) files and directories and cannot be undone.
# Only a dry run is allowed.
if has "${start}git${end}" && has "${start}clean${end}"; then
  if ! has "[[:space:]](-[[:alnum:]]*n[[:alnum:]]*|--dry-run)${end}"; then
    refuse "git clean deletes untracked files and directories; only a dry run (-n) is allowed (spec 9.5)"
  fi
fi
exit 0
