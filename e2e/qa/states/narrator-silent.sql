-- The voice of every narrator is no longer at its provider, so none of them reads a script.
-- Written by write.py.

UPDATE persona SET voice_flag = 'unavailable';
