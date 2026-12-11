-- Employers post roles themselves (the owner's request of 2026-12-11).
--
-- A company is one row whether oria reads its careers site, an employer manages it here, or
-- both. People act for a company through `company_members`. A membership starts as
-- 'pending': nothing a company posts is shown to candidates until oria's operator has
-- checked the claim (`app companies verify`), so a stranger cannot post as a real employer.
ALTER TABLE companies ADD COLUMN description text CHECK (char_length(description) <= 2000);
ALTER TABLE companies ADD COLUMN verified_at timestamptz;

CREATE TABLE company_members (
  company_id uuid NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  role text NOT NULL DEFAULT 'admin' CHECK (role IN ('admin', 'recruiter')),
  status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'verified', 'refused')),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (company_id, user_id)
);

CREATE INDEX company_members_by_user ON company_members (user_id);

CREATE TRIGGER company_members_set_updated_at
BEFORE UPDATE ON company_members
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE company_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE company_members FORCE ROW LEVEL SECURITY;
CREATE POLICY company_members_scope ON company_members
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

-- A role as the employer wrote it. `details` is an `employer::posting::Posting`. Once
-- published it is also a row of `jobs` (`job_id`), on a board of source 'employer', so
-- matching treats it like any other role and its source stays distinct from the roles read
-- off careers sites. `plan` is where paid placement will go; only 'free' exists today.
CREATE TABLE employer_postings (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  company_id uuid NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
  created_by uuid REFERENCES users (id) ON DELETE SET NULL,
  status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published', 'paused', 'closed')),
  plan text NOT NULL DEFAULT 'free' CHECK (plan IN ('free', 'featured', 'sponsored')),
  title text NOT NULL DEFAULT '',
  details jsonb NOT NULL CHECK (jsonb_typeof(details) = 'object'),
  job_id uuid REFERENCES jobs (id) ON DELETE SET NULL,
  views integer NOT NULL DEFAULT 0 CHECK (views >= 0),
  published_at timestamptz,
  closes_on date,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CHECK ((status = 'draft') OR published_at IS NOT NULL OR status = 'closed')
);

CREATE INDEX employer_postings_by_company ON employer_postings (company_id, updated_at DESC);
CREATE INDEX employer_postings_closing ON employer_postings (closes_on) WHERE status = 'published';

CREATE TRIGGER employer_postings_set_updated_at
BEFORE UPDATE ON employer_postings
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE employer_postings ENABLE ROW LEVEL SECURITY;
ALTER TABLE employer_postings FORCE ROW LEVEL SECURITY;
CREATE POLICY employer_postings_scope ON employer_postings
  USING (app_is_system() OR EXISTS (
    SELECT 1 FROM company_members m
    WHERE m.company_id = employer_postings.company_id AND m.user_id = app_user_id()
      AND m.status <> 'refused'))
  WITH CHECK (app_is_system() OR EXISTS (
    SELECT 1 FROM company_members m
    WHERE m.company_id = employer_postings.company_id AND m.user_id = app_user_id()
      AND m.status <> 'refused'));

ALTER TABLE job_boards DROP CONSTRAINT job_boards_source_check;
ALTER TABLE job_boards ADD CONSTRAINT job_boards_source_check
  CHECK (source IN ('greenhouse', 'lever', 'ashby', 'smartrecruiters', 'workable', 'recruitee',
                    'adzuna', 'employer'));
