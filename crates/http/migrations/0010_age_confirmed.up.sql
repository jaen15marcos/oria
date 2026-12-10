-- The owner set the minimum age to 16 (LOG #72): the column says what it records. Nothing is
-- deployed yet, so a rename is safe here; after launch it would be expand, then contract.
ALTER TABLE users RENAME COLUMN adult_confirmed_at TO age_confirmed_at;
