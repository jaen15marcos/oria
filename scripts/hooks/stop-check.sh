
#!/usr/bin/env bash
# Stop hook (spec 9.5): run scripts/check.sh; if it fails, the agent continues working.
# Exit 2 blocks the stop and shows stderr to the agent.
# Owner guard (2026-12-09): block a stop at most once per turn, so a check the
# agent cannot fix never keeps a session running and spending credit.
set -uo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd -P)
input=$(cat)
case "$input" in
  *'"stop_hook_active":true'*|*'"stop_hook_active": true'*)
    echo "Stop check already blocked once this turn; ending the session. Record what still fails in docs/STATUS.md." >&2
    exit 0 ;;
esac

# Check tools installed inside the repository by an agent session (docs/decisions/OPEN.md #7).
if [ -d "$root/.tools/bin" ]; then
  PATH="$root/.tools/bin:$PATH"
  export PATH
  for bin in "$root"/.tools/dl/*/llvm-tools-preview/lib/rustlib/*/bin; do
    if [ -x "$bin/llvm-cov" ] && [ -x "$bin/llvm-profdata" ]; then
      export LLVM_COV="$bin/llvm-cov" LLVM_PROFDATA="$bin/llvm-profdata"
    fi
  done
fi

if out=$("$root/scripts/check.sh" 2>&1); then
  exit 0
fi
{
  echo "scripts/check.sh failed. Do not stop: fix it, or revert, until it passes. Last lines:"
  printf '%s\n' "$out" | tail -n 40
} >&2
exit 2
