-- M1-06: the job index (spec 7.4). Public postings: no user's data, so no row-level
-- security (LOG #65); the server reads and writes them as the system.

CREATE TABLE job_boards (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  source text NOT NULL CHECK (source IN ('greenhouse', 'lever', 'ashby')),
  board text NOT NULL CHECK (board ~ '^[A-Za-z0-9._-]+$'),
  employer text NOT NULL CHECK (employer <> ''),
  active boolean NOT NULL DEFAULT true,
  etag text,
  last_modified text,
  last_read_at timestamptz,
  last_problem text,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (source, board)
);

CREATE TRIGGER job_boards_set_updated_at
BEFORE UPDATE ON job_boards
FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE jobs (
  id uuid PRIMARY KEY DEFAULT uuidv7(),
  board_id uuid NOT NULL REFERENCES job_boards (id) ON DELETE CASCADE,
  external_id text NOT NULL,
  employer text NOT NULL,
  title text NOT NULL,
  location text NOT NULL,
  remote boolean NOT NULL,
  city_ids text[] NOT NULL DEFAULT '{}',
  role_ids text[] NOT NULL DEFAULT '{}',
  seniority text CHECK (seniority IN ('early', 'mid', 'senior')),
  url text NOT NULL,
  posted_at timestamptz,
  pay_min integer,
  pay_max integer,
  requisition_id text,
  description text NOT NULL DEFAULT '',
  raw jsonb NOT NULL,
  dedupe_key text NOT NULL UNIQUE,
  first_seen_at timestamptz NOT NULL DEFAULT now(),
  last_seen_at timestamptz NOT NULL DEFAULT now(),
  closed_at timestamptz,
  search tsvector GENERATED ALWAYS AS (
    setweight(to_tsvector('english', title), 'A') || setweight(to_tsvector('english', description), 'B')
  ) STORED,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (board_id, external_id),
  CHECK (pay_min IS NULL OR pay_max IS NULL OR pay_min <= pay_max)
);

CREATE INDEX jobs_open_roles ON jobs USING gin (role_ids) WHERE closed_at IS NULL;
CREATE INDEX jobs_search ON jobs USING gin (search);

CREATE TRIGGER jobs_set_updated_at
BEFORE UPDATE ON jobs
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
