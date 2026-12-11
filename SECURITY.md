# Security

## Reporting a problem

If you find a way to read or change another person's data, to sign in as someone else, to make the product spend money, or to make it run something it should not, please tell us privately before telling anyone else.

- Write to **the address the owner sets here before launch** (`docs/OPEN_DECISIONS.md`, D-06). Until then, open a GitHub security advisory on this repository ("Report a vulnerability" under the Security tab), which is private.
- Say what you did, what happened and what you expected. A request and its answer are enough; you do not need a full exploit.
- Please do not test against other people's accounts, and do not run anything that floods the service.

We will answer within five working days, tell you what we found, and tell you when it is fixed.

## What is in place

This is a short map for a reviewer; the code and its tests are the authority.

- **Accounts:** passwords are stored as Argon2id hashes; sessions are random tokens of which only a hash is stored, in a cookie that scripts cannot read, for 30 days. Five failed sign-ins lock an address for 15 minutes.
- **Abuse:** one network address may make 10 sign-ups, 30 sign-ins and 30 CV uploads an hour (`limits.rs`; behind a balancer, name it in `APP_TRUSTED_PROXIES`); a directly reached address holds at most 64 connections, and a connection with nothing moving for five minutes is closed (`connections.rs`). A person's old CVs are deleted when a new one is added (the newest three and the newest one read are kept).
- **Links shown to people** (a company's website, a posting's apply link) are `https://` to a plain host name, with no user name before the host.
- **One person's data:** every table with personal data has row-level security in PostgreSQL; the server's database user cannot bypass it, and every request runs as the signed-in person.
- **Requests:** a request that changes something is refused when it comes from another origin. The content security policy allows scripts, styles, fonts and connections from our origin only.
- **Files people upload:** a CV is read in a separate process with limits on its time, memory and files; its text is treated as data, never as instructions, when it goes to a model.
- **What a model writes:** a reason is refused if it names an employer or a role that is not in the person's CV or the posting, or carries markup or a link.
- **Secrets:** none in the repository, a prompt, a log or a commit; the model key is a secret type that prints as `[REDACTED]`, and a test fails on any log line that carries one.
- **Money:** a ceiling per person per day and per month for the product stops model spending.

`docs/DATA_MAP.md` says what is kept, for how long, and what leaves the server.

## Attack rounds, 2026-12-11

Branch `review/hardening-2026-12-11`, from main `1428491` with `oria-tailored-cv-and-review.mbox` applied (`c8e7324`). `docs/sim/attack.mjs` plays an attacker against a sandbox server (20,000 postings, 5,000 people; `APP_TRUSTED_PROXIES=127.0.0.1` so it can speak as many addresses): 117 probes, each saying what a safe server does. Run it after any change to a route: `node attack.mjs <base>`, exit 1 on a finding. A normal person's rounds are the six-persona walkthrough, the accessibility scan and `cv-and-hiring.mjs` (all pass on the final build). `docs/sim/xss.mjs` fills an employer's company and posting and a person's CV and answers with markup that would run if any screen drew it as HTML, and opens each screen that shows them in Chrome: nothing ran, nothing was drawn as markup, no link led to a script.

| # | Round | Found | Severity | Reproduce | Fix | Regression test |
|---|---|---|---|---|---|---|
| 1 | 1 | One password tried on 40 accounts from one address was never slowed (the lockout is per account) | Medium | 40 `POST /auth/sign-in` for 40 addresses, one `X-Forwarded-For`: all 401 | Sign-ins counted per address, 30 an hour (`limits::Action::SignIn`) | `the_eleventh_sign_up_from_one_address...` (its sign-in part); attack probe |
| 2 | 1 | Every CV a person added was kept for ever, file and text: about 7 GB a day from one account | Medium | 12 `POST /profile/cv/text`; the download lists 12 | Adding a CV deletes older ones; the newest three and the newest one read stay | `old_cvs_are_deleted_but_never_the_newest_one_that_was_read`; attack probes (one after another, and ten at once) |
| 3 | 1 | A connection that never finished its request stayed open for ever; a process has about a thousand | Medium | Open a socket, send half a request head, wait | At most 64 connections for a directly reached address; closed after five idle minutes (`connections.rs`) | `one_address_holds_so_many_connections_and_the_next_is_closed`, `a_connection_with_nothing_moving_is_closed_and_one_in_use_is_not` |
| 4 | 1 | A zero byte in any text field was a 500 with an alert in the log (4 of 9 routes tried): alerts at will | Low | `PUT /cv` with `{"contact":{"name":"a\u0000b"}}` | PostgreSQL's own refusal (22021, 22P05) is answered 422 `invalid_text`, in the one place every handler's database errors pass | `a_cv_is_the_evidence_word_for_word_until_the_person_edits_it` (its zero-byte part); 108 hostile inputs in the attack |
| 5 | 1 | A company's website could be `https://shopify.com@evil.example` (it goes to evil.example) | Low | `POST /employer/companies` with that website: 201 | One check for every link shown to people (`employer::posting::is_public_link`) | `a_link_shown_to_people_is_https_to_a_plain_host_and_cannot_mislead`; attack probes |

Round 2 (accounts, fields nobody asked for, the server's own files, tailored CVs, what a count gives away) and round 3 (two lengths in one request, a megabyte of header, bodies built to cost, races) found nothing new. Round 4 sent 1,512 bodies of the wrong shape (values swapped for other types, fields dropped or added) to the 21 routes that take a body: no fault, every refusal in the error shape. The final round on the finished branch found nothing: 117 probes, 0 findings, no error in the server's log. Also clean: every commit of the history for keys and secret files (one match, a test's own marker); `cargo audit`, `cargo deny` and `npm audit` (0 advisories).

What was tried and held, among others: the pattern that looks for "no sponsorship" in a posting, on text built to make it slow (1.6 ms on 20 kB); forged, empty and oversized sessions; a session after sign-out, sign-out everywhere and account deletion; choosing a role or an id at sign-up; another person's matches, applications, tailored CV, company, drafts and download; requests from another origin, with `Origin: null`, or cross-site without an Origin; SQL, markup, template and shell strings in every text field; `javascript:`, `data:`, `file:` and plain `http:` links; odd numbers; malformed, nested and 3 MB bodies; paths out of the site; a megabyte of password; 25 refreshes (one model call); reach said in tens and never below ten.

What remains, and why:

- **Many addresses each holding a few slow connections.** Bounding the time a request's head may take needs the HTTP server's own timer, which `axum::serve` does not expose (using hyper directly means a dependency outside spec section 8). In production the balancer does it. From a private address, which the sandbox is, the per-address guard does not count at all, so it is tested in the suite and not by the attack.
- **Whether an address has an account** can be learned at sign-up (409; LOG #53, until email exists). Sign-in says the same and takes as long for both.
- **A tailored line in plain words** that adds no name or number passes the check: judging meaning needs the model pass of spec 6.1, not built (LOG #115).
- **A limit shared by several servers:** each keeps its own counts.
- Not possible here: a real balancer and TLS, a real model's answers, email.
