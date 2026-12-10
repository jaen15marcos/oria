-- One key for every way an employer's name is written (`jobs::employer_key`), so the block
-- list and named companies do not depend on "Inc." or capitals. The line below is a close
-- stand-in for rows already here; the next read of each board writes the exact key
-- (`jobs::PARSER_VERSION` was raised, so every board is read again in full).
ALTER TABLE jobs ADD COLUMN employer_key text NOT NULL DEFAULT '';
UPDATE jobs SET employer_key = regexp_replace(lower(employer), '[^[:alnum:]]+', '', 'g');
CREATE INDEX jobs_employer_key ON jobs (employer_key) WHERE closed_at IS NULL;
