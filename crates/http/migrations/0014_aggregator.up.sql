-- Objective 18: the aggregator's postings live under one board of their own.
ALTER TABLE job_boards DROP CONSTRAINT job_boards_source_check;
ALTER TABLE job_boards ADD CONSTRAINT job_boards_source_check
  CHECK (source IN ('greenhouse', 'lever', 'ashby', 'smartrecruiters', 'workable', 'recruitee', 'adzuna'));
