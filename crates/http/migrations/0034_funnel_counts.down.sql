DROP TRIGGER application_events_counted ON application_events;
DROP FUNCTION app_count_application();
DROP TRIGGER profiles_finished_at_once_counted ON profiles;
DROP TRIGGER profiles_finished_counted ON profiles;
DROP FUNCTION app_count_finished();
DROP TRIGGER users_counted ON users;
DROP FUNCTION app_count_sign_up();
DROP FUNCTION app_count(text);
DROP TABLE funnel_days;
