-- Running totals of model spending (LOG #107). Before each model call the ceilings of spec
-- 6.5 were checked by adding up every call of the month in `model_calls`: 8 ms with 7,809
-- calls, 283 ms with 390,000, on every match run and every CV read, growing all month.
-- These totals are kept up to date in the same transaction that logs a call, so the check
-- is two lookups whatever the volume. `model_calls` stays the record; the totals can be
-- rebuilt from it.
--   'day': one person's spending on one UTC day (gone with the person's account);
--   'month': the product's spending in one UTC month (user_id is NULL).
CREATE TABLE model_spend (
  period text NOT NULL CHECK (period IN ('day', 'month')),
  starts date NOT NULL,
  user_id uuid REFERENCES users (id) ON DELETE CASCADE,
  cost_usd numeric(14, 6) NOT NULL DEFAULT 0 CHECK (cost_usd >= 0),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CHECK ((period = 'day') = (user_id IS NOT NULL)),
  UNIQUE NULLS NOT DISTINCT (period, starts, user_id)
);

CREATE INDEX model_spend_by_user ON model_spend (user_id);

ALTER TABLE model_spend ENABLE ROW LEVEL SECURITY;
ALTER TABLE model_spend FORCE ROW LEVEL SECURITY;
CREATE POLICY model_spend_scope ON model_spend
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

-- What was spent before this migration, from the record.
INSERT INTO model_spend (period, starts, user_id, cost_usd)
SELECT 'month', date_trunc('month', created_at AT TIME ZONE 'UTC')::date, NULL, sum(cost_usd)
FROM model_calls GROUP BY 2
UNION ALL
SELECT 'day', (created_at AT TIME ZONE 'UTC')::date, user_id, sum(cost_usd)
FROM model_calls WHERE user_id IS NOT NULL GROUP BY 2, 3;
