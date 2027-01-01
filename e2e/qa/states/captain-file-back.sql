-- The files of the captain's poses are in the World folder again.
-- Written by write.py.

SELECT COUNT(rename_in(o.folder || '/World', '../away-' || p.file, p.file)) FROM pose_sheet_picture p JOIN character c ON c.id = p.character_id JOIN project o ON o.id = c.owner_project_id WHERE c.name = 'Captain Vega' AND p.file IS NOT NULL;
