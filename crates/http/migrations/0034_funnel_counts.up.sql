-- The owner's funnel (spec 13): visit, sign-up, questions finished, first application sent,
-- interview reported, and every application sent, so "interviews per application sent" can be
-- worked out. Counts by day and nothing else: no person, no address. Counted where the change
-- happens (triggers), so every path that makes one is counted the same way. "Paid" comes with
-- billing (M3).
CREATE TABLE funnel_days (
  day date NOT NULL,
  event text NOT NULL CHECK (event IN ('visit', 'sign_up', 'questions_finished',
                                       'application_sent', 'first_application_sent', 'interview')),
  count bigint NOT NULL CHECK (count > 0),
  PRIMARY KEY (day, event)
);

CREATE FUNCTION app_count(what text) RETURNS void LANGUAGE sql AS $$
  INSERT INTO funnel_days (day, event, count) VALUES ((now() AT TIME ZONE 'UTC')::date, what, 1)
  ON CONFLICT (day, event) DO UPDATE SET count = funnel_days.count + 1
$$;

CREATE FUNCTION app_count_sign_up() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  PERFORM app_count('sign_up');
  RETURN NULL;
END $$;

CREATE TRIGGER users_counted AFTER INSERT ON users
FOR EACH ROW EXECUTE FUNCTION app_count_sign_up();

CREATE FUNCTION app_count_finished() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  PERFORM app_count('questions_finished');
  RETURN NULL;
END $$;

CREATE TRIGGER profiles_finished_counted AFTER UPDATE OF completed_at ON profiles
FOR EACH ROW WHEN (OLD.completed_at IS NULL AND NEW.completed_at IS NOT NULL)
EXECUTE FUNCTION app_count_finished();

CREATE TRIGGER profiles_finished_at_once_counted AFTER INSERT ON profiles
FOR EACH ROW WHEN (NEW.completed_at IS NOT NULL)
EXECUTE FUNCTION app_count_finished();

-- An application counts once when it first reaches "sent" or any later step, and once when it
-- first reaches an interview or an offer; the person's first such application counts too.
CREATE FUNCTION app_count_application() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
  climbed constant text[] := ARRAY['sent', 'replied', 'interview', 'offer'];
BEGIN
  IF NEW.stage = ANY (climbed) AND NOT EXISTS (
       SELECT 1 FROM application_events
       WHERE application_id = NEW.application_id AND id <> NEW.id AND stage = ANY (climbed)) THEN
    PERFORM app_count('application_sent');
    IF NOT EXISTS (
         SELECT 1 FROM application_events
         WHERE user_id = NEW.user_id AND id <> NEW.id AND stage = ANY (climbed)) THEN
      PERFORM app_count('first_application_sent');
    END IF;
  END IF;
  IF NEW.stage IN ('interview', 'offer') AND NOT EXISTS (
       SELECT 1 FROM application_events
       WHERE application_id = NEW.application_id AND id <> NEW.id
         AND stage IN ('interview', 'offer')) THEN
    PERFORM app_count('interview');
  END IF;
  RETURN NULL;
END $$;

CREATE TRIGGER application_events_counted AFTER INSERT ON application_events
FOR EACH ROW EXECUTE FUNCTION app_count_application();
