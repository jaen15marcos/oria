-- Feature flags (spec 7.7): a switch, a percentage and per-user answers, read by
-- `http::flags::load`. No user data: `user_id` gets its foreign key from the migration that
-- creates `users`.

-- Every table has `updated_at` (spec 7.3); this trigger function keeps it for all of them.
CREATE FUNCTION set_updated_at() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  NEW.updated_at = now();
  RETURN NEW;
END
$$;

CREATE TABLE feature_flags (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  key text NOT NULL UNIQUE CHECK (key <> ''),
  enabled boolean NOT NULL DEFAULT false,
  rollout_percent smallint NOT NULL DEFAULT 0 CHECK (rollout_percent BETWEEN 0 AND 100),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER feature_flags_set_updated_at
BEFORE UPDATE ON feature_flags
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE feature_flag_users (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  flag_id uuid NOT NULL REFERENCES feature_flags (id) ON DELETE CASCADE,
  user_id uuid NOT NULL,
  enabled boolean NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (flag_id, user_id)
);

CREATE TRIGGER feature_flag_users_set_updated_at
BEFORE UPDATE ON feature_flag_users
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
