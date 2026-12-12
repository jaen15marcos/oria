-- The exact CV a person said they sent with an application (spec 3.9: "the exact CV file
-- sent"; step 38, the apply kit). A copy of the approved tailored CV's lines at that moment:
-- editing the tailored CV later does not change what was sent. Null when the person sent
-- something oria did not prepare.
ALTER TABLE applications ADD COLUMN sent_cv jsonb
  CHECK (sent_cv IS NULL OR jsonb_typeof(sent_cv) = 'object');
