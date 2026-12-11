-- What the person did with a match: kept it, or said it is not for them. A role marked
-- "not for me" is never offered again (the row stays, so the next run can tell); a saved
-- one stays on the list for as long as the posting is open. One or the other, never both.
ALTER TABLE matches
  ADD COLUMN saved_at timestamptz,
  ADD COLUMN dismissed_at timestamptz,
  ADD CONSTRAINT matches_one_mark CHECK (saved_at IS NULL OR dismissed_at IS NULL);
