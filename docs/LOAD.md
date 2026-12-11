# Many people at once: how it was tested, what it found, what it holds

Written 2026-12-11 (LOG #105 to #114). Two kinds of test: race tests in the server's own suite, which fire requests at the same moment and check what was stored; and a load run against a release build, which drives many simulated people through their real flows and checks that nobody ever sees someone else's data.

## How to run it

```sh
# The race tests are part of the suite:
cargo test -p http@0.1.0 concurrency_tests

# The load run: a release server on 127.0.0.1:8080 with a migrated database, and the stand-in
# model (node docs/sim/stand-in-model.mjs good) on 127.0.0.1:9911. Then:
node docs/sim/load.mjs --users 400 --seconds 30 --concurrency 100 --signups 8

# Two servers on 8080 and 8081: each request goes to one of them at random.
node docs/sim/load.mjs --base http://127.0.0.1:8080,http://127.0.0.1:8081 --users 300 --concurrency 100
```

Each simulated person signs up, answers the ten questions, adds a CV as text, and then until the time is up looks at their matches, keeps or turns down roles, says they applied and moves the stage, picks a CV format and edits their details, and sometimes acts for a company and writes roles. Every answer is checked against what that person did. At the end each of them asks for other people's postings and companies directly, and requests are sent with no session and with a forged one. The run prints each endpoint's latency and statuses and a `SUMMARY` line, and exits 1 on any 5xx, timeout or answer with someone else's data, including a stranger's request or one with no or a forged session that is answered with success; every problem counts towards the exit, even past the 400 it lists. A 503 "busy" is the server shedding load on purpose and is counted, not failed.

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
| The database restarting under load | 12 of 43,911 requests answered 500, an alert each | A broken connection, a database shutting down or starting, or no connection slot left answers 503 busy; the app asks a read or a PUT or DELETE again once, about a second later, and never sends a POST twice (#114) |
| A worker asked to stop finished its whole pass first | 33 s after the stop signal, and minutes on a long pass | It stops between boards, CVs, people and emails; what was started finishes (#113) |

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

**More than one of each.** Two servers behind random balancing, 300 people at 100 at once: 1,045 requests a second, p99 236 ms, no error, no mix-up; a session made on one server works on the other. Two workers: the first leads and the second logs that it stands by; when the leader was stopped, the standby took the lead at its next check, within a minute.

**The database restarted under load.** PostgreSQL restarted (fast mode) 10 s into a run of 200 people at 50 at once; it was back in 0.35 to 0.51 s. Before: 12 answers of 500. After: no 500, 19 answers of 503 busy, which the app asks again, no mix-up, and the server carried on without being restarted; a run straight after had no error.

**The model slow or failing, under load.** 100 people at 50 at once with the stand-in model answering every call after 20 s: each match refresh waited 20 to 40 s, and every other request kept its usual speed (p50 32 to 57 ms), with no busy answer, error or mix-up, so a waiting model call holds no database connection. With the model failing every call: no error, refreshes answered with reasons written from the facts (p99 192 ms overall), the breaker opened, all 100 CVs queued for the worker to read later, and the model's error text never reached the log.

**Stopping a worker.** Asked to stop while reading job boards: out in 0.2 s. Asked to stop 3 s into matching 6,211 people: 2,283 done when the signal came, 2,295 when it exited 0.11 s later (the runs already going finished), no error and no CV left half read. The next pass does the rest.

**Where the time goes.** Throughput stays near 1,000 a second whatever the number of people: the machine's two cores are full (PostgreSQL about 110%, the server about 37%, the load generator about 34%). Latency then grows with the queue, as it should. The costliest call is `POST /matches/refresh`, which the home screen makes on every visit: about twice a plain read (57 vs 35 ms at 50 at a time), because it works out every candidate role again even when nothing has changed since the last run.

## A realistic volume, and where a visit's time goes (2026-12-11, second pass)

The runs above were on an almost empty job index. Measured again from `c8e7324` on 20,000 open postings and 5,000 people with answers, CVs, matches and applications (`docs/sim/bench-seed.sql`), same 2-core sandbox, release build, stand-in model. Tools: `docs/sim/load.mjs` (300 people, 50 at once, 30 s; every answer checked), `docs/sim/measure.sh` (SQL statements, payload and median time of each key request), `docs/sim/render.mjs` (first render in Chrome on a phone connection: 9 Mbit/s, 170 ms round trip, CPU four times slower, cold cache, median of 5). One change at a time, the database seeded afresh before each run.

| | Before | After |
|---|---|---|
| Requests a second, 50 at once | 302 | 1,299 |
| p50 / p95 / p99 | 134 / 376 / 587 ms | 33 / 65 / 126 ms |
| `POST /matches/refresh` under load, p50 | 267 ms | 38 ms |
| `POST /matches/refresh` alone | 11 statements, 18.5 ms | 6 statements, 2.4 ms |
| 200 at once | not measured | 1,287 a second, p99 533 ms, no error |
| The script a visit downloads | 377 kB | 108 kB (Brotli) |
| A visit's transfer, cold cache | 449 kB | 165 kB |
| First render: matches | 1,665 ms | 1,220 ms |
| First render: applications | 1,702 to 2,210 ms | 1,255 ms |
| First render: your CV | 4,637 ms | 1,742 ms |
| First render: hiring | 1,716 ms | 1,346 ms |
| First render: first page, signed out | 1,733 ms | 1,349 ms |
| A visit while the model takes 20 s a call | 20 to 40 s | 10 s once, then at once |

No error, timeout or answer with someone else's data in any run. Other requests were 3 to 6 statements and about 2 ms each before and after: there is no query per row anywhere. `GET /today`, asked on every home visit, went from 6 statements to 3 (its four questions are one statement now).

**Three minutes without a pause** on the final build (400 people, 100 at once, 8 signing up): 268,153 requests, 1,465 a second, p50 65, p95 104, p99 138 ms, slowest 1,353 ms; no error, none turned away, none timed out, no answer with someone else's data, nothing logged as an error. The server's memory was 71 MB after the start and 84 MB at the end, with 223 files open at most on 3 threads: nothing grows with the work done.

**Kept, each found by a profile and measured alone:**

1. **A person's matches stand for five minutes** (`APP_MATCHES_FRESH_SECONDS`; LOG #121, settles D-40). One query, the candidates for a person, was 16 of the 18 ms of the refresh the home screen makes on every visit. New answers or a new CV are worked out at once; a closed role and what the person keeps or turns down are read fresh every time; a role published in those minutes shows on the next visit after them. 302 to 1,350 requests a second, p50 134 to 32 ms.
2. **The site is sent compressed** from Brotli and gzip copies made at build time (`web/scripts/compress.mjs`, run by `npm run build` as its `postbuild`; `ServeDir::precompressed_*`): no work per request, no new dependency. 449 to 165 kB a visit. At 9 Mbit/s the render time did not move (round trips and script time decide it), so this is kept for the data it saves and for slower lines.
3. **The first requests of a visit leave together** as the script starts (`askAhead` in `web/src/api.ts`) instead of one after the other once React has drawn: about 480 ms sooner on every view.
4. **Your CV: the eight small pages are laid out once.** All requests were done at 1.35 s and the screen showed at 4.0 s: 406 ms of layout for 769 nodes on a laptop, 2.7 s at a phone's speed, because the grids above the gallery sized their columns in several passes and each pass laid all eight pages out again (each sizes its type from its own width). One line of CSS (`container-type: inline-size` on the gallery): 36 ms, and screenshots at three widths are pixel for pixel the same.
5. **A person waits ten seconds at most for the model's reasons** (`AppState::model_patience`); then reasons from the facts, and the worker asks the model later.

**Tried and not kept:**

- *Long text out of the jobs rows* (`toast_tuple_target`): PostgreSQL only moves text out of rows over 2 kB, and these are about 1.1 kB; no change (12.6 against 11.7 ms).
- *An index on level and remote for open roles:* 10.2 against 18.8 ms with the values written into the query, but the server sends them as parameters, and then 24.0 against 21.5 ms: no gain.
- *Ids first, then the 30 rows:* 16.3 against 18.8 ms. Not worth a harder query now that it runs once in five minutes for a person.
- *Compressing API answers:* the largest a screen loads is under 2 kB; the longest lists a person can have (200 postings, 150 applications) are 34 and 44 kB, take 8 ms, and did not move the render time (1,235 against 1,232 ms). It needs new crates; not now.
- *Pages or batches for lists:* the same measurement: every list is bounded (30 matches, 200 postings a company) and none is slow to send or draw. The CV gallery, the one view where drawing everything at once hurt, is fixed at its cause.
- *Keeping sessions in memory:* one statement of about four per request, but a sign-out would then not be immediate. No.
- *gRPC or another binary protocol:* there are no calls between services to speed up: one binary, one database, and a browser that speaks JSON over HTTP.
- *A queue for more writes:* CV reading, tailored CVs, email and the daily runs already happen outside the request; what is left in it is small and must be read back at once.

The seed's descriptions compress more than real ones do, so real rows keep less text in line than these: the candidates query may be cheaper on real data than measured here. Not measurable here: a real host and network, a real model's latency, real phones.

## What is not done, and why

- **Refreshing matches when nothing changed** is settled: a run stands for five minutes (see the second pass above).
- **Two web instances** can still ask the model twice for one person if two tabs reach different instances at the same moment. The result is right; it costs a second call.
- **A limit per network address** is built (LOG #119, #120).
- **Not measured**: a real host, a real model (its latency dominates a match run; the stand-in answers at once), the worker under a real day's volume, and PostgreSQL tuned for production.
