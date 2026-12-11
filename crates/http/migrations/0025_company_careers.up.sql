-- Where a company posts its roles (the owner's request of 2026-12-11): its own careers
-- page, the system that page runs on when the company's own pages say so, and the day
-- someone last checked. A company can be known without oria reading its roles: the big
-- banks and insurers are recorded with their careers pages, and are read only once a
-- source the site permits has been settled.
ALTER TABLE companies ADD COLUMN careers_url text CHECK (careers_url ~ '^https://');
ALTER TABLE companies ADD COLUMN careers_system text CHECK (careers_system IN (
  'greenhouse', 'lever', 'ashby', 'smartrecruiters', 'workable', 'recruitee',
  'workday', 'icims', 'successfactors', 'taleo', 'phenom', 'custom'));
ALTER TABLE companies ADD COLUMN careers_verified_on date;
ALTER TABLE companies ADD COLUMN hq_city text CHECK (char_length(hq_city) <= 80);
ALTER TABLE companies ADD COLUMN status text NOT NULL DEFAULT 'active'
  CHECK (status IN ('active', 'acquired', 'closed'));
ALTER TABLE companies ADD CONSTRAINT companies_careers_checked
  CHECK ((careers_url IS NULL) = (careers_verified_on IS NULL));
