-- Where a person came from (spec 13): the tag of the link they arrived by (`?ref=` or
-- `utm_source=`, kept in their own browser until they sign up) and their answer to "where did
-- you hear about oria?". Both optional, both short: neither ever stops a sign-up.
ALTER TABLE users
  ADD COLUMN channel text CHECK (channel ~ '^[a-z0-9_-]{1,40}$'),
  ADD COLUMN heard_from text
    CHECK (heard_from IN ('search', 'friend', 'linkedin', 'social', 'school', 'news', 'other'));
