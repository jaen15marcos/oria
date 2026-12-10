DELETE FROM job_boards WHERE source IN ('smartrecruiters', 'workable', 'recruitee');
ALTER TABLE job_boards DROP CONSTRAINT job_boards_source_check;
ALTER TABLE job_boards ADD CONSTRAINT job_boards_source_check CHECK (source IN ('greenhouse', 'lever', 'ashby'));
