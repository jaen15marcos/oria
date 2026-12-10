-- M1-05: CVs as uploaded or pasted, and the evidence profile read from them (spec 3.2
-- question 10, 7.3). One row per line of evidence, so later claims can point at a line.

CREATE TABLE documents (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  kind text NOT NULL CHECK (kind IN ('cv')),
  source text NOT NULL CHECK (source IN ('pdf', 'docx', 'pasted')),
  filename text CHECK (char_length(filename) <= 255),
  size_bytes integer NOT NULL CHECK (size_bytes >= 0),
  sha256 bytea NOT NULL CHECK (octet_length(sha256) = 32),
  -- The file as uploaded; none for pasted text.
  content bytea,
  -- The text, for Word and pasted CVs; a PDF is read by the model itself.
  text text,
  status text NOT NULL DEFAULT 'received'
    CHECK (status IN ('received', 'reading', 'understanding', 'done', 'queued', 'failed')),
  problem text,
  evidence jsonb,
  attempts smallint NOT NULL DEFAULT 0,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX documents_user_created ON documents (user_id, created_at DESC);
CREATE INDEX documents_queued ON documents (created_at) WHERE status = 'queued';

CREATE TRIGGER documents_set_updated_at
BEFORE UPDATE ON documents
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE documents ENABLE ROW LEVEL SECURITY;
ALTER TABLE documents FORCE ROW LEVEL SECURITY;
CREATE POLICY documents_scope ON documents
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());

CREATE TABLE evidence_items (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  document_id uuid NOT NULL REFERENCES documents (id) ON DELETE CASCADE,
  kind text NOT NULL CHECK (kind IN ('summary', 'experience', 'education', 'skill', 'project')),
  position integer NOT NULL,
  text text NOT NULL CHECK (text <> ''),
  details jsonb NOT NULL DEFAULT '{}',
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX evidence_items_user ON evidence_items (user_id, position);

CREATE TRIGGER evidence_items_set_updated_at
BEFORE UPDATE ON evidence_items
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE evidence_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE evidence_items FORCE ROW LEVEL SECURITY;
CREATE POLICY evidence_items_scope ON evidence_items
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());
