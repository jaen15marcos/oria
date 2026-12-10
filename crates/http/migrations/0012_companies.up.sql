-- Objectives 14 and 15: companies, their labels, and the health of their boards. Public
-- data about employers: no row-level security (LOG #75).

CREATE TABLE companies (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  name text NOT NULL CHECK (name <> ''),
  slug text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9-]+$'),
  website text,
  -- Curated (or, later, model) labels.
  hq_country text CHECK (hq_country ~ '^[A-Z]{2}$'),
  size text CHECK (size IN ('1-50', '51-200', '201-1000', '1001-5000', '5001+')),
  industry text CHECK (industry IN ('software', 'ai', 'security', 'hardware', 'fintech', 'banking', 'insurance',
    'pension', 'accounting', 'consulting', 'ecommerce', 'education', 'health', 'media', 'travel',
    'transportation', 'public_sector', 'other')),
  stage text CHECK (stage IN ('startup', 'growth', 'enterprise')),
  labelled_by text NOT NULL DEFAULT 'none' CHECK (labelled_by IN ('curated', 'model', 'none')),
  -- Derived from the open Canadian postings after each read of the boards.
  areas text[] NOT NULL DEFAULT '{}',
  cities text[] NOT NULL DEFAULT '{}',
  canada_postings integer NOT NULL DEFAULT 0,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER companies_set_updated_at
BEFORE UPDATE ON companies
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE job_boards ADD COLUMN company_id uuid REFERENCES companies (id) ON DELETE CASCADE;
-- Failures in a row; a board that keeps failing rests and is tried again at next_read_at.
ALTER TABLE job_boards ADD COLUMN failures smallint NOT NULL DEFAULT 0;
ALTER TABLE job_boards ADD COLUMN next_read_at timestamptz;
CREATE INDEX job_boards_company ON job_boards (company_id);
