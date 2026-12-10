-- Objective 12 (LOG #73): no daily email. One reminder after 3 days away, one after 7, then
-- none until the person comes back. `reminders_sent` counts the reminders of the current
-- absence; a sign-in or any visit sets it back to 0.
ALTER TABLE profiles RENAME COLUMN daily_email TO reminders;
ALTER TABLE users ADD COLUMN reminders_sent smallint NOT NULL DEFAULT 0 CHECK (reminders_sent BETWEEN 0 AND 2);
ALTER TABLE emails DROP CONSTRAINT emails_kind_check;
ALTER TABLE emails ADD CONSTRAINT emails_kind_check
  CHECK (kind IN ('daily_matches', 'reminder_3_days', 'reminder_7_days'));
