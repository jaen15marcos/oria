---
name: release
description: Use when the owner asks to release or deploy. Owner only - an agent never deploys to production. The order of a release - checks, migration, rolling deploy of one instance at a time, smoke test, rollback.
disable-model-invocation: true
---

# Release (owner only)

## Overview

A release puts `main` on the two production instances, one at a time, with a migration that both the old and the new version can run against. The owner runs it. An agent may prepare a release (checks, notes, a dry run against a throwaway database) and may never deploy to production, run a production migration, or hold a production credential (spec 1.1, 9.5).

## When to use

Only when the owner starts it by name. It is never loaded by the model on its own.

## Steps

What an agent may do when asked to prepare a release:

1. `scripts/check.sh` passes on the commit to release, and CI is green for it.
2. List the migrations since the last release. Each must be reversible and expand-then-contract (`db-and-migrations`): the previous version of the code must work against the new schema. Run them up, down and up again on a copy of the schema in a throwaway PostgreSQL.
3. Write the release notes: tasks included, migrations, flags that change, OWNER CONFIRM items still open, and the rollback step for each migration.
4. Confirm the section 12 switches are at the values the owner set. Never change one.

What the owner does:

5. Back up, and confirm point-in-time recovery is on.
6. Apply the expand migrations.
7. Drain instance A at the balancer, deploy, wait for `/readyz`, run the smoke test (sign in, load matches, health endpoints, one queue job), put it back.
8. Repeat for instance B.
9. Watch errors, queue age and spend for 30 minutes.
10. Contract migrations go in a later release, once no instance runs the old code.

Rollback: drain the bad instance, deploy the previous image, put it back. The expand-only schema means no migration has to be reversed to roll the code back.

## Excuses, answered

| Excuse | Answer |
|---|---|
| "The agent has the credentials in the environment, it can just deploy." | It must not have them, and it must not use them. Report that they are present. |
| "Both instances at once is faster." | Then there is no instance to fall back to. |
| "The migration is small, skip the down test." | A migration that cannot be reversed is found out during an incident. |

## Red flags

- A migration that drops or renames something the running code reads.
- A release with a section 12 switch changed and no owner instruction.
- Any production host name, key or connection string in an agent session.

## Verify

- Both instances answer `/healthz` and `/readyz` on the new version.
- The smoke test passed on each instance before the next was touched.
- No job was lost or run twice during the deploy (queue counts before and after).
