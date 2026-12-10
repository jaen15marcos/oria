-- LOG #83 (the owner's answer): a summary every two weeks for people who are using the app.
-- `summary_sent_at` is when the last one was written.
ALTER TABLE users ADD COLUMN summary_sent_at timestamptz;
ALTER TABLE emails DROP CONSTRAINT emails_kind_check;
ALTER TABLE emails ADD CONSTRAINT emails_kind_check
  CHECK (kind IN ('daily_matches', 'reminder_3_days', 'reminder_7_days', 'summary_2_weeks'));
