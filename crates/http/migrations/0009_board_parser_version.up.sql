-- Re-check after M1: a board read with an older parser is read again in full, not with a
-- conditional request that would answer "not modified" (found on a live board).
ALTER TABLE job_boards ADD COLUMN parser_version integer NOT NULL DEFAULT 0;
