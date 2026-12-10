-- Objective 20: CVs as OpenDocument, RTF or plain text too.
ALTER TABLE documents DROP CONSTRAINT documents_source_check;
ALTER TABLE documents ADD CONSTRAINT documents_source_check
  CHECK (source IN ('pdf', 'docx', 'odt', 'rtf', 'text', 'pasted'));
