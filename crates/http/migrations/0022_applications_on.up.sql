-- The owner asked for the applications feature to be finished (2026-12-11): the screen is
-- built, so the switch goes on for everyone. The six stages are those of migration 0021.
UPDATE feature_flags SET enabled = true, rollout_percent = 100 WHERE key = 'applications';
