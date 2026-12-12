-- Every email carries a link that stops the emails and works without signing in (spec 12:
-- "working unsubscribe in every message"; step 44). The link names a random token of its
-- own message, never the person: whoever has the email can stop it, and nothing else.
ALTER TABLE emails ADD COLUMN stop_token uuid NOT NULL DEFAULT gen_random_uuid();
ALTER TABLE emails ADD CONSTRAINT emails_stop_token_unique UNIQUE (stop_token);
