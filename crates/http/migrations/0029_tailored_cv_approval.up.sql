-- A tailored CV the person approved (step 36 of docs/ROADMAP.md). Editing a line clears it:
-- what was approved is exactly what is kept.
ALTER TABLE tailored_cvs ADD COLUMN approved_at timestamptz;
ALTER TABLE tailored_cvs
  ADD CONSTRAINT tailored_cvs_approved_when_ready CHECK (approved_at IS NULL OR status = 'ready');
