DELETE FROM job_boards WHERE source = 'employer';
ALTER TABLE job_boards DROP CONSTRAINT job_boards_source_check;
ALTER TABLE job_boards ADD CONSTRAINT job_boards_source_check
  CHECK (source IN ('greenhouse', 'lever', 'ashby', 'smartrecruiters', 'workable', 'recruitee', 'adzuna'));
DROP TABLE employer_postings;
DROP TABLE company_members;
ALTER TABLE companies DROP COLUMN verified_at;
ALTER TABLE companies DROP COLUMN description;
