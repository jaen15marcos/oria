-- A verified admin of a verified company invites a colleague by link (step 47: "recruiters
-- invited by an admin"). The link carries a random token of 256 bits; only its SHA-256 is
-- kept, as for sessions. It works once, for seven days, and the person who opens it must be
-- signed in. Nothing is emailed: the admin sends the link themselves.
CREATE TABLE company_invites (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  company_id uuid NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
  created_by uuid REFERENCES users (id) ON DELETE SET NULL,
  role text NOT NULL CHECK (role IN ('admin', 'recruiter')),
  token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
  expires_at timestamptz NOT NULL,
  used_by uuid REFERENCES users (id) ON DELETE SET NULL,
  used_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  -- Who used it is forgotten when their account is deleted; that it was used is not.
  CHECK (used_by IS NULL OR used_at IS NOT NULL)
);

CREATE INDEX company_invites_by_company ON company_invites (company_id, created_at DESC);
-- Deleting an account clears its links here, and the download reads them: both by these.
CREATE INDEX company_invites_by_maker ON company_invites (created_by);
CREATE INDEX company_invites_by_user ON company_invites (used_by);

-- Read and written only by the employer handlers, in the system's scope after they have
-- checked the person's membership themselves.
ALTER TABLE company_invites ENABLE ROW LEVEL SECURITY;
ALTER TABLE company_invites FORCE ROW LEVEL SECURITY;
CREATE POLICY company_invites_scope ON company_invites
  USING (app_is_system()) WITH CHECK (app_is_system());
