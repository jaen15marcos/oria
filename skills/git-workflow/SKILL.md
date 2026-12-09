---
name: git-workflow
description: Use when creating a branch, committing, opening a pull request, merging or pushing. One branch per task, small commits, the pull request template with the OWNER CONFIRM list, merge only after the quality gate says PASS, never force-push.
---

# Git workflow

## Overview

One branch per task, small commits that each say what changed and why, and a merge to `main` only after the gate says PASS. `main` is always deployable and its history is never rewritten.

## When to use

At step 2 of the task loop (branch), during the build (commits), and at step 6 (merge and push).

## Steps

1. **Branch** from an up-to-date `main`: `task/<id>-<two-or-three-words>`, for example `task/M0-03-agent-setup`.
2. **Commit small.** One logical step per commit. Subject: `<id>: <what changed>` in the imperative or present tense, under about 72 characters. A fix for a gate finding says so: `<id>: ... (quality gate finding)`. End the message with the attribution line the session gives.
3. **Stage by name.** `git add <paths>`, then read `git diff --cached` before committing. Never commit `.env*`, credentials, `target/`, `.tools/`, or anything a tool wrote that the task did not intend.
4. **Before review:** `scripts/check.sh` passes on the branch.
5. **Pull request** (when GitHub tooling is available; otherwise the merge commit message carries the same content). Use `pull-request-template.md` beside this file. The OWNER CONFIRM list is never omitted; write "None" if there are none.
6. **Merge** only on PASS: `git checkout main && git merge --no-ff task/<id>-... -m "Merge task/<id>-...: quality gate PASS"`.
7. **Ship commit** on `main`: `docs/STATUS.md` and `docs/budget.md`, subject `<id> shipped: status and budget`.
8. **Push** `main` with a plain `git push`. If it is rejected, fetch, look at what arrived, merge, run `scripts/check.sh` again, and push. Never `--force`, never `--no-verify`.

Applied migrations (any migration on `main`) are never edited; write a new one.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "One big commit is simpler." | The gate and the owner read the history. Small commits make a finding cheap to locate and revert. |
| "The push was rejected, force will fix it." | Force-push destroys someone's work and is refused by the hook. Fetch and merge. |
| "`git add -A` is quicker." | It is also how secrets and build output get committed. |
| "The gate will pass, I will merge now to save time." | Merge on PASS, not on a prediction. |

## Red flags

- A commit on `main` that is not a merge of a task branch or a ship commit.
- A merge whose message does not say the gate result.
- `--force`, `--no-verify`, `--amend` on a pushed commit, or `git reset --hard` on `main`.
- A diff that includes files outside the task's plan.

## Verify

- `git log --oneline --graph -n 12` shows the task commits, one merge and one ship commit.
- `git status --short` is empty and `git status -sb` shows `main` level with `origin/main`.
