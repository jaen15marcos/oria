# What is kept, and what leaves

The facts, read from the code on 2026-12-11 (migrations 0001 to 0028), for whoever writes the privacy policy and for anyone who asks "what do you hold about me?". It is not the policy itself: that is the owner's to write (`docs/OPEN_DECISIONS.md`, D-05). When a migration adds personal data, add it here in the same change. The idea of this page comes from dossier's privacy page (`docs/decisions/LOG.md` #93).

## What is kept

| What | Where | Kept until |
|---|---|---|
| The account: email address, a hash of the password (never the password), when the account was made and last used, the "I am 16 or older" confirmation; the tag of the link the person arrived by and their answer to "where did you hear about oria?", when given | `users` | The account is deleted |
| Sessions: a hash of each sign-in token and when it ends | `sessions` | 30 days, sign-out, or the account is deleted |
| Failed sign-ins: the email address tried and when | `sign_in_failures` | A successful sign-in to that address, the next failed attempt once 15 minutes have passed, or the account is deleted |
| The ten answers: stage of the search, work status in Canada, roles, experience, city or remote, kind of employer and up to five named companies, pay aimed for, how the agent should work, applications a week; whether emails are wanted; a waitlist note | `profiles` | Changed by the person, or the account is deleted |
| Each CV: the file as uploaded, its name and size, the text read from it, and the structured reading (experience, education, skills, projects) | `documents` | The account is deleted. When a CV is added, all but the newest three and the newest one read are deleted (D-07) |
| Evidence lines taken from the newest CV | `evidence_items` | Replaced by the next CV; the account is deleted |
| Matches: which roles were offered, the reason given, when; whether the person kept a role or turned it down | `matches`, `match_runs` | The account is deleted. A role turned down is kept so it is not offered again |
| The person's own CV as a document: the format they chose of the eight, the name and contact details that head the page, and the content when they have edited it (otherwise it is the evidence above, as read) | `cvs` | The account is deleted |
| Which companies the person has asked to act for as an employer, in which role, and whether the claim was verified | `company_members` | The account is deleted |
| Links the person made to invite a colleague to a company, and the one they joined by: which company, which role, when made, when used, by whom (`created_by`, `used_by`). Only the SHA-256 of each link is kept. Colleagues who act for the same company see each other's email address and role | `company_invites` | Seven days after it is made a link no longer works; the row stays with the company. When the account is deleted, the link to the person is removed (`created_by`, `used_by` set to nothing) |
| The postings the person wrote for a company: which company, the title, its state. A posting belongs to the company: it stays when the person's account is deleted, without the link to them (`created_by` is emptied) | `employer_postings` | The link to the person: when the account is deleted |
| Tailored CVs asked for: which role, for which version of the answers, how far it is, (once written) its lines with the person's own changes, and when the person approved it. Behind a flag that is off: none exist yet | `tailored_cvs` | The account is deleted |
| Applications: which role, the stage the person says it is at, the date of every change of stage, and, when the person says they sent a CV oria prepared, a copy of its lines as approved. On for everyone since migration 0022 | `applications`, `application_events` | The account is deleted |
| Postings the person reported: which role, the reason chosen, what they wrote, when. Read only by the operator (`app reports`), without the person's name; never shown to the employer | `posting_reports` | The account is deleted, or the role leaves the index |
| Emails to the person: kind, subject, text, whether held or sent, and the random token of its stop link (which stops the person's emails without signing in) | `emails` | The account is deleted |
| Each model call made for the person: which task, which model, token counts, cost, time taken, whether it worked. Never the prompt or the answer | `model_calls` | Kept after the account is deleted, with the link to the person removed (cost records) |
| What the model cost for the person each day, a running total kept beside the record of calls so the daily ceiling can be checked quickly | `model_spend` | The account is deleted (the product's monthly total, which names nobody, stays) |
| Feature flags switched on for one person | `feature_flag_users` | The account is deleted |
| The owner's funnel: how many visits to the first page, sign-ups, questions finished, applications sent, first applications sent and interviews there were each day. Counts only: no person, no address (a visit is counted once a tab; the tab keeps a mark in its own storage that it was) | `funnel_days` | Kept |
| Job postings, job boards and companies: public information about employers, nothing about a person | `jobs`, `job_boards`, `companies` | A posting is marked closed when its board stops listing it; rows are not removed (D-08) |

Logs are structured lines with a request ID, the path, the status and the time taken. They never hold a body, a CV, an email address, a password or a key; a test checks the last three.

## What deleting removes

- **Delete account** (Settings, by typing the email address) removes the account and, with it, the sessions, the answers, every CV with its file and text, the evidence, the matches, the tailored CVs, the emails and the flags, at once. The model-call records stay without the person's ID. Failed sign-ins for the address are cleared.
- **Download my data** gives one file with all of the above: every table that holds something about the person is read (a test fails when a new one is not), down to when they signed in, when matching ran and any feature switched on for them alone. Never the password hash or a sign-in token.
- Database backups, once the owner sets them up, will hold deleted data until they expire (D-09).

## What leaves the server

| Who receives it | When | What |
|---|---|---|
| The model provider (Anthropic) | When a CV is read; when matches are ranked and their reasons written; when a tailored CV is written (behind the flag `tailoring`, off) | The CV's text (the PDF itself only when its text cannot be read here); for ranking: the roles asked for, the level, the city or "remote", lines of experience and skills from the CV, and the start of each candidate posting; for a tailored CV: the lines read off the CV and the role's title, employer and description. Never the email address, the password, or the name of the file |
| The job boards (Greenhouse, Lever, Ashby, SmartRecruiters, Workable, Recruitee) | Every few hours | A request for an employer's public postings. Nothing about any person |
| Adzuna | Once a day, only when its keys are set | A search by role name in Canada. Nothing about any person |
| A company's own website | When the owner adds a company by name | A request for its careers page, to find its board. Nothing about any person |
| An email provider | Not yet: no email is sent until one is set up (D-19) | Then: the person's address and the email's text |

Network addresses are not stored: each server keeps, in memory and for one hour, the times an address signed up, signed in or added a CV, to apply the limit on each, and how many connections it holds now (LOG #119, #120). A person's CV files are kept only for the newest three they added and the newest one read; older ones are deleted when a new one is added. In the browser, besides the session cookie: one word in its storage (`oria.signed-in`) says that someone was signed in when it was last used, so the next visit loads sooner; it holds nothing about them. For the length of a tab, the tag of the link it arrived by (`oria.channel`, sent with a sign-up and nothing else) a mark that its visit was counted (`oria.visit-counted`), and a colleague's invitation opened before signing in (`oria.after-sign-in`, forgotten once opened). The service worker keeps the app's own page and its built files, the same for everyone, and never an answer of the API.

Nothing is sent to an analytics service, an advertising network or a font host: the page loads nothing from another origin.
