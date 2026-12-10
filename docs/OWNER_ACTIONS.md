# Owner actions

Only what needs a human: accounts, passwords, payments, legal text, design taste. Agents add a line here when they need one, and do everything else themselves. Numbers are rows of `docs/decisions/LOG.md`. None of these blocks M1.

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
- #86, the product's name shows as "oria" on the sign-in screens (`web/src/brand.ts`) until you fix the name.

## Things only you can do

1. A model key (#74): in the Anthropic Console make a separate workspace for the product with a monthly spend limit and a key in it; store it with `security add-generic-password -a "$USER" -s oria-app-anthropic -w` and run `scripts/run-local.sh`. In production, the host's secret store as `APP_ANTHROPIC_API_KEY`. Without it, CVs wait as "queued" and reasons come from the facts. Ceilings: `APP_AI_USER_DAILY_USD`, `APP_AI_PRODUCT_MONTHLY_USD`.
2. Email sending: a domain with SPF, DKIM and DMARC, and a provider. Until then reminders (after 3 and 7 days away, #73) wait in the `emails` table as "held".
3. The test sets: label 50 to 100 cases each in `evals/cv-parse/` and `evals/ranking/` (drafts show the format).
4. Hosting for the two instances behind a balancer (spec 6.4), the product name and domain (spec 15.7). The server's database user must not be a superuser or have `BYPASSRLS`, or row-level security does nothing (#56).
5. To let agents read CI results: give the GitHub token "Actions: read" on this repository.
6. Everything else in spec section 15 (prices, waiver text, quotes, avatar art, test-set labels). M1 builds around each with a config value.
7. Before strangers can sign up: a limit on sign-ups and uploads per network address at the balancer. Each account can spend up to US$0.50 a day on the model, and the product stops at US$50 a month, so a flood of fake accounts cannot cost more than that, but it could use the month's budget up.
8. Wider coverage (#78): an Adzuna developer key (`APP_ADZUNA_APP_ID`, `APP_ADZUNA_APP_KEY`) and their agreement for commercial use; and a yes or no on reading Workday career sites (banks, telecoms, retailers).
9. Run one build loop at a time (`pgrep -fl "claude -p"` before starting `build.sh`).
