-- The person behind a session cookie, in one call (LOG #106). Every signed-in request asked
-- this in a transaction of its own: begin, set the scope, read the session, touch the last
-- visit, commit, five round trips before the request's own work. Under load the database's
-- time per request was mostly these. One function call does the same in one.
--
-- It reads as the system (no person is known until the session is found) and puts the scope
-- back as it found it before returning, so a caller inside a person's transaction stays in
-- that person's scope. A visit is written at most hourly (spec 3.4: active means seen in the
-- last 7 days), and a visit sets the reminders back to none sent.
CREATE FUNCTION app_session(token bytea)
RETURNS TABLE (session_user_id uuid, session_email text, session_role text)
LANGUAGE plpgsql VOLATILE AS $$
DECLARE
  previous text := coalesce(current_setting('app.scope', true), '');
  seen timestamptz;
BEGIN
  PERFORM set_config('app.scope', 'system', true);
  SELECT u.id, u.email, u.role, u.last_seen_at
    INTO session_user_id, session_email, session_role, seen
    FROM sessions s JOIN users u ON u.id = s.user_id
    WHERE s.token_hash = token AND s.expires_at > now();
  IF session_user_id IS NOT NULL AND (seen IS NULL OR seen < now() - interval '1 hour') THEN
    UPDATE users SET last_seen_at = now(), reminders_sent = 0 WHERE id = session_user_id;
  END IF;
  PERFORM set_config('app.scope', previous, true);
  IF session_user_id IS NOT NULL THEN
    RETURN NEXT;
  END IF;
END $$;
