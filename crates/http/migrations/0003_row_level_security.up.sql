-- Row-level security on every table of user data (spec 7.3, LOG #54).
--
-- Queries are still scoped to the user in code; this is the second line. The server sets the
-- scope per transaction with `db::as_user` (one user's rows) or `db::as_system` (sign-in,
-- sign-up, flag loading, workers). Without either, these tables look empty. FORCE makes the
-- table owner obey the policies too; a superuser or a role with BYPASSRLS never does, so the
-- server must not connect as one (`scripts/check.sh` runs the tests as a plain role).

CREATE FUNCTION app_user_id() RETURNS uuid
LANGUAGE sql STABLE AS $$
  SELECT nullif(current_setting('app.user_id', true), '')::uuid
$$;

CREATE FUNCTION app_is_system() RETURNS boolean
LANGUAGE sql STABLE AS $$
  SELECT coalesce(current_setting('app.scope', true), '') = 'system'
$$;

ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE users FORCE ROW LEVEL SECURITY;
CREATE POLICY users_scope ON users
  USING (app_is_system() OR id = app_user_id())
  WITH CHECK (app_is_system() OR id = app_user_id());

ALTER TABLE sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE sessions FORCE ROW LEVEL SECURITY;
CREATE POLICY sessions_scope ON sessions
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

ALTER TABLE feature_flag_users ENABLE ROW LEVEL SECURITY;
ALTER TABLE feature_flag_users FORCE ROW LEVEL SECURITY;
CREATE POLICY feature_flag_users_scope ON feature_flag_users
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

-- Failed sign-ins name an address before anyone is signed in: only the system sees them.
ALTER TABLE sign_in_failures ENABLE ROW LEVEL SECURITY;
ALTER TABLE sign_in_failures FORCE ROW LEVEL SECURITY;
CREATE POLICY sign_in_failures_scope ON sign_in_failures
  USING (app_is_system())
  WITH CHECK (app_is_system());
