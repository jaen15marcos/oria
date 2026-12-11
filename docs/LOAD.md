# Many people at once: how it was tested, what it found, what it holds

Written 2026-12-11 (LOG #105 to #112). Two kinds of test: race tests in the server's own suite, which fire requests at the same moment and check what was stored; and a load run against a release build, which drives many simulated people through their real flows and checks that nobody ever sees someone else's data.

## How to run it

```sh
# The race tests are part of the suite:
cargo test -p http@0.1.0 concurrency_tests

# The load run: a release server on 127.0.0.1:8080 with a migrated database, and the stand-in
# model (node docs/sim/stand-in-model.mjs good) on 127.0.0.1:9911. Then:
node docs/sim/load.mjs --users 400 --seconds 30 --concurrency 100 --signups 8
```

Each simulated person signs up, answers the ten questions, adds a CV as text, and then until the time is up looks at their matches, keeps or turns down roles, says they applied and moves the stage, picks a CV format and edits their details, and sometimes acts for a company and writes roles. Every answer is checked against what that person did. At the end each of them asks for other people's postings and companies directly, and requests are sent with no session and with a forged one. The run prints each endpoint's latency and statuses and a `SUMMARY` line, and exits 1 on any 5xx, timeout or answer with someone else's data. A 503 "busy" is the server shedding load on purpose and is counted, not failed.

## What it found and what was done (all fixed at the cause, each with a test)

| Found | How it showed | Fixed by |
|---|---|---|
| Two people claiming the same new company at once | 500 | One insert makes the company; the other waits for it and uses it (#108) |
| The first application for a role sent from two tabs at once | 500 | The same (#108) |
| The limits of 3 companies a person and 200 postings a company | 10 companies made from one person's 10 requests at once | The count is checked under a lock per owner (#108) |
| A change of stage stamped with the time its request began | A tab that waited for the lock sorted before the change it followed | Stamped when it is written (#108) |
| Every password hash in a thread of its own (about 19 MiB each) | 200 sign-ups at once: 2,955 MB and 202 threads | One hash per core at a time; a long wait answers 503 busy: 90 MB and 6 threads, and faster (#105) |
| The database pool at the library's default | 10 connections; a request waited 30 s for one, then 500 | 20 by default (`APP_DATABASE_MAX_CONNECTIONS`), a wait of 5 s at most (`APP_DATABASE_WAIT_SECONDS`), then 503 busy with Retry-After (#105) |
| Two workers would tick at the same time | Three senders at once wrote one person's reminder three times | One worker leads, another stands by; a reminder or a summary is claimed before it is written (#109) |
| Matching ran one person after another in the worker | At thousands of people a daily pass takes hours | Eight at once (#109) |
| The spending ceilings summed every model call of the month before each call | 8 ms per call at 7,809 calls, 283 ms at 390,000 | Running totals, two lookups (#107) |
| Nine foreign keys with no index | Deleting an account read every email ever written; an employer's dashboard read every application | An index each, and a test that every foreign key has one (#110) |
| Six tabs refreshing one person's matches | The model asked six times about the same roles | One run at a time for a person in a server: one call (#111) |
| Five round trips per request to check the session | | One function call (#106). The gain was small: see below |

## Results on this machine

A 2-core, 8 GB sandbox, with the server, PostgreSQL 18 and the load generator on the same cores: these are a floor, not what a production host gives. Release build, stand-in model.

| People | At once | Requests a second | p50 | p95 | p99 | Errors | Mix-ups |
|---|---|---|---|---|---|---|---|
| 400 | 25 | 985 | 23 ms | 49 ms | 79 ms | 0 | 0 |
| 400 | 50 | 1,091 | 42 ms | 79 ms | 125 ms | 0 | 0 |
| 400 | 100 | 940 | 98 ms | 176 ms | 301 ms | 0 | 0 |
| 400 | 200 | 1,101 | 166 ms | 284 ms | 442 ms | 0 | 0 |
| 300 | 100, for 3 minutes | 1,057 to 1,124 | 83 to 89 ms | 144 to 151 ms | 185 to 194 ms | 0 | 0 |

The 50 and 200 rows were measured at the end. The 25 and 100 rows were measured partway through, before the running totals of model spending and the per-person turn; at that point 200 at once gave 1,015 a second with p99 539 ms. Memory stayed between 76 and 119 MB at every level, and flat (99 to 107 MB) over the three minutes, while the database grew to 5,255 people and 24,564 postings.

**Squeezed on purpose.** With 3 database connections and 300 people at once: 848 requests a second, no error, slowest 1.6 s. With 1 connection and 500 at once: 418 a second, 198 requests answered 503 busy, no 500, no timeout, no mix-up, and normal answers again as soon as the load dropped.

**Where the time goes.** Throughput stays near 1,000 a second whatever the number of people: the machine's two cores are full (PostgreSQL about 110%, the server about 37%, the load generator about 34%). Latency then grows with the queue, as it should. The costliest call is `POST /matches/refresh`, which the home screen makes on every visit: about twice a plain read (57 vs 35 ms at 50 at a time), because it works out every candidate role again even when nothing has changed since the last run.

## What is not done, and why

- **Refreshing matches when nothing changed** still works the candidates out again. Skipping it needs a change marker that stays right while postings are being written (a marker taken before another transaction commits misses that transaction's postings), or a window of a few minutes in which a new posting is not yet shown. Either is a decision with a trade-off, not a quick fix: recorded as the next performance step.
- **Two web instances** can still ask the model twice for one person if two tabs reach different instances at the same moment. The result is right; it costs a second call.
- **A limit per network address** (step 43) waits on D-18: behind a balancer every request comes from the balancer's address, so a limit in the product needs to know which header to trust.
- **Not measured**: a real host, a real model (its latency dominates a match run; the stand-in answers at once), the worker under a real day's volume, and PostgreSQL tuned for production.
