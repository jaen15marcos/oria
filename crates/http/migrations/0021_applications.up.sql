-- Applications by stage (spec 3.9; step 39 of docs/ROADMAP.md). One per person and role,
-- with the stage it is at; every change of stage is a row of its own, kept, so the person
-- can see when each thing happened. The stage is the person's own word: the product sends
-- nothing and never says that it did. The stages are the suggested list of decision D-17
-- in docs/OPEN_DECISIONS.md; changing the list is a migration of these two checks.
CREATE TABLE applications (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  job_id uuid NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
  stage text NOT NULL
    CHECK (stage IN ('prepared', 'sent', 'replied', 'interview', 'offer', 'closed')),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (user_id, job_id)
);

CREATE INDEX applications_by_user ON applications (user_id, updated_at DESC);

CREATE TRIGGER applications_set_updated_at
BEFORE UPDATE ON applications
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE application_events (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  application_id uuid NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  stage text NOT NULL
    CHECK (stage IN ('prepared', 'sent', 'replied', 'interview', 'offer', 'closed')),
  at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX application_events_by_application ON application_events (application_id, at);

ALTER TABLE applications ENABLE ROW LEVEL SECURITY;
ALTER TABLE applications FORCE ROW LEVEL SECURITY;
CREATE POLICY applications_scope ON applications
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

ALTER TABLE application_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE application_events FORCE ROW LEVEL SECURITY;
CREATE POLICY application_events_scope ON application_events
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

-- Off until the screen that shows them is built and the owner has settled the stages (D-17).
INSERT INTO feature_flags (key, enabled, rollout_percent) VALUES ('applications', false, 0)
ON CONFLICT (key) DO NOTHING;
