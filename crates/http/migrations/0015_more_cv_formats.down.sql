DELETE FROM documents WHERE source IN ('odt', 'rtf', 'text');
ALTER TABLE documents DROP CONSTRAINT documents_source_check;
ALTER TABLE documents ADD CONSTRAINT documents_source_check
  CHECK (source IN ('pdf', 'docx', 'pasted'));
