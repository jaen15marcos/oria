ALTER TABLE matches
  DROP CONSTRAINT matches_one_mark,
  DROP COLUMN dismissed_at,
  DROP COLUMN saved_at;
