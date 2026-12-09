#!/usr/bin/env bash
# PreToolUse hook for the editing tools (spec 9.5): refuse `.env*` files and applied migrations.
# Reads the harness JSON on stdin. Exit 2 refuses the edit and shows stderr to the agent.
# "Applied" means the migration exists on origin/main or main. Anything unreadable is refused.
set -uo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd -P)
refuse() {
  echo "refused by scripts/hooks/guard-edit.sh: $*" >&2
  exit 2
}
lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }

input=$(cat)
path=$(printf '%s' "$input" |
  jq -er '(.tool_input.file_path // .tool_input.notebook_path) | select(type == "string" and length > 0)' 2>/dev/null) ||
  refuse "cannot read the file path from the hook input"

case "$path" in
  /*) ;;
  *)
    cwd=$(printf '%s' "$input" | jq -r '.cwd // empty' 2>/dev/null)
    path="${cwd:-$root}/$path"
    ;;
esac

# A path with a `.` or `..` component is refused rather than interpreted.
case "$path/" in
  */../* | */./*) refuse "the path has a '.' or '..' component; give the direct path" ;;
esac

# Follow symlinks at the last component, then make the directory part physical.
target=$path
hops=0
while [ -L "$target" ]; do
  hops=$((hops + 1))
  [ "$hops" -le 40 ] || refuse "too many symlinks at $path"
  link=$(readlink "$target")
  case "$link" in
    /*) target=$link ;;
    *) target="$(cd "$(dirname "$target")" && pwd -P)/$link" ;;
  esac
done
dir=$(dirname "$target")
rest=$(basename "$target")
while [ ! -d "$dir" ]; do
  rest="$(basename "$dir")/$rest"
  dir=$(dirname "$dir")
done
dir=$(cd "$dir" && pwd -P) || refuse "cannot resolve $path"
target="${dir%/}/$rest"

for name in "$(basename "$path")" "$(basename "$target")"; do
  case "$(lower "$name")" in
    .env*) refuse "$name is an environment file; the agent never edits one (spec 1.1, 9.5)" ;;
  esac
done

# Applied migrations: compare with every migration file on the base branches.
bases=""
for ref in origin/main main; do
  if git -C "$root" rev-parse --verify --quiet "$ref^{commit}" >/dev/null 2>&1; then
    bases="$bases $ref"
  fi
done

target_lower=$(lower "$target")

if [ -z "$bases" ]; then
  case "$target_lower" in
    */migrations/*)
      [ ! -e "$target" ] ||
        refuse "cannot tell whether this migration is applied (no main branch found); write a new migration instead"
      ;;
  esac
  exit 0
fi

for ref in $bases; do
  while IFS= read -r -d '' file; do
    case "/$(lower "$file")" in
      */migrations/*) ;;
      *) continue ;;
    esac
    if [ "$target" -ef "$root/$file" ] || [ "$target_lower" = "$(lower "$root/$file")" ]; then
      refuse "$file is an applied migration (it is on $ref); write a new migration instead (spec 1.1, 7.3)"
    fi
  done < <(git -C "$root" ls-tree -r -z --name-only "$ref")
done
exit 0
