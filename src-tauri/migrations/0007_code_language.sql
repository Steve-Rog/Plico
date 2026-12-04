-- Programming language of a text item: the tag of `clipboard::transform::language` ('rust',
-- 'python', ...), set at capture from the copying editor's own language id (VS Code) or the local
-- guess. NULL = not code, a secret, or a row from before this migration or merged from a backup
-- (filled in when the same text is copied again). A tag this version does not know reads as no
-- language.
ALTER TABLE clipboard_items ADD COLUMN code_language TEXT;
