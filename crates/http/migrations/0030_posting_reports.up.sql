-- "Report this posting" (spec 4 and 12: the switch is on by default). One report per person
-- and role, which they may change; the operator reads them with `app reports`. What the
-- person wrote is never shown to the employer or to anyone but the operator.
CREATE TABLE posting_reports (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  job_id uuid NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
  reason text NOT NULL
    CHECK (reason IN ('scam', 'discriminates', 'not_open', 'misleading', 'other')),
  details text NOT NULL DEFAULT '' CHECK (char_length(details) <= 1000),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (user_id, job_id)
);

-- The operator's list, newest first, and a person's count for the day.
CREATE INDEX posting_reports_by_job ON posting_reports (job_id, updated_at DESC);
CREATE INDEX posting_reports_by_user ON posting_reports (user_id, updated_at DESC);

CREATE TRIGGER posting_reports_set_updated_at
BEFORE UPDATE ON posting_reports
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE posting_reports ENABLE ROW LEVEL SECURITY;
ALTER TABLE posting_reports FORCE ROW LEVEL SECURITY;
CREATE POLICY posting_reports_scope ON posting_reports
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());
