-- On top of composed product shots: their files as an older version left them, with no layout noted.
-- Written by write.py.

UPDATE scene SET shot_look = NULL WHERE shot_file IS NOT NULL;
