-- Every foreign key gets an index that starts with its columns (a test keeps it so:
-- `every_foreign_key_has_an_index_that_starts_with_its_columns`). Without one, deleting the
-- row a key points at reads the whole child table (deleting an account read every email
-- ever written), and the lookups below read whole tables as they grow:
--   applications (job_id): how many said they applied, on every employer's dashboard;
--   employer_postings (job_id): opening a posted role's page; one posting per role, so unique;
--   matches (job_id), tailored_cvs (job_id): closing or removing a role.
-- The tables are small before launch; on large ones these would be built CONCURRENTLY,
-- outside a migration's transaction.
CREATE INDEX application_events_by_user ON application_events (user_id);
CREATE INDEX applications_by_job ON applications (job_id);
CREATE INDEX emails_by_user ON emails (user_id);
CREATE INDEX employer_postings_by_author ON employer_postings (created_by);
CREATE UNIQUE INDEX employer_postings_by_job ON employer_postings (job_id);
CREATE INDEX evidence_items_by_document ON evidence_items (document_id);
CREATE INDEX feature_flag_users_by_user ON feature_flag_users (user_id);
CREATE INDEX matches_by_job ON matches (job_id);
CREATE INDEX tailored_cvs_by_job ON tailored_cvs (job_id);
