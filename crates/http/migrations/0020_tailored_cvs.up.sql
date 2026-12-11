-- A CV written for one role from the person's own evidence (spec 3.7; step 34 of
-- docs/ROADMAP.md). One per person, role and version of the profile: asking twice gives the
-- same one, and new answers or a new CV make a new one. This migration holds the record and
-- its queue; the model steps that write the content come with step 35.
CREATE TABLE tailored_cvs (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  job_id uuid NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
  profile_version integer NOT NULL,
  status text NOT NULL DEFAULT 'queued'
    CHECK (status IN ('queued', 'writing', 'ready', 'failed')),
  -- The lines chosen and rewritten, each with the evidence it came from. Null until ready.
  content jsonb,
  -- What to tell the person when it failed, in plain words.
  problem text CHECK (char_length(problem) BETWEEN 1 AND 300),
  attempts smallint NOT NULL DEFAULT 0,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (user_id, job_id, profile_version),
  CHECK ((status = 'ready') = (content IS NOT NULL))
);

CREATE INDEX tailored_cvs_queued ON tailored_cvs (created_at) WHERE status = 'queued';

CREATE TRIGGER tailored_cvs_set_updated_at
BEFORE UPDATE ON tailored_cvs
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE tailored_cvs ENABLE ROW LEVEL SECURITY;
ALTER TABLE tailored_cvs FORCE ROW LEVEL SECURITY;
CREATE POLICY tailored_cvs_scope ON tailored_cvs
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

-- Off until the steps that write and show a tailored CV are built (steps 35 and 36).
INSERT INTO feature_flags (key, enabled, rollout_percent) VALUES ('tailoring', false, 0)
ON CONFLICT (key) DO NOTHING;
