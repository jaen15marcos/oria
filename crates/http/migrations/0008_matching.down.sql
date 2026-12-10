DROP TABLE emails;
DROP TABLE match_runs;
DROP TABLE matches;
ALTER TABLE profiles DROP COLUMN daily_email;
ALTER TABLE users DROP COLUMN last_seen_at;
