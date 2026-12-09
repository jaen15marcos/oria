#!/usr/bin/env bash
# Puts the agent set-up of spec section 9 where Claude Code reads it. Run by the owner:
# the development sandbox does not let an agent write its own configuration.
#
#   scripts/install-agent-setup.sh           install; refuses to overwrite a file that differs
#   scripts/install-agent-setup.sh --force   install; overwrites files that differ
#   scripts/install-agent-setup.sh --check   report whether the installed files are present and identical
#
# Canonical file                 Installed as
#   skills/                        .claude/skills (symlink to ../skills)
#   agent-setup/agents/*.md        .claude/agents/*.md
#   agent-setup/settings.json      .claude/settings.json
#   agent-setup/mcp.json           .mcp.json
set -euo pipefail
cd "$(dirname "$0")/.."

mode=install
case "${1:-}" in
  "") ;;
  --check) mode=check ;;
  --force) mode=force ;;
  *)
    echo "usage: scripts/install-agent-setup.sh [--check|--force]" >&2
    exit 2
    ;;
esac
[ "$#" -le 1 ] || {
  echo "usage: scripts/install-agent-setup.sh [--check|--force]" >&2
  exit 2
}

# "<source>|<destination>" pairs, one per line.
pairs="agent-setup/settings.json|.claude/settings.json
agent-setup/mcp.json|.mcp.json"
found=0
for agent in agent-setup/agents/*.md; do
  [ -f "$agent" ] || continue
  found=1
  pairs="$pairs
$agent|.claude/agents/$(basename "$agent")"
done
if [ "$found" -eq 0 ]; then
  echo "FAIL no subagent files in agent-setup/agents" >&2
  exit 1
fi
link=.claude/skills
link_target=../skills

problems=0
problem() {
  echo "$1"
  problems=1
}

# State of every destination: missing, same or differs.
while IFS='|' read -r src dst; do
  [ -f "$src" ] || {
    echo "FAIL $src is missing" >&2
    exit 1
  }
  if [ ! -e "$dst" ] && [ ! -L "$dst" ]; then
    [ "$mode" != check ] || problem "MISSING $dst (from $src)"
  elif [ -L "$dst" ] || ! cmp -s "$src" "$dst"; then
    [ "$mode" = force ] && [ ! -L "$dst" ] || problem "DIFFERS $dst (from $src)"
  fi
done <<EOF
$pairs
EOF

if [ -L "$link" ]; then
  [ "$(readlink "$link")" = "$link_target" ] || [ "$mode" = force ] || problem "DIFFERS $link points at $(readlink "$link"), not $link_target"
elif [ -e "$link" ]; then
  problem "DIFFERS $link is not a symlink; move it away by hand"
elif [ "$mode" = check ]; then
  problem "MISSING $link (symlink to $link_target)"
fi

# An installed subagent with no canonical file would run unreviewed.
for installed in .claude/agents/*.md; do
  [ -e "$installed" ] || [ -L "$installed" ] || continue
  [ -f "agent-setup/agents/$(basename "$installed")" ] || problem "EXTRA $installed has no file in agent-setup/agents"
done

if [ "$mode" = check ]; then
  if [ "$problems" -eq 0 ]; then
    echo "ok agent set-up is installed and identical to the canonical files"
  else
    echo "agent set-up is not installed as built: the owner runs scripts/install-agent-setup.sh"
  fi
  exit "$problems"
fi

if [ "$problems" -ne 0 ]; then
  echo "Nothing was written. Compare the files, then run again with --force, or remove the extra file." >&2
  exit 1
fi

mkdir -p .claude/agents
while IFS='|' read -r src dst; do
  cp "$src" "$dst"
  echo "installed $dst"
done <<EOF
$pairs
EOF
if [ -L "$link" ]; then
  rm "$link"
fi
ln -s "$link_target" "$link"
echo "installed $link -> $link_target"
echo "Done. Commit .claude/ and .mcp.json, then start a new session so the hooks load."
