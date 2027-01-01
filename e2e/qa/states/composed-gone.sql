-- On top of composed scenes: the clip of the first is no longer in the project's folder.
-- Written by write.py.

UPDATE scene SET composed_file = 'gone-' || composed_file WHERE composed_file IS NOT NULL AND position = 0;
