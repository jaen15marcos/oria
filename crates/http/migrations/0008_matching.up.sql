-- M1-08: matches with reasons, the daily run, and the outbox for the daily email
-- (spec 3.4). Nothing in the outbox is sent until the owner sets up a sending domain.

ALTER TABLE users ADD COLUMN last_seen_at timestamptz;
ALTER TABLE profiles ADD COLUMN daily_email boolean NOT NULL DEFAULT true;

CREATE TABLE matches (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  job_id uuid NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
  -- Reasons are cached by (profile version, job): a new version asks again (spec 3.4).
  profile_version integer NOT NULL,
  rank integer NOT NULL,
  -- None: the rerank judged the posting not a fit.
  reason text CHECK (char_length(reason) BETWEEN 1 AND 220),
  current boolean NOT NULL DEFAULT true,
  emailed_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (user_id, job_id)
);

CREATE INDEX matches_user_current ON matches (user_id, rank) WHERE current;

CREATE TRIGGER matches_set_updated_at
BEFORE UPDATE ON matches
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE match_runs (
  user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
  profile_version integer NOT NULL,
  -- A digest of the candidate postings: the same profile and the same postings skip the run.
  jobs_key text NOT NULL,
  ran_at timestamptz NOT NULL DEFAULT now(),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER match_runs_set_updated_at
BEFORE UPDATE ON match_runs
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE emails (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid REFERENCES users (id) ON DELETE CASCADE,
  to_address text NOT NULL,
  kind text NOT NULL CHECK (kind IN ('daily_matches')),
  subject text NOT NULL,
  body text NOT NULL,
  status text NOT NULL DEFAULT 'held' CHECK (status IN ('held', 'sent', 'failed')),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER emails_set_updated_at
BEFORE UPDATE ON emails
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE matches ENABLE ROW LEVEL SECURITY;
ALTER TABLE matches FORCE ROW LEVEL SECURITY;
CREATE POLICY matches_scope ON matches
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

ALTER TABLE match_runs ENABLE ROW LEVEL SECURITY;
ALTER TABLE match_runs FORCE ROW LEVEL SECURITY;
CREATE POLICY match_runs_scope ON match_runs
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

ALTER TABLE emails ENABLE ROW LEVEL SECURITY;
ALTER TABLE emails FORCE ROW LEVEL SECURITY;
CREATE POLICY emails_scope ON emails
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());
