---
name: db-and-migrations
description: Use when adding or changing a table, a column, an index, a query or a migration. sqlx patterns with bound parameters, the acting user on every query, row-level security on every user-data table, reversible expand-then-contract migrations, and testing a migration on a copy before it merges.
paths: crates/*/migrations/**
---

# Database and migrations

## Overview

One PostgreSQL database holds the data, the queue and the sessions. Two rules carry most of the safety: every query runs as an acting user under row-level security, and every migration is reversible and safe while two versions of the code are running.

## When to use

Any change under `crates/*/migrations/`, any new `sqlx` query, any new table or column.

## Steps

### Tables

1. UUIDv7 primary key; `created_at` and `updated_at` (`timestamptz`) on every table; UTC everywhere, displayed in the user's zone by the front end.
2. A table holding user data gets row-level security in the same migration that creates it: `ENABLE` and `FORCE ROW LEVEL SECURITY`, and a policy comparing the owner column with the per-transaction user setting. The application role is not the table owner and has no `BYPASSRLS`.
3. Append-only tables (`credits_ledger`, `audit_events`, `application_events`) grant `INSERT` and `SELECT` only; no `UPDATE` or `DELETE` for the application role.
4. Sensitive fields (self-identification, site passwords) are encrypted before they reach the database.

### Queries

5. `sqlx` with bound parameters only. Never build SQL with `format!` or string concatenation. `scripts/sql-lint.sh` (in `scripts/check.sh`) fails any query function whose SQL is not one string literal written at the call, and any `sqlx::` path that is not on its list; a task that needs a new path adds it to the list in `scripts/sql-lint.awk` and a case to `scripts/tests/sql-lint.sh` in the same change.
6. Every query function takes the acting user as its first argument, opens a transaction, sets the user for row-level security with `set_config(..., true)` (transaction-local), and filters by owner in the SQL as well. Both layers must hold.
7. Name the columns; no `SELECT *`.
8. Money and credits change inside one transaction with the thing they pay for (spend a credit and queue the submission together), under a unique key.

### Migrations

9. A new file per change, with an up and a down. **Never edit a migration that is on `main`**: it is applied. The edit hook refuses it. Write a new migration.
10. Expand, then contract. A release may add (table, nullable column, index built concurrently, new policy). Removing or renaming waits for a later release, after no instance runs code that reads the old shape. To rename: add the new column, write both, backfill, read the new, then drop the old in a later migration.
11. No long locks: add columns nullable or with a constant default; build indexes `CONCURRENTLY`; backfill in batches from a job, not in the migration.
12. Test on a copy: in a throwaway PostgreSQL, apply everything, run down for the new migration, run up again, and run the test suite. The previous commit's tests must also pass against the new schema (two-version safety).
13. Touching auth, billing or deletion data: ask the `migration-reviewer` subagent for reversibility, data loss and two-version safety.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "The function already filters by user, RLS is redundant." | The next query function may forget. Both layers must hold. |
| "It is only a typo in an old migration." | An applied migration is history. Editing it makes databases differ silently. New migration. |
| "The table is small, a lock is fine." | It is small today, and two instances are serving during the deploy. |
| "Down migrations are never used." | They are used in the incident when nothing else is going well. |
| "Renaming in one step is cleaner." | The other instance is still running the old code. |

## Red flags

- A user-data table with no policy in its creating migration.
- `format!`, `+` or `push_str` building SQL.
- A query function with no acting-user argument.
- `DROP`, `RENAME` or `ALTER ... TYPE` in the same release that stops using the thing.
- A diff that changes a migration file already on `main`.

## Verify

- The cross-user test: as user A, every query function returns nothing for user B's rows, and a raw `SELECT` as the application role with user A set returns none of B's rows.
- Up, down, up on a copy succeeds.
- `scripts/check.sh` passes.
