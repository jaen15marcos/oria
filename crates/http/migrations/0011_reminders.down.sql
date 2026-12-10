ALTER TABLE emails DROP CONSTRAINT emails_kind_check;
DELETE FROM emails WHERE kind <> 'daily_matches';
ALTER TABLE emails ADD CONSTRAINT emails_kind_check CHECK (kind IN ('daily_matches'));
ALTER TABLE users DROP COLUMN reminders_sent;
ALTER TABLE profiles RENAME COLUMN reminders TO daily_email;
