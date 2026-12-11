-- A person's own CV as a document (the owner's request of 2026-12-11: one CV, eight
-- formats). The words come from the evidence read off the CV they added; this row keeps
-- only what the person chose on top: the format, the details that head the page (a name
-- and how to reach them, which the evidence does not hold), and the content when they have
-- edited it. `content` has the shape of the evidence (summary, experience, education,
-- skills, projects); NULL means "as read". An edit changes this document only: the
-- evidence that tailoring is checked against stays what the CV said.
CREATE TABLE cvs (
  user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
  format text NOT NULL DEFAULT 'classic'
    CHECK (format IN ('classic', 'modern', 'minimal', 'executive', 'editorial', 'technical',
                      'sidebar', 'plain')),
  contact jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(contact) = 'object'),
  content jsonb CHECK (content IS NULL OR jsonb_typeof(content) = 'object'),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER cvs_set_updated_at
BEFORE UPDATE ON cvs
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE cvs ENABLE ROW LEVEL SECURITY;
ALTER TABLE cvs FORCE ROW LEVEL SECURITY;
CREATE POLICY cvs_scope ON cvs
  USING (app_is_system() OR user_id = app_user_id())
  WITH CHECK (app_is_system() OR user_id = app_user_id());
