DROP POLICY sign_in_failures_scope ON sign_in_failures;
ALTER TABLE sign_in_failures NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sign_in_failures DISABLE ROW LEVEL SECURITY;

DROP POLICY feature_flag_users_scope ON feature_flag_users;
ALTER TABLE feature_flag_users NO FORCE ROW LEVEL SECURITY;
ALTER TABLE feature_flag_users DISABLE ROW LEVEL SECURITY;

DROP POLICY sessions_scope ON sessions;
ALTER TABLE sessions NO FORCE ROW LEVEL SECURITY;
ALTER TABLE sessions DISABLE ROW LEVEL SECURITY;

DROP POLICY users_scope ON users;
ALTER TABLE users NO FORCE ROW LEVEL SECURITY;
ALTER TABLE users DISABLE ROW LEVEL SECURITY;

DROP FUNCTION app_is_system();
DROP FUNCTION app_user_id();
