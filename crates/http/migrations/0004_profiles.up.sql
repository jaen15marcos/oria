-- M1-03: the answers to the ten questions (spec 3.2), one row per user, and the age
-- confirmation of spec 3.1 on the account.

ALTER TABLE users ADD COLUMN adult_confirmed_at timestamptz;

CREATE TABLE profiles (
  user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
  search_stage text CHECK (search_stage IN ('now', 'selective', 'later')),
  work_status text CHECK (work_status IN ('citizen_pr', 'work_permit', 'needs_sponsorship')),
  -- Spec 12: set from question 2. OWNER CONFIRM which answers set it (LOG #59).
  requires_fee_waiver boolean NOT NULL
    GENERATED ALWAYS AS (coalesce(work_status IN ('work_permit', 'needs_sponsorship'), false)) STORED,
  role_ids text[] NOT NULL DEFAULT '{}' CHECK (cardinality(role_ids) <= 5),
  role_waitlist text CHECK (char_length(role_waitlist) <= 200),
  experience text CHECK (experience IN ('early', 'mid', 'senior')),
  location_mode text CHECK (location_mode IN ('city', 'remote', 'both')),
  city_id text,
  employer_kind text CHECK (employer_kind IN (
    'startup', 'established_tech', 'enterprise_public',
    'bank_insurer_pension', 'accounting_firm', 'corporate_finance')),
  target_companies text[] NOT NULL DEFAULT '{}' CHECK (cardinality(target_companies) <= 5),
  pay_floor integer CHECK (pay_floor BETWEEN 20000 AND 1000000),
  agent_mode text CHECK (agent_mode IN ('copilot', 'autopilot', 'later')),
  weekly_applications smallint CHECK (weekly_applications IN (5, 15, 25)),
  cv_later boolean NOT NULL DEFAULT false,
  completed_at timestamptz,
  -- Raised on every change: match reasons are cached by (profile version, job id) (spec 3.4).
  version integer NOT NULL DEFAULT 1,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CHECK (location_mode IS NULL OR (location_mode = 'remote') = (city_id IS NULL))
);

CREATE TRIGGER profiles_set_updated_at
BEFORE UPDATE ON profiles
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE profiles ENABLE ROW LEVEL SECURITY;
ALTER TABLE profiles FORCE ROW LEVEL SECURITY;
CREATE POLICY profiles_scope ON profiles
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());
