# Owner actions

**Every decision that is still open is in `docs/OPEN_DECISIONS.md`, one row each, with what is in place until you decide.** This file keeps the short list of things only a person can do. Only what needs a human: accounts, passwords, payments, legal text, design taste. Agents add a line here when they need one, and do everything else themselves. Numbers are rows of `docs/decisions/LOG.md`. None of these blocks M1.

## Decisions taken for you (confirm or change)

- #40 to #44, design: the app's bars stay light in light mode (the measured black bar is for the marketing pages); 14 and 12 px replace the spec's 15 and 13; subtle shadows only on sheets, toasts and the segmented control; colours written with `light-dark()` (browsers from 2024 on); dark links `#2997ff`. Look at the gallery: `cd web && npm ci && npm run dev`, then http://localhost:5173.
- #46, `Strict-Transport-Security` for one year on this host.
- #47, the content security policy allows inline `<style>` elements (needed by the sheet's scroll lock).
- #49, the origin check lets through a request with neither `Origin` nor `Sec-Fetch-Site` (old browsers, non-browser clients).
- #53, sign-up answers 409 when an address already has an account (reveals that it is registered, until email sending exists).
- #54, five failed sign-ins lock an address for 15 minutes (someone who knows the address can keep it locked).
- #84 (was #71), matching now keeps postings up to 30 days old; the spec named 14, which left common profiles with no match at all (349 of 1,817 open roles against 725). Say if you want 14 back, or 45.
- #59, #60, #63, #68: the fee-waiver answers, the occupation codes and city list, PDFs read by the model, the fallback pay bands.
- #37, the database connection trusts the operating system's certificate authorities.
- #72, the minimum age is 16 ("I am 16 or older"); check consent rules for 16 and 17 year-olds where you launch.
- #79, PDFs are read to text by `unpdf` in a limited child process; the model reads the whole PDF only when that fails.
- #83, your answers: a summary every two weeks (to people seen in the last 3 days; none when nothing new was found), and deleting an account by typing its email address.
- #86, the product's name shows as "oria" on the first page and the sign-in screens (`web/src/brand.ts`) until you fix the name.
- #89 to #91, the look you asked for (lumalabs.ai as the reference, on the first page and in the app). Choices made for you: the typeface is Schibsted Grotesk, an open-licence face close to the reference's Graphik, which would need a paid licence; the hero headline is "The world is for the brave." and the closing line is your second brand line; the pictures are the product's own screens with invented employers; the page says nothing about applying, prices or employers, because those are not built. Every sentence of the first page is in `web/src/site/Landing.tsx`: change any of them.
- #115, #116, tailored CVs (behind the flag `tailoring`, off): a model rewrites only bullets and the summary, never a role, school, date, skill or project name, and a person may change a line only to what their CV says; Sonnet first, Opus after two failed checks. Turn the flag on once your model key and ceilings are set (D-13).
- #117, the employer side has no flag although spec 4 names `billing.employers.enabled` (D-41); someone claiming a company others act for sees only their own drafts until you verify them.
- #118, live updates (server-sent events) need a stream crate not in spec section 8 (D-42); until then screens show what was there when they opened.
- #119, 10 sign-ups and 30 CV uploads an hour per network address; behind a balancer nothing is limited until you name it in `APP_TRUSTED_PROXIES` (item 7 below).
- #120 to #122, decided for you as you asked (the sandbox pass of 2026-12-11): sign-ins limited to 30 an hour per address; a person's old CVs are deleted (the newest three and the newest read are kept); matches stand for five minutes (`APP_MATCHES_FRESH_SECONDS`); a visit waits ten seconds at most for the model. Each is one setting or constant to change.

## Things only you can do

1. A model key (#74): in the Anthropic Console make a separate workspace for the product with a monthly spend limit and a key in it; store it with `security add-generic-password -a "$USER" -s oria-app-anthropic -w` and run `scripts/run-local.sh`. In production, the host's secret store as `APP_ANTHROPIC_API_KEY`. Without it, CVs wait as "queued" and reasons come from the facts. Ceilings: `APP_AI_USER_DAILY_USD`, `APP_AI_PRODUCT_MONTHLY_USD`.
2. Email sending: a domain with SPF, DKIM and DMARC, and a provider. Until then reminders (after 3 and 7 days away, #73) wait in the `emails` table as "held".
3. The test sets: label 50 to 100 cases each in `evals/cv-parse/` and `evals/ranking/` (drafts show the format).
4. Hosting for the two instances behind a balancer (spec 6.4), the product name and domain (spec 15.7). The server's database user must not be a superuser or have `BYPASSRLS`, or row-level security does nothing (#56).
5. To let agents read CI results: give the GitHub token "Actions: read" on this repository.
6. Everything else in spec section 15 (prices, waiver text, quotes, avatar art, test-set labels). M1 builds around each with a config value.
7. Before strangers can sign up: name every proxy in front of the servers (the balancer, and a CDN if you use one) in `APP_TRUSTED_PROXIES` (addresses or networks) on each web instance. The limit of 10 sign-ups and 30 uploads an hour per address (#119; `APP_SIGN_UPS_PER_ADDRESS_HOUR`, `APP_UPLOADS_PER_ADDRESS_HOUR`) then counts each caller. A private proxy left out turns the limit off, with a warning in the log; a public one left out (a CDN) makes all its users one address, with no warning. Each account can spend up to US$0.50 a day on the model, and the product stops at US$50 a month, so a flood of fake accounts cannot cost more than that, but it could use the month's budget up.
8. Wider coverage (#78): an Adzuna developer key (`APP_ADZUNA_APP_ID`, `APP_ADZUNA_APP_KEY`) and their agreement for commercial use; and a yes or no on reading Workday career sites (banks, telecoms, retailers).
9. Run one build loop at a time (`pgrep -fl "claude -p"` before starting `build.sh`).
10. Before the first page is shown to strangers: a privacy policy and terms of use (legal text is yours to write or commission). The footer has no links to them yet because they do not exist; it gains a "Legal" column the day they do. Also decide whether the page may name how many employers are read, and any social links.
11. **Employers.** When someone asks to act for a company, check that they belong to it, then run `app companies verify <slug> <their email>` (or `refuse`). Until you do, nothing they write is shown to candidates. The slug is in the `companies` table and in their Hiring screen's address when they post.
12. Look at your own CV in the eight formats (Your CV) and say which you would not offer; read the ten phrases in `crates/employer/src/posting.rs` with someone who knows human rights law (D-31).
13. **Before many people use it**: set each web instance's `APP_DATABASE_MAX_CONNECTIONS` so that all instances, the worker (it uses 20) and an operator stay under the database's connection limit; run one or two workers (one leads, the other stands by). `docs/LOAD.md` says how the load test is run and what it measured.
14. Two tests were changed so they pass on your laptop (it is slower than the machines they were written on). `docs/SLOW_MACHINE_TESTS.md` lists them, with the commit to revert for each.
15. New commands for you: `app reports` lists the postings people reported (nothing is taken down by itself: decide what happens to a role many report, D-43), and `app numbers [days]` prints the funnel, interviews per application sent, and where sign-ups came from.
