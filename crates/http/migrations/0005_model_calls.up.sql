-- M1-07: one row per model call (spec 6.5). Never the prompt or the answer. A deleted user's
-- calls stay, without the user, so the product's spending stays right.

CREATE TABLE model_calls (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid REFERENCES users (id) ON DELETE SET NULL,
  task text NOT NULL CHECK (task <> ''),
  model text NOT NULL CHECK (model <> ''),
  route text NOT NULL CHECK (route <> ''),
  input_tokens integer NOT NULL CHECK (input_tokens >= 0),
  output_tokens integer NOT NULL CHECK (output_tokens >= 0),
  cost_usd numeric(12, 6) NOT NULL CHECK (cost_usd >= 0),
  latency_ms integer NOT NULL CHECK (latency_ms >= 0),
  outcome text NOT NULL CHECK (outcome IN ('ok', 'invalid', 'failed')),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX model_calls_user_created ON model_calls (user_id, created_at);
CREATE INDEX model_calls_created ON model_calls (created_at);

CREATE TRIGGER model_calls_set_updated_at
BEFORE UPDATE ON model_calls
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE model_calls ENABLE ROW LEVEL SECURITY;
ALTER TABLE model_calls FORCE ROW LEVEL SECURITY;
CREATE POLICY model_calls_scope ON model_calls
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());
