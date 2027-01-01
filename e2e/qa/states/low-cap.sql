-- Every video has a cap of ten cents.
-- Written by write.py.

UPDATE video_project SET spend_cap_kind = 'own', spend_cap_micros = 100000;
