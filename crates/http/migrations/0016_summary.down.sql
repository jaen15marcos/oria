ALTER TABLE emails DROP CONSTRAINT emails_kind_check;
DELETE FROM emails WHERE kind = 'summary_2_weeks';
ALTER TABLE emails ADD CONSTRAINT emails_kind_check
  CHECK (kind IN ('daily_matches', 'reminder_3_days', 'reminder_7_days'));
ALTER TABLE users DROP COLUMN summary_sent_at;
