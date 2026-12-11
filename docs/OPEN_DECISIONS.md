# Decisions that are still open

Every decision that waits for the owner, in one place, as of 2026-12-11. Each row says what is in place until you decide, so nothing is blocked that does not have to be. "Blocks" names the steps of `docs/ROADMAP.md` that cannot be finished without the answer. Numbers after # are rows of `docs/decisions/LOG.md`. When you answer one, tell the agent in the session or write the answer in `docs/OWNER_ANSWERS.md`; the agent then removes the row here and records the answer in the log.

## Product and money

| ID | Decide | In place until you do | Where | Blocks |
|---|---|---|---|---|
| D-01 | The product's name and its domain | "oria", in one file (`web/src/brand.ts`) | spec 15.7, #86 | Launch |
| D-02 | Prices: the two monthly prices marked for confirmation (34.99 and 41.99), employer prices, the employers' daily search limit, referral amounts | Nothing is charged; billing is behind flags that are off | spec 5, 15.3 | M3, M5 |
| D-03 | Questions 6, 8 and 9 (their wording and options) and the progress bar that is "not empty, not even at the end" | Built as the spec's best reading | spec 15.1 | |
| D-04 | How old a posting may be and still be matched | 30 days (the spec said 14, which left common profiles with no match) | #84 | |
| D-23 | "Not for me": should it ask why, or stop showing that employer after a few? | It hides that one role for good, and can be undone at once | #92 | |
| D-24 | A saved role whose posting closes | It leaves the list, like any closed role | #92 | 39 |

## Legal and trust

| ID | Decide | In place until you do | Where | Blocks |
|---|---|---|---|---|
| D-05 | A privacy policy and terms of use; the fee-waiver text; the list of provinces | None. The first page's footer has no legal links. The facts a policy needs are in `docs/DATA_MAP.md` | spec 12, 15.5, #94 | Showing the first page to strangers; 41 |
| D-06 | The address for reports of security problems | `SECURITY.md` points to a private GitHub advisory | #94 | |
| D-07 | Keep a person's older CVs when they add a new one? | All are kept until the account is deleted; only the newest is used | `docs/DATA_MAP.md` | |
| D-08 | Remove closed postings after some time? | Kept, marked closed | `docs/DATA_MAP.md` | |
| D-09 | Backups: how often, kept how long, and in which country the data lives | None set up (nothing is deployed) | spec 7.10 | Launch |
| D-10 | The minimum age (16) and the consent rules for 16 and 17 year-olds where you launch | "I am 16 or older" at sign-up | #72 | Launch |
| D-11 | The public repository: it has no README and no licence. Without a licence nobody may reuse the code, which may be what you want; say so, or add one, or make the repository private | Public, no README, no licence | | |
| D-12 | Security defaults taken for you: sign-up says when an address already has an account (#53); five failed sign-ins lock an address for 15 minutes, so someone who knows an address can keep it locked (#54); a request with neither `Origin` nor `Sec-Fetch-Site` is let through (#49); HTTPS-only for a year (#46); inline `<style>` allowed for the sheet (#47); the database connection trusts the system's certificate authorities (#37) | As listed | the rows named | |

## The model and its cost

| ID | Decide | In place until you do | Where | Blocks |
|---|---|---|---|---|
| D-13 | The product's own model key (a separate Console workspace with a spend limit), the ceilings (US$0.50 a person a day, US$50 a month), the second model route, and the labels for the two test sets (50 to 100 cases each) | No key: CVs wait and reasons are written from the facts. The ceilings are config values | #74, spec 6.4, 15.4 | 35, 45 |
| D-14 | May ranking cost more per person so each match can show what the posting asks and what the CV shows (step 32)? | Reasons only: one sentence a match | `docs/ROADMAP.md` 32 | 32 |
| D-28 | The occupation codes, the list of cities, the fee-waiver answers and the fallback pay bands | Best readings, each a data file | #59, #60, #68 | |

## Design and words

| ID | Decide | In place until you do | Where | Blocks |
|---|---|---|---|---|
| D-20 | The typeface: keep Schibsted Grotesk (open licence), or license the reference's Graphik | Schibsted Grotesk, one file | #90 | |
| D-21 | The words of the first page, its headline, whether it may say how many employers are read, and any social links | Written by the review from what the product does today; no numbers, no links out | #90, `web/src/site/Landing.tsx` | |
| D-15 | How a tailored CV looks: one template to start with | Not built | spec 3.7 | 37 |
| D-22 | The list of quotes and the avatar art for the motivation layer | Not built; nothing is generated or scraped | spec 3.11, 15.6 | M4 |

## Applying

| ID | Decide | In place until you do | Where | Blocks |
|---|---|---|---|---|
| D-16 | For "prepare each one and I approve": should the kit include a short note to send with the CV, and in which tone? | Not built | spec 3.5 | 38 |
| D-17 | The stages of an application (suggested: prepared, sent, replied, interview, offer, closed) | The record is built with the suggested six, behind the flag `applications`, off (LOG #96). A different list is one migration | spec 3.9 | 39 |

## Sources of postings

| ID | Decide | In place until you do | Where | Blocks |
|---|---|---|---|---|
| D-25 | An Adzuna developer key and their agreement for commercial use; a yes or no on reading Workday career sites | Adzuna is built and off; Workday is not read; Indeed and LinkedIn cannot be read | #78 | |
| D-26 | Read Hacker News' monthly "Who is hiring?" thread and YC job posts for start-ups (an idea from dossier)? The posts are free text, so each needs a model call to read | Not read | #93 | |
| D-27 | Let a person use the product from Claude through a connector (an idea from dossier)? | Not built | #93 | After launch |

## Running it

| ID | Decide | In place until you do | Where | Blocks |
|---|---|---|---|---|
| D-18 | How many sign-ups and uploads one network address may make, and which balancer's header to trust for the address | No limit in the product; the model ceilings cap the cost of a flood | `docs/OWNER_ACTIONS.md` 7 | 43 |
| D-19 | The email provider and a sending domain with SPF, DKIM and DMARC | Emails wait in the `emails` table as "held"; none is sent | #73 | 44 |
| D-29 | Hosting: two instances behind a balancer, and a database user that is neither a superuser nor able to bypass row-level security | Runs locally only | spec 6.4, #56 | Launch |
| D-30 | Give the agents' GitHub token "Actions: read", so they can see CI results | They cannot | | |
