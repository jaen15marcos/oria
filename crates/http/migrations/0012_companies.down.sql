DROP INDEX job_boards_company;
ALTER TABLE job_boards DROP COLUMN next_read_at;
ALTER TABLE job_boards DROP COLUMN failures;
ALTER TABLE job_boards DROP COLUMN company_id;
DROP TABLE companies;
