-- A realistic volume for measuring (docs/LOAD.md): 20,000 postings on 200 boards and 5,000
-- people with complete answers, a read CV, matches and applications. Run as a superuser on a
-- migrated, empty sandbox database: psql "$ADMIN_URL" -f docs/sim/bench-seed.sql
-- The people made here cannot sign in (their password hash is not one); the load run signs up
-- its own and they match against these postings.
\set ON_ERROR_STOP on
SELECT setseed(0.42);

INSERT INTO job_boards (source, board, employer)
SELECT 'greenhouse', 'bench-' || n, 'Employer ' || n FROM generate_series(1, 200) n;

INSERT INTO jobs (board_id, external_id, employer, title, location, remote, city_ids, role_ids, seniority,
                  url, posted_at, pay_min, pay_max, description, raw, dedupe_key, employer_key)
SELECT b.id, 'bench-' || n, b.employer,
       (ARRAY['Senior ', '', '', 'Junior ', 'Staff '])[1 + (n / 10) % 5]
         || (ARRAY['Software Engineer', 'Web Developer', 'Data Scientist', 'Machine Learning Engineer',
                   'Data Engineer', 'Data Analyst', 'DevOps Engineer', 'Security Engineer', 'QA Engineer',
                   'Product Manager'])[1 + n % 10],
       (ARRAY['Toronto, ON', 'Vancouver, BC', 'Montreal, QC', 'Calgary, AB', 'Ottawa, ON'])[1 + n % 5],
       n % 3 = 0,
       ARRAY[(ARRAY['toronto-on', 'vancouver-bc', 'montreal-qc', 'calgary-ab', 'ottawa-on'])[1 + n % 5]],
       ARRAY[(ARRAY['software-engineer', 'web-developer', 'data-scientist', 'machine-learning-engineer',
                    'data-engineer', 'data-analyst', 'devops-engineer', 'security-engineer', 'qa-engineer',
                    'product-manager'])[1 + n % 10]],
       -- Level and title prefix go together and are spread evenly over every kind of role.
       (ARRAY['senior', 'mid', 'mid', 'early', 'senior'])[1 + (n / 10) % 5],
       'https://example.invalid/jobs/' || n,
       now() - make_interval(hours => (n * 7) % (45 * 24)),
       60000 + (n % 9) * 10000, 80000 + (n % 9) * 12000,
       repeat('You will build and run the reporting, pipelines and services our teams rely on, in SQL, '
           || 'Python, TypeScript and Rust, with product and finance. ', 12)
         || 'Team ' || n % 97 || ' works on ' || (ARRAY['payments', 'search', 'risk', 'growth', 'platform'])[1 + n % 5] || '.',
       '{}', 'bench:' || n, 'employer' || (1 + n % 200)
FROM generate_series(1, 20000) n
JOIN LATERAL (SELECT id, employer FROM job_boards WHERE board = 'bench-' || (1 + n % 200)) b ON true;

INSERT INTO users (email, password_hash)
SELECT 'bench-' || n || '@example.ca', 'not-a-hash' FROM generate_series(1, 5000) n;

INSERT INTO profiles (user_id, search_stage, work_status, role_ids, experience, location_mode, city_id,
                      employer_kind, pay_floor, agent_mode, weekly_applications, cv_later, completed_at)
SELECT u.id, 'now', 'citizen_pr',
       ARRAY[(ARRAY['software-engineer', 'web-developer', 'data-scientist', 'data-analyst', 'data-engineer'])[1 + n % 5]],
       (ARRAY['mid', 'senior', 'early'])[1 + n % 3], (ARRAY['remote', 'city', 'both'])[1 + n % 3],
       CASE WHEN n % 3 = 0 THEN NULL ELSE (ARRAY['toronto-on', 'vancouver-bc', 'montreal-qc'])[1 + n % 3] END, 'startup', 60000 + (n % 5) * 10000,
       'copilot', 5, false, now()
FROM (SELECT id, row_number() OVER (ORDER BY email) AS n FROM users WHERE email LIKE 'bench-%') u;

INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status, evidence)
SELECT id, 'cv', 'pasted', 400, sha256(email::bytea), 'A CV of about four hundred characters.', 'done',
       '{"summary": null, "experience": [{"employer": "Shopify", "title": "Data Analyst", "start": "2022", "end": "present", "lines": ["Built weekly revenue dashboards in SQL and Python"]}], "education": [{"institution": "University of Waterloo", "credential": "BMath", "year": "2020"}], "skills": ["SQL", "Python"], "projects": []}'
FROM users WHERE email LIKE 'bench-%';

-- Ten matches a person, three of them applied to.
INSERT INTO matches (user_id, job_id, profile_version, rank, reason)
SELECT u.id, j.id, 1, j.k, 'Fits your search for these roles, and pays in your range.'
FROM (SELECT id, row_number() OVER (ORDER BY email) AS n FROM users WHERE email LIKE 'bench-%') u
JOIN LATERAL (SELECT id, row_number() OVER () - 1 AS k FROM jobs
              WHERE external_id IN (SELECT 'bench-' || (1 + (u.n * 37 + g * 101) % 20000) FROM generate_series(1, 10) g)) j ON true
ON CONFLICT DO NOTHING;

INSERT INTO applications (user_id, job_id, stage)
SELECT user_id, job_id, (ARRAY['sent', 'replied', 'interview'])[1 + rank % 3] FROM matches WHERE rank < 3
ON CONFLICT DO NOTHING;
INSERT INTO application_events (application_id, user_id, stage)
SELECT id, user_id, stage FROM applications;

ANALYZE;
SELECT (SELECT count(*) FROM jobs) AS jobs, (SELECT count(*) FROM users) AS users,
       (SELECT count(*) FROM matches) AS matches, (SELECT count(*) FROM applications) AS applications;
